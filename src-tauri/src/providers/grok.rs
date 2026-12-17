use crate::models::{AccountRecord, MetricMode, ProviderKind, ProviderMetric};
use crate::providers::{
    extract_error_snippet, parse_json_f64, HttpRequest, HttpTransport, ProviderAdapter,
    ProviderError,
};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::Value;

const GROK_DEFAULT_BASE: &str = "https://management-api.x.ai";

#[derive(Debug, Clone)]
pub struct GrokAdapter {
    base_url: String,
}

impl Default for GrokAdapter {
    fn default() -> Self {
        Self {
            base_url: GROK_DEFAULT_BASE.to_string(),
        }
    }
}

impl GrokAdapter {
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

#[async_trait]
impl ProviderAdapter for GrokAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Grok
    }

    async fn fetch_metrics(
        &self,
        transport: &dyn HttpTransport,
        account: &AccountRecord,
    ) -> Result<ProviderMetric, ProviderError> {
        let key = account.api_key.trim();
        let Some((team_id, mgmt_key)) = key.split_once(':') else {
            return Err(ProviderError::InvalidCredentials(
                "Grok requires team_id:management_api_key (generate a Management Key in xAI Console -> Settings -> Management Keys)."
                    .into(),
            ));
        };
        let team_id = team_id.trim();
        let mgmt_key = mgmt_key.trim();
        if team_id.is_empty() || mgmt_key.is_empty() {
            return Err(ProviderError::InvalidCredentials(
                "Grok requires team_id:management_api_key (generate a Management Key in xAI Console -> Settings -> Management Keys)."
                    .into(),
            ));
        }

        let url = format!(
            "{}/v1/billing/teams/{}/prepaid/balance",
            self.base_url, team_id
        );
        let resp = transport
            .send(HttpRequest {
                method: "GET".to_string(),
                url,
                headers: vec![
                    ("Authorization".to_string(), format!("Bearer {mgmt_key}")),
                    ("Content-Type".to_string(), "application/json".to_string()),
                ],
                body: None,
            })
            .await?;

        if resp.status == 401 || resp.status == 403 {
            return Err(ProviderError::HttpStatus {
                status: resp.status,
                message: format!(
                    "Access denied ({}). xAI billing requires a Management API Key (not a standard xai-... inference key) with billing read permission and valid team_id. ({})",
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
            .map_err(|e| ProviderError::Parse(format!("Invalid xAI Grok JSON: {e}")))?;

        let total_cents = json
            .pointer("/total/val")
            .and_then(parse_json_f64)
            .ok_or_else(|| ProviderError::Parse("Missing total.val in xAI balance response".into()))?;

        let mut inverted_ledger = false;
        let mut purchased_cents = 0.0_f64;
        let mut spend_cents = 0.0_f64;
        let mut saw_purchase = false;
        let mut saw_spend = false;

        if let Some(changes) = json.get("changes").and_then(|v| v.as_array()) {
            for change in changes {
                let kind = change
                    .get("changeOrigin")
                    .or_else(|| change.get("type"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_ascii_uppercase();
                let val = change
                    .pointer("/amount/val")
                    .and_then(parse_json_f64)
                    .unwrap_or(0.0);

                if matches!(kind.as_str(), "PURCHASE" | "AUTO_PURCHASE" | "TOP_UP") {
                    saw_purchase = true;
                    if val < 0.0 {
                        inverted_ledger = true;
                    }
                    purchased_cents += val.abs();
                } else if kind == "SPEND" {
                    saw_spend = true;
                    spend_cents += val.abs();
                }
            }
        }

        // If no purchase entry explicitly marked negative, fall back to inverted check when total_cents < 0 and no spend exists
        let remaining_balance_usd = if inverted_ledger {
            (-total_cents / 100.0).max(0.0)
        } else {
            (total_cents / 100.0).max(0.0)
        };

        let limit_usd = if saw_purchase && purchased_cents > 0.0 {
            Some(purchased_cents / 100.0)
        } else {
            account.effective_threshold().monthly_limit_usd
        };

        let current_spend_usd = if saw_spend {
            Some(spend_cents / 100.0)
        } else {
            limit_usd.map(|lim| (lim - remaining_balance_usd).max(0.0))
        };

        let usage_percent = limit_usd.and_then(|lim| {
            if lim > 0.0 {
                let spent = current_spend_usd.unwrap_or((lim - remaining_balance_usd).max(0.0));
                Some((spent / lim) * 100.0)
            } else {
                None
            }
        });

        let secondary_label = if saw_purchase && purchased_cents > 0.0 {
            Some(format!("Purchased ${:.2}", purchased_cents / 100.0))
        } else {
            Some("xAI Prepaid Credits".to_string())
        };

        Ok(ProviderMetric {
            metric_mode: MetricMode::Balance,
            currency: "USD".to_string(),
            current_spend_usd,
            remaining_balance_usd: Some(remaining_balance_usd),
            limit_usd,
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
    async fn grok_adapter_handles_inverted_liability_ledger_response() {
        let transport = MockTransport(|req: HttpRequest| {
            assert_eq!(req.method, "GET");
            assert!(req.url.ends_with("/v1/billing/teams/team_abc/prepaid/balance"));
            assert_eq!(
                header_value(&req, "Authorization"),
                Some("Bearer xai-mgmt-secret")
            );
            HttpResponse {
                status: 200,
                headers: HashMap::new(),
                body: r#"{
                  "total": { "val": "-1850" },
                  "changes": [
                    { "changeOrigin": "PURCHASE", "amount": { "val": "-2500" } },
                    { "changeOrigin": "SPEND", "amount": { "val": "650" } }
                  ]
                }"#
                .into(),
            }
        });

        let adapter = GrokAdapter::default();
        let account = AccountRecord {
            id: "grok-1".into(),
            name: "Grok Team".into(),
            provider: ProviderKind::Grok,
            api_key: "team_abc:xai-mgmt-secret".into(),
            threshold: None,
            enabled: true,
        };

        let metric = adapter.fetch_metrics(&transport, &account).await.unwrap();
        assert_eq!(metric.metric_mode, MetricMode::Balance);
        assert!((metric.remaining_balance_usd.unwrap() - 18.50).abs() < 1e-6);
        assert!((metric.limit_usd.unwrap() - 25.00).abs() < 1e-6);
        assert!((metric.current_spend_usd.unwrap() - 6.50).abs() < 1e-6);
        assert_eq!(metric.secondary_label.as_deref(), Some("Purchased $25.00"));
    }

    #[tokio::test]
    async fn grok_adapter_handles_positive_total_val_response() {
        let transport = MockTransport(|_: HttpRequest| HttpResponse {
            status: 200,
            headers: HashMap::new(),
            body: r#"{
              "total": { "val": "25000" },
              "changes": [
                { "type": "top_up", "amount": { "val": "25000" } }
              ]
            }"#
            .into(),
        });

        let adapter = GrokAdapter::default();
        let account = AccountRecord {
            id: "grok-2".into(),
            name: "Grok Main".into(),
            provider: ProviderKind::Grok,
            api_key: "team_xyz:xai-mgmt-2".into(),
            threshold: None,
            enabled: true,
        };

        let metric = adapter.fetch_metrics(&transport, &account).await.unwrap();
        assert_eq!(metric.metric_mode, MetricMode::Balance);
        assert!((metric.remaining_balance_usd.unwrap() - 250.0).abs() < 1e-6);
    }

    #[tokio::test]
    async fn grok_adapter_validates_format_and_401_hint() {
        let adapter = GrokAdapter::default();
        let bad_account = AccountRecord {
            id: "grok-bad".into(),
            name: "Grok Bad".into(),
            provider: ProviderKind::Grok,
            api_key: "xai-inference-key-without-colon".into(),
            threshold: None,
            enabled: true,
        };
        let noop_transport = MockTransport(|_: HttpRequest| HttpResponse {
            status: 200,
            headers: HashMap::new(),
            body: "{}".into(),
        });
        let err = adapter
            .fetch_metrics(&noop_transport, &bad_account)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("team_id:management_api_key"));

        let unauth_transport = MockTransport(|_: HttpRequest| HttpResponse {
            status: 401,
            headers: HashMap::new(),
            body: r#"{"error":"Unauthorized"}"#.into(),
        });
        let valid_shape = AccountRecord {
            api_key: "team_1:bad_key".into(),
            ..bad_account
        };
        let err401 = adapter
            .fetch_metrics(&unauth_transport, &valid_shape)
            .await
            .unwrap_err();
        assert!(err401.to_string().contains("Management API Key"));
    }
}
