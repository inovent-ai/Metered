use crate::models::{AccountRecord, MetricMode, ProviderKind, ProviderMetric};
use crate::providers::{
    extract_error_snippet, month_bounds_utc, parse_json_u64, HttpRequest, HttpTransport,
    ProviderAdapter, ProviderError,
};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::Value;

const GEMINI_DEFAULT_BASE: &str = "https://generativelanguage.googleapis.com";
const MONITORING_DEFAULT_BASE: &str = "https://monitoring.googleapis.com";

#[derive(Debug, Clone)]
pub struct GeminiAdapter {
    gemini_base_url: String,
    monitoring_base_url: String,
}

impl Default for GeminiAdapter {
    fn default() -> Self {
        Self {
            gemini_base_url: GEMINI_DEFAULT_BASE.to_string(),
            monitoring_base_url: MONITORING_DEFAULT_BASE.to_string(),
        }
    }
}

impl GeminiAdapter {
    pub fn with_base_urls(
        gemini_base_url: impl Into<String>,
        monitoring_base_url: impl Into<String>,
    ) -> Self {
        Self {
            gemini_base_url: gemini_base_url.into().trim_end_matches('/').to_string(),
            monitoring_base_url: monitoring_base_url.into().trim_end_matches('/').to_string(),
        }
    }

    async fn fetch_gcp_monitoring(
        &self,
        transport: &dyn HttpTransport,
        project_id: &str,
        oauth_token: &str,
    ) -> Result<ProviderMetric, ProviderError> {
        let project_id = project_id.trim();
        let oauth_token = oauth_token.trim();
        if project_id.is_empty() || oauth_token.is_empty() {
            return Err(ProviderError::InvalidCredentials(
                "Gemini Cloud Monitoring mode requires project_id:oauth_access_token.".into(),
            ));
        }

        let (start, now) = month_bounds_utc();
        let start_iso = percent_encode(&start.to_rfc3339());
        let end_iso = percent_encode(&now.to_rfc3339());
        let filter = percent_encode(
            "metric.type=\"serviceruntime.googleapis.com/api/request_count\" AND resource.labels.service=\"generativelanguage.googleapis.com\"",
        );

        let url = format!(
            "{}/v3/projects/{}/timeSeries?filter={}&interval.startTime={}&interval.endTime={}&aggregation.alignmentPeriod=86400s&aggregation.perSeriesAligner=ALIGN_SUM",
            self.monitoring_base_url, project_id, filter, start_iso, end_iso
        );

        let resp = transport
            .send(HttpRequest {
                method: "GET".to_string(),
                url,
                headers: vec![(
                    "Authorization".to_string(),
                    format!("Bearer {oauth_token}"),
                )],
                body: None,
            })
            .await?;

        if resp.status == 401 || resp.status == 403 {
            return Err(ProviderError::HttpStatus {
                status: resp.status,
                message: format!(
                    "Access denied ({}). Ensure the OAuth token has monitoring.timeSeries.list permission on project '{project_id}'. ({})",
                    resp.status,
                    extract_error_snippet(&resp.body)
                ),
            });
        }

        if !(200..300).contains(&resp.status) {
            return Err(ProviderError::HttpStatus {
                status: resp.status,
                message: extract_error_snippet(&resp.body),
            });
        }

        let json: Value = serde_json::from_str(&resp.body)
            .map_err(|e| ProviderError::Parse(format!("Invalid Cloud Monitoring JSON: {e}")))?;

        let mut total_reqs = 0_u64;
        if let Some(series_list) = json.get("timeSeries").and_then(|v| v.as_array()) {
            for series in series_list {
                if let Some(points) = series.get("points").and_then(|v| v.as_array()) {
                    for pt in points {
                        if let Some(cnt) = pt.pointer("/value/int64Value").and_then(parse_json_u64)
                        {
                            total_reqs += cnt;
                        }
                    }
                }
            }
        }

        Ok(ProviderMetric {
            metric_mode: MetricMode::Spend,
            currency: "USD".to_string(),
            current_spend_usd: None,
            remaining_balance_usd: None,
            limit_usd: None,
            usage_percent: None,
            primary_label: Some(format!("{total_reqs} reqs")),
            secondary_label: Some(format!("MTD Gemini API requests ({project_id})")),
            fetched_at: Utc::now(),
        })
    }

