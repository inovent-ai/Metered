use crate::models::{AccountRecord, MetricMode, ProviderKind, ProviderMetric};
use crate::providers::{
    extract_error_snippet, month_bounds_utc, parse_json_f64, HttpRequest, HttpTransport,
    ProviderAdapter, ProviderError,
};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::Value;

const OPENAI_DEFAULT_BASE: &str = "https://api.openai.com";
const MAX_PAGES: usize = 5;

#[derive(Debug, Clone)]
pub struct OpenAiAdapter {
    base_url: String,
}

impl Default for OpenAiAdapter {
    fn default() -> Self {
        Self {
            base_url: OPENAI_DEFAULT_BASE.to_string(),
        }
    }
}

impl OpenAiAdapter {
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

#[async_trait]
impl ProviderAdapter for OpenAiAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Openai
    }

    async fn fetch_metrics(
        &self,
        transport: &dyn HttpTransport,
        account: &AccountRecord,
    ) -> Result<ProviderMetric, ProviderError> {
        let key = account.api_key.trim();
        if key.is_empty() {
            return Err(ProviderError::InvalidCredentials(
                "OpenAI API key is empty.".into(),
            ));
        }

        let (start, now) = month_bounds_utc();
        let start_ts = start.timestamp();
        let end_ts = now.timestamp().max(start_ts + 1);

        let mut total_usd = 0.0_f64;
        let mut cursor: Option<String> = None;

        for _ in 0..MAX_PAGES {
            let mut url = format!(
                "{}/v1/organization/costs?start_time={}&end_time={}&bucket_width=1d&limit=31",
                self.base_url, start_ts, end_ts
            );
            if let Some(page) = &cursor {
                url.push_str("&page=");
                url.push_str(page);
            }

            let resp = transport
                .send(HttpRequest {
                    method: "GET".to_string(),
                    url,
                    headers: vec![("Authorization".to_string(), format!("Bearer {key}"))],
                    body: None,
                })
                .await?;

            if resp.status == 401 || resp.status == 403 {
                return Err(ProviderError::HttpStatus {
                    status: resp.status,
                    message: format!(
                        "Access denied ({}). OpenAI /v1/organization/costs requires an Admin API key with api.usage.read scope. ({})",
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
                .map_err(|e| ProviderError::Parse(format!("Invalid OpenAI JSON: {e}")))?;

            if let Some(buckets) = json.get("data").and_then(|v| v.as_array()) {
                for bucket in buckets {
                    if let Some(results) = bucket.get("results").and_then(|v| v.as_array()) {
                        for item in results {
                            if let Some(amount) = item.pointer("/amount/value").and_then(parse_json_f64)
                            {
                                total_usd += amount;
                            }
                        }
                    }
                }
            }

            let has_more = json
                .get("has_more")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let next_page = json
                .get("next_page")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            if has_more {
                if let Some(next) = next_page {
                    cursor = Some(next);
                    continue;
                }
            }
            break;
        }

        let limit_usd = account.effective_threshold().monthly_limit_usd;
        let usage_percent = limit_usd.and_then(|lim| {
            if lim > 0.0 {
                Some((total_usd / lim) * 100.0)
            } else {
                None
            }
        });
        let remaining_balance_usd = limit_usd.map(|lim| (lim - total_usd).max(0.0));

        Ok(ProviderMetric {
            metric_mode: MetricMode::Spend,
            currency: "USD".to_string(),
            current_spend_usd: Some(total_usd),
            remaining_balance_usd,
            limit_usd,
            usage_percent,
            primary_label: None,
            secondary_label: Some("Month-to-date organization spend".to_string()),
            fetched_at: Utc::now(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ThresholdConfig, ThresholdMode};
    use crate::providers::test_support::{header_value, MockTransport};
    use crate::providers::HttpResponse;
    use std::collections::HashMap;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    #[tokio::test]
    async fn openai_adapter_paginates_and_sums_numeric_and_string_amounts() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_clone = calls.clone();

        let transport = MockTransport(move |req: HttpRequest| {
            assert_eq!(req.method, "GET");
            assert_eq!(header_value(&req, "Authorization"), Some("Bearer sk-admin-test"));
            assert!(req.url.contains("/v1/organization/costs"));
            let idx = calls_clone.fetch_add(1, Ordering::SeqCst);
            if idx == 0 {
                HttpResponse {
                    status: 200,
                    headers: HashMap::new(),
                    body: r#"{
                      "object": "page",
                      "data": [
                        {"results": [{"amount": {"value": 12.5, "currency": "usd"}}]}
                      ],
                      "has_more": true,
                      "next_page": "cursor_2"
                    }"#
                    .into(),
                }
            } else {
                assert!(req.url.contains("page=cursor_2"));
                HttpResponse {
                    status: 200,
                    headers: HashMap::new(),
                    body: r#"{
                      "object": "page",
                      "data": [
                        {"results": [{"amount": {"value": "7.50", "currency": "usd"}}]}
                      ],
                      "has_more": false,
                      "next_page": null
                    }"#
                    .into(),
                }
            }
        });

        let adapter = OpenAiAdapter::default();
        let account = AccountRecord {
            id: "oa-1".into(),
            name: "OpenAI - Personal".into(),
            provider: ProviderKind::Openai,
            api_key: "sk-admin-test".into(),
            threshold: Some(ThresholdConfig {
                mode: ThresholdMode::Percentage,
                monthly_limit_usd: Some(100.0),
                warning_value: 80.0,
                critical_value: 95.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            }),
            enabled: true,
        };

        let metric = adapter.fetch_metrics(&transport, &account).await.unwrap();
        assert_eq!(metric.current_spend_usd, Some(20.0));
        assert_eq!(metric.usage_percent, Some(20.0));
        assert_eq!(metric.remaining_balance_usd, Some(80.0));
        assert_eq!(calls.load(Ordering::SeqCst), 2);
    }
}
