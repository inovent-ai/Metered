use crate::models::{AccountRecord, MetricMode, ProviderKind, ProviderMetric, ThresholdMode};
use crate::providers::{
    extract_error_snippet, month_bounds_utc, parse_json_f64, parse_json_u64, HttpRequest,
    HttpTransport, ProviderAdapter, ProviderError,
};
use async_trait::async_trait;
use chrono::Utc;
use serde_json::{json, Value};

const VAPI_DEFAULT_BASE: &str = "https://api.vapi.ai";

#[derive(Debug, Clone)]
pub struct VapiAdapter {
    base_url: String,
}

impl Default for VapiAdapter {
    fn default() -> Self {
        Self {
            base_url: VAPI_DEFAULT_BASE.to_string(),
        }
    }
}

impl VapiAdapter {
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
        }
    }
}

#[async_trait]
impl ProviderAdapter for VapiAdapter {
    fn kind(&self) -> ProviderKind {
        ProviderKind::Vapi
    }

    async fn fetch_metrics(
        &self,
        transport: &dyn HttpTransport,
        account: &AccountRecord,
    ) -> Result<ProviderMetric, ProviderError> {
        let key = account.api_key.trim();
        if key.is_empty() {
            return Err(ProviderError::InvalidCredentials(
                "Vapi API key is empty.".into(),
            ));
        }

        let (start, now) = month_bounds_utc();
        let threshold = account.effective_threshold();

        let mut queries_payload = vec![json!({
            "table": "call",
            "name": "metered-mtd-usage",
            "timeRange": {
                "step": "day",
                "start": start.to_rfc3339(),
                "end": now.to_rfc3339(),
                "timezone": "UTC"
            },
            "operations": [
                { "operation": "sum", "column": "cost" },
                { "operation": "sum", "column": "duration" },
                { "operation": "count", "column": "id" }
            ]
        })];

        let snapshot_window = threshold.balance_snapshot_usd.and_then(|snapshot_usd| {
            let snapshot_at = threshold.balance_snapshot_at.unwrap_or(start);
            if now > snapshot_at {
                Some((snapshot_usd, snapshot_at))
            } else {
                None
            }
        });

        if let Some((_, snapshot_at)) = snapshot_window {
            queries_payload.push(json!({
                "table": "call",
                "name": "metered-since-calibration",
                "timeRange": {
                    "step": "day",
                    "start": snapshot_at.to_rfc3339(),
                    "end": now.to_rfc3339(),
                    "timezone": "UTC"
                },
                "operations": [
                    { "operation": "sum", "column": "cost" }
                ]
            }));
        }

        let payload = json!({ "queries": queries_payload });
        let url = format!("{}/analytics", self.base_url);
        let resp = transport
            .send(HttpRequest {
                method: "POST".to_string(),
                url,
                headers: vec![
                    ("Authorization".to_string(), format!("Bearer {key}")),
                    ("Content-Type".to_string(), "application/json".to_string()),
                ],
                body: Some(payload.to_string()),
            })
            .await?;

        if !(200..300).contains(&resp.status) {
            return Err(ProviderError::HttpStatus {
                status: resp.status,
                message: extract_error_snippet(&resp.body),
            });
        }

        let json: Value = serde_json::from_str(&resp.body)
            .map_err(|e| ProviderError::Parse(format!("Invalid Vapi JSON: {e}")))?;

        let mut mtd_cost = 0.0_f64;
        let mut total_duration_sec = 0.0_f64;
        let mut total_calls = 0_u64;
        let mut spend_since_snapshot = 0.0_f64;

        let queries = json.as_array().ok_or_else(|| {
            ProviderError::Parse("Expected array response from Vapi /analytics".into())
        })?;
        for query in queries {
            let query_name = query
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("metered-mtd-usage");
            if let Some(rows) = query.get("result").and_then(|v| v.as_array()) {
                for row in rows {
                    let row_cost = row
                        .get("sumCost")
                        .or_else(|| row.get("cost"))
                        .and_then(parse_json_f64)
                        .unwrap_or(0.0);
                    if query_name == "metered-since-calibration" {
                        spend_since_snapshot += row_cost;
                    } else {
                        mtd_cost += row_cost;
                        total_duration_sec += row
                            .get("sumDuration")
                            .or_else(|| row.get("duration"))
                            .and_then(parse_json_f64)
                            .unwrap_or(0.0);
                        total_calls += row
                            .get("countId")
                            .or_else(|| row.get("count"))
                            .and_then(parse_json_u64)
                            .unwrap_or(0);
                    }
                }
            }
        }

        let minutes = total_duration_sec / 60.0;

        if let Some(snapshot_usd) = threshold.balance_snapshot_usd {
            let remaining = (snapshot_usd - spend_since_snapshot).max(0.0);
            let usage_percent = if snapshot_usd > 0.0 {
                Some((spend_since_snapshot / snapshot_usd) * 100.0)
            } else {
                None
            };
            let secondary_label = Some(format!(
                "MTD ${mtd_cost:.2} · {total_calls} calls · {minutes:.1} min"
            ));

            return Ok(ProviderMetric {
                metric_mode: MetricMode::Balance,
                currency: "USD".to_string(),
                current_spend_usd: Some(mtd_cost),
                remaining_balance_usd: Some(remaining),
                limit_usd: Some(snapshot_usd),
                usage_percent,
                primary_label: None,
                secondary_label,
                fetched_at: Utc::now(),
            });
        }

        let budget = threshold.monthly_limit_usd;
        let remaining_balance_usd = budget.map(|b| (b - mtd_cost).max(0.0));
        let usage_percent = budget.and_then(|b| {
            if b > 0.0 {
                Some((mtd_cost / b) * 100.0)
            } else {
                None
            }
        });
        let metric_mode = if threshold.mode == ThresholdMode::DollarBalance && budget.is_some() {
            MetricMode::Balance
        } else {
            MetricMode::Spend
        };

        let secondary_label = if metric_mode == MetricMode::Balance {
            budget.map(|b| format!("Est. from ${b:.2} budget · {total_calls} calls · {minutes:.1} min"))
        } else {
            Some(format!("{total_calls} calls · {minutes:.1} min"))
        };

        Ok(ProviderMetric {
            metric_mode,
            currency: "USD".to_string(),
            current_spend_usd: Some(mtd_cost),
            remaining_balance_usd,
            limit_usd: budget,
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
    use crate::models::ThresholdConfig;
    use crate::providers::test_support::{header_value, MockTransport};
    use crate::providers::HttpResponse;
    use chrono::Duration;
    use std::collections::HashMap;

    #[tokio::test]
    async fn vapi_adapter_deducts_post_calibration_spend_from_calibrated_balance() {
        let transport = MockTransport(|req: HttpRequest| {
            assert_eq!(req.method, "POST");
            assert!(req.url.ends_with("/analytics"));
            assert_eq!(header_value(&req, "Authorization"), Some("Bearer key_vapi_123"));
            let body_str = req.body.as_deref().unwrap_or("");
            assert!(body_str.contains("metered-mtd-usage"));
            assert!(body_str.contains("metered-since-calibration"));
            HttpResponse {
                status: 200,
                headers: HashMap::new(),
                body: r#"[
                  {
                    "name": "metered-mtd-usage",
                    "result": [
                      {"date": "2026-12-01", "sumCost": 1.69, "sumDuration": 240, "countId": 5}
                    ]
                  },
                  {
                    "name": "metered-since-calibration",
                    "result": [
                      {"date": "2026-12-16", "sumCost": 0.31}
                    ]
                  }
                ]"#
                .into(),
            }
        });

        let adapter = VapiAdapter::default();
        let account = AccountRecord {
            id: "vapi-1".into(),
            name: "Vapi Production".into(),
            provider: ProviderKind::Vapi,
            api_key: "key_vapi_123".into(),
            threshold: Some(ThresholdConfig {
                mode: ThresholdMode::DollarBalance,
                monthly_limit_usd: None,
                warning_value: 5.0,
                critical_value: 2.0,
                balance_snapshot_usd: Some(8.31),
                balance_snapshot_at: Some(Utc::now() - Duration::hours(2)),
            }),
            enabled: true,
        };

        let metric = adapter.fetch_metrics(&transport, &account).await.unwrap();
        assert_eq!(metric.metric_mode, MetricMode::Balance);
        assert!((metric.current_spend_usd.unwrap() - 1.69).abs() < 1e-6);
        assert!((metric.remaining_balance_usd.unwrap() - 8.00).abs() < 1e-6);
        assert_eq!(
            metric.secondary_label.as_deref(),
            Some("MTD $1.69 · 5 calls · 4.0 min")
        );
    }

    #[tokio::test]
    async fn vapi_adapter_defaults_to_mtd_spend_when_uncalibrated() {
        let transport = MockTransport(|req: HttpRequest| {
            let body_str = req.body.as_deref().unwrap_or("");
            assert!(body_str.contains("metered-mtd-usage"));
            assert!(!body_str.contains("metered-since-calibration"));
            HttpResponse {
                status: 200,
                headers: HashMap::new(),
                body: r#"[
                  {
                    "name": "metered-mtd-usage",
                    "result": [
                      {"date": "2026-12-01", "sumCost": 1.69, "sumDuration": 180, "countId": 3}
                    ]
                  }
                ]"#
                .into(),
            }
        });

        let adapter = VapiAdapter::default();
        let account = AccountRecord {
            id: "vapi-2".into(),
            name: "Vapi Default".into(),
            provider: ProviderKind::Vapi,
            api_key: "key_vapi_456".into(),
            threshold: None,
            enabled: true,
        };

        let metric = adapter.fetch_metrics(&transport, &account).await.unwrap();
        assert_eq!(metric.metric_mode, MetricMode::Spend);
        assert!((metric.current_spend_usd.unwrap() - 1.69).abs() < 1e-6);
        assert_eq!(metric.remaining_balance_usd, None);
        assert_eq!(
            metric.secondary_label.as_deref(),
            Some("3 calls · 3.0 min")
        );
    }
}
