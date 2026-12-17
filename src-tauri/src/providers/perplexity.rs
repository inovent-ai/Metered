use crate::models::{AccountRecord, MetricMode, ProviderKind, ProviderMetric};
use crate::providers::{
    extract_error_snippet, month_bounds_utc, parse_json_f64, HttpRequest, HttpTransport,
    ProviderAdapter, ProviderError,
};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::Value;

const PERPLEXITY_DEFAULT_BASE: &str = "https://api.perplexity.ai";

#[derive(Debug, Clone)]
pub struct PerplexityAdapter {
    base_url: String,
}

impl Default for PerplexityAdapter {
    fn default() -> Self {
        Self {
            base_url: PERPLEXITY_DEFAULT_BASE.to_string(),
        }
    }
}

impl PerplexityAdapter {
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

#[async_trait]
impl ProviderAdapter for PerplexityAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Perplexity
    }

    async fn fetch_metrics(
        &self,
        transport: &dyn HttpTransport,
        account: &AccountRecord,
    ) -> Result<ProviderMetric, ProviderError> {
        let key = account.api_key.trim();
        if key.is_empty() {
            return Err(ProviderError::InvalidCredentials(
                "Perplexity API key is empty.".into(),
            ));
        }

        let (start, now) = month_bounds_utc();
        let start_date = start.format("%Y-%m-%d");
        let end_date = now.format("%Y-%m-%d");
        let url = format!(
            "{}/v1/analytics/computer/usage?dataset=credit_usage&bucket_width=1d&start_date={}&end_date={}",
            self.base_url, start_date, end_date
        );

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
                    "Access denied ({}). Perplexity usage analytics requires an Organization Analytics API key from Settings -> Organization. ({})",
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
            .map_err(|e| ProviderError::Parse(format!("Invalid Perplexity JSON: {e}")))?;

        let mut total_credits_used = 0.0_f64;
        for array_key in ["data", "buckets", "results"] {
            if let Some(items) = json.get(array_key).and_then(|v| v.as_array()) {
                for item in items {
                    if let Some(val) = item
                        .get("credit_usage")
                        .or_else(|| item.get("credits"))
                        .or_else(|| item.get("value"))
                        .or_else(|| item.get("amount"))
                        .and_then(parse_json_f64)
                    {
                        total_credits_used += val;
                    }
                }
                break;
            }
        }

        let rate_note = match (
            resp.headers.get("x-ratelimit-remaining"),
            resp.headers.get("x-ratelimit-limit"),
        ) {
            (Some(rem), Some(lim)) => Some(format!("Rate limit: {rem}/{lim}")),
            _ => None,
        };

        let limit_usd = account.effective_threshold().monthly_limit_usd;
        let usage_percent = limit_usd.and_then(|lim| {
            if lim > 0.0 {
                Some((total_credits_used / lim) * 100.0)
            } else {
                None
            }
        });
        let remaining_balance_usd = limit_usd.map(|lim| (lim - total_credits_used).max(0.0));

        Ok(ProviderMetric {
            metric_mode: MetricMode::Spend,
            currency: "USD".to_string(),
            current_spend_usd: Some(total_credits_used),
            remaining_balance_usd,
            limit_usd,
            usage_percent,
            primary_label: None,
            secondary_label: rate_note
                .or_else(|| Some("Month-to-date credit usage".to_string())),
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

    #[tokio::test]
    async fn perplexity_adapter_sums_credit_usage_and_surfaces_401() {
        let transport_ok = MockTransport(|req: HttpRequest| {
            assert_eq!(req.method, "GET");
            assert!(req.url.contains("/v1/analytics/computer/usage"));
            assert_eq!(
                header_value(&req, "Authorization"),
                Some("Bearer pplx-analytics-1")
            );
            let mut headers = HashMap::new();
            headers.insert("x-ratelimit-remaining".into(), "95".into());
            headers.insert("x-ratelimit-limit".into(), "100".into());
            HttpResponse {
                status: 200,
                headers,
                body: r#"{
                  "data": [
                    {"date": "2026-12-01", "credit_usage": 4.25},
                    {"date": "2026-12-02", "credit_usage": 5.75}
                  ]
                }"#
                .into(),
            }
        });

        let adapter = PerplexityAdapter::default();
        let account = AccountRecord {
            id: "pplx-1".into(),
            name: "Perplexity API".into(),
            provider: ProviderKind::Perplexity,
            api_key: "pplx-analytics-1".into(),
            threshold: Some(ThresholdConfig {
                mode: ThresholdMode::Percentage,
                monthly_limit_usd: Some(50.0),
                warning_value: 80.0,
                critical_value: 95.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            }),
            enabled: true,
        };

        let metric = adapter.fetch_metrics(&transport_ok, &account).await.unwrap();
        assert!((metric.current_spend_usd.unwrap() - 10.0).abs() < 1e-6);
        assert!((metric.usage_percent.unwrap() - 20.0).abs() < 1e-6);
        assert_eq!(metric.secondary_label.as_deref(), Some("Rate limit: 95/100"));

        let transport_401 = MockTransport(|_: HttpRequest| HttpResponse {
            status: 401,
            headers: HashMap::new(),
            body: r#"{"detail": "Invalid analytics key"}"#.into(),
        });
        let err = adapter
            .fetch_metrics(&transport_401, &account)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("Organization Analytics API key"));
    }
}
