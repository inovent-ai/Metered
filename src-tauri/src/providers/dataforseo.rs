use crate::models::{AccountRecord, MetricMode, ProviderKind, ProviderMetric};
use crate::providers::{
    extract_error_snippet, parse_json_f64, HttpRequest, HttpTransport, ProviderAdapter,
    ProviderError,
};
use async_trait::async_trait;
use base64::Engine;
use chrono::Utc;
use serde_json::Value;

const DATAFORSEO_DEFAULT_BASE: &str = "https://api.dataforseo.com";

#[derive(Debug, Clone)]
pub struct DataForSeoAdapter {
    base_url: String,
}

impl Default for DataForSeoAdapter {
    fn default() -> Self {
        Self {
            base_url: DATAFORSEO_DEFAULT_BASE.to_string(),
        }
    }
}

impl DataForSeoAdapter {
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

#[async_trait]
impl ProviderAdapter for DataForSeoAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Dataforseo
    }

    async fn fetch_metrics(
        &self,
        transport: &dyn HttpTransport,
        account: &AccountRecord,
    ) -> Result<ProviderMetric, ProviderError> {
        let key = account.api_key.trim();
        if key.is_empty() {
            return Err(ProviderError::InvalidCredentials(
                "DataForSEO credentials are empty. Provide login:password or Base64 token."
                    .into(),
            ));
        }

        let auth_header = if key.contains(':') {
            let encoded = base64::engine::general_purpose::STANDARD.encode(key);
            format!("Basic {encoded}")
        } else {
            format!("Basic {key}")
        };

        let url = format!("{}/v3/appendix/user_data", self.base_url);
        let resp = transport
            .send(HttpRequest {
                method: "GET".to_string(),
                url,
                headers: vec![("Authorization".to_string(), auth_header)],
                body: None,
            })
            .await?;

        if !(200..300).contains(&resp.status) {
            return Err(ProviderError::HttpStatus {
                status: resp.status,
                message: extract_error_snippet(&resp.body),
            });
        }

        let json: Value = serde_json::from_str(&resp.body)
            .map_err(|e| ProviderError::Parse(format!("Invalid DataForSEO JSON: {e}")))?;

        let api_status = json
            .get("status_code")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        if api_status != 20000 {
            let msg = json
                .get("status_message")
                .and_then(|v| v.as_str())
                .unwrap_or("DataForSEO returned non-20000 status");
            return Err(ProviderError::HttpStatus {
                status: 400,
                message: format!("DataForSEO error {api_status}: {msg}"),
            });
        }

        let money = json
            .pointer("/tasks/0/result/0/money")
            .ok_or_else(|| ProviderError::Parse("Missing tasks[0].result[0].money".into()))?;

        let balance = money
            .get("balance")
            .and_then(parse_json_f64)
            .ok_or_else(|| ProviderError::Parse("Missing money.balance field".into()))?;
        let total = money.get("total").and_then(parse_json_f64);

        let spend = total.map(|t| (t - balance).max(0.0));
        let usage_percent = total.and_then(|t| {
            if t > 0.0 {
                Some(((t - balance).max(0.0) / t) * 100.0)
            } else {
                None
            }
        });

        let secondary_label = total.map(|t| format!("Deposited ${t:.2}"));

        Ok(ProviderMetric {
            metric_mode: MetricMode::Balance,
            currency: "USD".to_string(),
            current_spend_usd: spend,
            remaining_balance_usd: Some(balance),
            limit_usd: total,
            usage_percent,
            primary_label: None,
            secondary_label,
            fetched_at: Utc::now(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::test_support::{header_value, MockTransport};
    use crate::providers::HttpResponse;
    use std::collections::HashMap;

    #[tokio::test]
    async fn dataforseo_adapter_uses_basic_auth_and_extracts_balance() {
        let expected_auth = format!(
            "Basic {}",
            base64::engine::general_purpose::STANDARD.encode("user@example.com:secret_pass")
        );

        let transport = MockTransport(move |req: HttpRequest| {
            assert_eq!(req.method, "GET");
            assert!(req.url.contains("/v3/appendix/user_data"));
            assert_eq!(
                header_value(&req, "Authorization"),
                Some(expected_auth.as_str())
            );
            HttpResponse {
                status: 200,
                headers: HashMap::new(),
                body: r#"{
                  "status_code": 20000,
                  "status_message": "Ok.",
                  "tasks": [
                    {
                      "status_code": 20000,
                      "result": [
                        {
                          "login": "user@example.com",
                          "money": {
                            "total": 150.00,
                            "balance": 124.50
                          }
                        }
                      ]
                    }
                  ]
                }"#
                .into(),
            }
        });

        let adapter = DataForSeoAdapter::default();
        let account = AccountRecord {
            id: "dfs-1".into(),
            name: "DataForSEO Main".into(),
            provider: ProviderKind::Dataforseo,
            api_key: "user@example.com:secret_pass".into(),
            threshold: None,
            enabled: true,
        };

        let metric = adapter.fetch_metrics(&transport, &account).await.unwrap();
        assert_eq!(metric.metric_mode, MetricMode::Balance);
        assert_eq!(metric.remaining_balance_usd, Some(124.5));
        assert_eq!(metric.limit_usd, Some(150.0));
        assert_eq!(metric.secondary_label.as_deref(), Some("Deposited $150.00"));
    }
}