    async fn fetch_ai_studio_key(
        &self,
        transport: &dyn HttpTransport,
        api_key: &str,
    ) -> Result<ProviderMetric, ProviderError> {
        let url = format!("{}/v1beta/models", self.gemini_base_url);
        let resp = transport
            .send(HttpRequest {
                method: "GET".to_string(),
                url,
                headers: vec![("x-goog-api-key".to_string(), api_key.to_string())],
                body: None,
            })
            .await?;

        if resp.status == 429 {
            return Err(ProviderError::HttpStatus {
                status: 429,
                message: format!(
                    "Gemini API quota / rate limit exceeded. ({})",
                    extract_error_snippet(&resp.body)
                ),
            });
        }

        if matches!(resp.status, 400 | 401 | 403) {
            return Err(ProviderError::HttpStatus {
                status: resp.status,
                message: format!(
                    "Invalid Gemini API key or insufficient permissions ({}). ({})",
                    resp.status,
                    extract_error_snippet(&resp.body)
                ),
            });
        }

        if !(200..300).contains(&resp.status) {
            return Err(ProviderError::HttpStatus {
                status: resp.status,
                message: extract_error_snippet(&resp.body),
            });
        }

        let json: Value = serde_json::from_str(&resp.body)
            .map_err(|e| ProviderError::Parse(format!("Invalid Gemini JSON: {e}")))?;

        let model_count = json
            .get("models")
            .and_then(|v| v.as_array())
            .map(|arr| arr.len())
            .unwrap_or(0);

        Ok(ProviderMetric {
            metric_mode: MetricMode::Spend,
            currency: "USD".to_string(),
            current_spend_usd: None,
            remaining_balance_usd: None,
            limit_usd: None,
            usage_percent: None,
            primary_label: Some("Active".to_string()),
            secondary_label: Some(format!("{model_count} models · Billing in AI Studio")),
            fetched_at: Utc::now(),
        })
    }
}

#[async_trait]
impl ProviderAdapter for GeminiAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Gemini
    }

    async fn fetch_metrics(
        &self,
        transport: &dyn HttpTransport,
        account: &AccountRecord,
    ) -> Result<ProviderMetric, ProviderError> {
        let key = account.api_key.trim();
        if key.is_empty() {
            return Err(ProviderError::InvalidCredentials(
                "Gemini API key (or project_id:oauth_token) is empty.".into(),
            ));
        }

        if let Some((project_id, oauth_token)) = key.split_once(':') {
            self.fetch_gcp_monitoring(transport, project_id, oauth_token)
                .await
        } else {
            self.fetch_ai_studio_key(transport, key).await
        }
    }
}

fn percent_encode(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            _ => {
                out.push_str(&format!("%{:02X}", byte));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::test_support::{header_value, MockTransport};
    use crate::providers::HttpResponse;
    use std::collections::HashMap;

    #[tokio::test]
    async fn gemini_adapter_checks_ai_studio_key_with_header() {
        let transport = MockTransport(|req: HttpRequest| {
            assert_eq!(req.method, "GET");
            assert!(req.url.ends_with("/v1beta/models"));
            assert_eq!(header_value(&req, "x-goog-api-key"), Some("AIzaSyTestKey"));
            HttpResponse {
                status: 200,
                headers: HashMap::new(),
                body: r#"{
                  "models": [
                    { "name": "models/gemini-2.5-pro" },
                    { "name": "models/gemini-2.5-flash" }
                  ]
                }"#
                .into(),
            }
        });

        let adapter = GeminiAdapter::default();
        let account = AccountRecord {
            id: "gem-1".into(),
            name: "Gemini Studio".into(),
            provider: ProviderKind::Gemini,
            api_key: "AIzaSyTestKey".into(),
            threshold: None,
            enabled: true,
        };

        let metric = adapter.fetch_metrics(&transport, &account).await.unwrap();
        assert_eq!(metric.primary_label.as_deref(), Some("Active"));
        assert_eq!(
            metric.secondary_label.as_deref(),
            Some("2 models · Billing in AI Studio")
        );
    }

    #[tokio::test]
    async fn gemini_adapter_sums_gcp_monitoring_request_counts() {
        let transport = MockTransport(|req: HttpRequest| {
            assert_eq!(req.method, "GET");
            assert!(req.url.contains("/v3/projects/my-gcp-proj/timeSeries"));
            assert_eq!(
                header_value(&req, "Authorization"),
                Some("Bearer ya29.oauth-token")
            );
            HttpResponse {
                status: 200,
                headers: HashMap::new(),
                body: r#"{
                  "timeSeries": [
                    {
                      "points": [
                        { "value": { "int64Value": "1000" } },
                        { "value": { "int64Value": "420" } }
                      ]
                    }
                  ]
                }"#
                .into(),
            }
        });

        let adapter = GeminiAdapter::default();
        let account = AccountRecord {
            id: "gem-2".into(),
            name: "Gemini GCP".into(),
            provider: ProviderKind::Gemini,
            api_key: "my-gcp-proj:ya29.oauth-token".into(),
            threshold: None,
            enabled: true,
        };

        let metric = adapter.fetch_metrics(&transport, &account).await.unwrap();
        assert_eq!(metric.primary_label.as_deref(), Some("1420 reqs"));
        assert_eq!(
            metric.secondary_label.as_deref(),
            Some("MTD Gemini API requests (my-gcp-proj)")
        );
    }

    #[tokio::test]
    async fn gemini_adapter_surfaces_429_quota_error() {
        let transport = MockTransport(|_: HttpRequest| HttpResponse {
            status: 429,
            headers: HashMap::new(),
            body: r#"{"error":{"message":"Quota exceeded"}}"#.into(),
        });

        let adapter = GeminiAdapter::default();
        let account = AccountRecord {
            id: "gem-3".into(),
            name: "Gemini Quota".into(),
            provider: ProviderKind::Gemini,
            api_key: "AIzaQuota".into(),
            threshold: None,
            enabled: true,
        };

        let err = adapter.fetch_metrics(&transport, &account).await.unwrap_err();
        assert!(err.to_string().contains("quota / rate limit exceeded"));
    }
}
