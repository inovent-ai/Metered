use crate::models::{AccountRecord, MetricMode, ProviderKind, ProviderMetric};
use crate::providers::{
    extract_error_snippet, month_bounds_utc, parse_json_f64, HttpRequest, HttpTransport,
    ProviderAdapter, ProviderError,
};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::Value;

const CLAUDE_DEFAULT_BASE: &str = "https://api.anthropic.com";
const ANTHROPIC_VERSION: &str = "2023-06-01";
const MAX_PAGES: usize = 5;

#[derive(Debug, Clone)]
pub struct ClaudeAdapter {
    base_url: String,
}

impl Default for ClaudeAdapter {
    fn default() -> Self {
        Self {
            base_url: CLAUDE_DEFAULT_BASE.to_string(),
        }
    }
}

impl ClaudeAdapter {
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

#[async_trait]
impl ProviderAdapter for ClaudeAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Claude
    }

    async fn fetch_metrics(
        &self,
        transport: &dyn HttpTransport,
        account: &AccountRecord,
    ) -> Result<ProviderMetric, ProviderError> {
        let key = account.api_key.trim();
        if key.is_empty() {
            return Err(ProviderError::InvalidCredentials(
                "Claude API key is empty.".into(),
            ));
        }

        let (start, now) = month_bounds_utc();
        let start_iso = start.to_rfc3339();
        let end_iso = now.to_rfc3339();

        let mut total_cents = 0.0_f64;
        let mut cursor: Option<String> = None;
        let mut rate_limit_note: Option<String> = None;

        for _ in 0..MAX_PAGES {
            let mut url = format!(
                "{}/v1/organizations/cost_report?starting_at={}&ending_at={}&bucket_width=1d",
                self.base_url, start_iso, end_iso
            );
            if let Some(page) = &cursor {
                url.push_str("&page=");
                url.push_str(page);
            }

            let resp = transport
                .send(HttpRequest {
                    method: "GET".to_string(),
                    url,
                    headers: vec![
                        ("x-api-key".to_string(), key.to_string()),
                        ("anthropic-version".to_string(), ANTHROPIC_VERSION.to_string()),
                    ],
                    body: None,
                })
                .await?;

            if rate_limit_note.is_none() {
                let rem = resp.headers.get("anthropic-ratelimit-requests-remaining");
                let lim = resp.headers.get("anthropic-ratelimit-requests-limit");
                if let (Some(r), Some(l)) = (rem, lim) {
                    rate_limit_note = Some(format!("Rate limit: {r}/{l} reqs"));
                }
            }

            if resp.status == 401 || resp.status == 403 {
                return Err(ProviderError::HttpStatus {
                    status: resp.status,
                    message: format!(
                        "Access denied ({}). Claude /v1/organizations/cost_report requires an Anthropic Admin API key (sk-ant-admin...). ({})",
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
                .map_err(|e| ProviderError::Parse(format!("Invalid Claude JSON: {e}")))?;

            if let Some(buckets) = json.get("data").and_then(|v| v.as_array()) {
                for bucket in buckets {
                    if let Some(results) = bucket.get("results").and_then(|v| v.as_array()) {
                        for item in results {
                            if let Some(cents) = item.get("amount").and_then(parse_json_f64) {
                                total_cents += cents;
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

        // Anthropic /v1/organizations/cost_report returns `amount` in cents USD
        let total_usd = total_cents / 100.0;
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
            secondary_label: rate_limit_note
                .or_else(|| Some("Month-to-date Console cost".to_string())),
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
    async fn claude_adapter_converts_cents_to_usd_and_reads_ratelimit_headers() {
        let transport = MockTransport(|req: HttpRequest| {
            assert_eq!(req.method, "GET");
            assert!(req.url.contains("/v1/organizations/cost_report"));
            assert_eq!(header_value(&req, "x-api-key"), Some("sk-ant-admin-123"));
            assert_eq!(header_value(&req, "anthropic-version"), Some("2023-06-01"));

            let mut headers = HashMap::new();
            headers.insert(
                "anthropic-ratelimit-requests-remaining".into(),
                "480".into(),
            );
            headers.insert("anthropic-ratelimit-requests-limit".into(), "500".into());

            HttpResponse {
                status: 200,
                headers,
                body: r#"{
                  "data": [
                    {
                      "results": [
                        {"amount": "1250.500000"},
                        {"amount": "249.500000"}
                      ]
                    }
                  ],
                  "has_more": false,
                  "next_page": null
                }"#
                .into(),
            }
        });

        let adapter = ClaudeAdapter::default();
        let account = AccountRecord {
            id: "cl-1".into(),
            name: "Claude Console".into(),
            provider: ProviderKind::Claude,
            api_key: "sk-ant-admin-123".into(),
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

        let metric = adapter.fetch_metrics(&transport, &account).await.unwrap();
        assert!((metric.current_spend_usd.unwrap() - 15.0).abs() < 1e-6);
        assert!((metric.usage_percent.unwrap() - 30.0).abs() < 1e-6);
        assert_eq!(
            metric.secondary_label.as_deref(),
            Some("Rate limit: 480/500 reqs")
        );
    }
}
