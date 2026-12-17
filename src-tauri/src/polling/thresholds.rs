use crate::models::{
    AccountMetricSnapshot, AccountRecord, HealthStatus, ProviderMetric, ThresholdMode,
};
use std::collections::HashMap;

pub fn evaluate_metric(
    account: &AccountRecord,
    metric: &ProviderMetric,
) -> (HealthStatus, Option<String>) {
    let threshold = account.effective_threshold();
    let name = account.name.as_str();

    match threshold.mode {
        ThresholdMode::Percentage => {
            let Some(pct) = metric.usage_percent else {
                return (HealthStatus::Normal, None);
            };
            if pct >= threshold.critical_value {
                (
                    HealthStatus::Critical,
                    Some(format!(
                        "{name} has reached {:.0}% of its monthly quota",
                        pct
                    )),
                )
            } else if pct >= threshold.warning_value {
                (
                    HealthStatus::Warning,
                    Some(format!(
                        "{name} has reached {:.0}% of its monthly quota",
                        pct
                    )),
                )
            } else {
                (HealthStatus::Normal, None)
            }
        }
        ThresholdMode::DollarBalance => {
            let Some(balance) = metric.remaining_balance_usd else {
                return (HealthStatus::Normal, None);
            };
            if balance <= threshold.critical_value {
                (
                    HealthStatus::Critical,
                    Some(format!(
                        "{name} balance is under ${:.2} (${:.2} remaining)",
                        threshold.critical_value, balance
                    )),
                )
            } else if balance <= threshold.warning_value {
                (
                    HealthStatus::Warning,
                    Some(format!(
                        "{name} balance is under ${:.2} (${:.2} remaining)",
                        threshold.warning_value, balance
                    )),
                )
            } else {
                (HealthStatus::Normal, None)
            }
        }
        ThresholdMode::DollarSpend => {
            let Some(spend) = metric.current_spend_usd else {
                return (HealthStatus::Normal, None);
            };
            if spend >= threshold.critical_value {
                (
                    HealthStatus::Critical,
                    Some(format!(
                        "{name} spend (${:.2}) exceeded critical limit (${:.2})",
                        spend, threshold.critical_value
                    )),
                )
            } else if spend >= threshold.warning_value {
                (
                    HealthStatus::Warning,
                    Some(format!(
                        "{name} spend (${:.2}) reached warning limit (${:.2})",
                        spend, threshold.warning_value
                    )),
                )
            } else {
                (HealthStatus::Normal, None)
            }
        }
    }
}

pub fn should_notify(previous: Option<HealthStatus>, current: HealthStatus) -> bool {
    match current {
        HealthStatus::Warning => !matches!(
            previous,
            Some(HealthStatus::Warning) | Some(HealthStatus::Critical)
        ),
        HealthStatus::Critical => !matches!(previous, Some(HealthStatus::Critical)),
        _ => false,
    }
}

pub fn compute_overall_health(
    accounts: &[AccountRecord],
    metrics: &HashMap<String, AccountMetricSnapshot>,
) -> HealthStatus {
    let statuses = accounts
        .iter()
        .filter(|acc| acc.enabled)
        .filter_map(|acc| metrics.get(&acc.id).map(|m| m.status));
    HealthStatus::overall_tray_health(statuses)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MetricMode, ProviderKind, ThresholdConfig};
    use chrono::Utc;

    fn sample_metric(spend: Option<f64>, bal: Option<f64>, pct: Option<f64>) -> ProviderMetric {
        ProviderMetric {
            metric_mode: MetricMode::Spend,
            currency: "USD".into(),
            current_spend_usd: spend,
            remaining_balance_usd: bal,
            limit_usd: Some(100.0),
            usage_percent: pct,
            primary_label: None,
            secondary_label: None,
            fetched_at: Utc::now(),
        }
    }

    #[test]
    fn evaluates_percentage_dollar_balance_and_dollar_spend() {
        let openai = AccountRecord {
            id: "1".into(),
            name: "OpenAI - Work".into(),
            provider: ProviderKind::Openai,
            api_key: "sk-1".into(),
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
        let (st, msg) = evaluate_metric(&openai, &sample_metric(Some(82.0), Some(18.0), Some(82.0)));
        assert_eq!(st, HealthStatus::Warning);
        assert!(msg.unwrap().contains("OpenAI - Work has reached 82%"));

        let vapi = AccountRecord {
            id: "2".into(),
            name: "Vapi Production".into(),
            provider: ProviderKind::Vapi,
            api_key: "key_1".into(),
            threshold: Some(ThresholdConfig {
                mode: ThresholdMode::DollarBalance,
                monthly_limit_usd: Some(50.0),
                warning_value: 10.0,
                critical_value: 5.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            }),
            enabled: true,
        };
        let (st, msg) = evaluate_metric(&vapi, &sample_metric(Some(46.0), Some(4.0), Some(92.0)));
        assert_eq!(st, HealthStatus::Critical);
        assert!(msg.unwrap().contains("Vapi Production balance is under $5.00"));

        let claude = AccountRecord {
            id: "3".into(),
            name: "Claude Console".into(),
            provider: ProviderKind::Claude,
            api_key: "sk-ant-1".into(),
            threshold: Some(ThresholdConfig {
                mode: ThresholdMode::DollarSpend,
                monthly_limit_usd: None,
                warning_value: 50.0,
                critical_value: 100.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            }),
            enabled: true,
        };
        let (st, msg) = evaluate_metric(&claude, &sample_metric(Some(102.4), None, None));
        assert_eq!(st, HealthStatus::Critical);
        assert!(msg.unwrap().contains("exceeded critical limit"));
    }

    #[test]
    fn notification_deduplication_and_recovery() {
        assert!(should_notify(None, HealthStatus::Warning));
        assert!(should_notify(Some(HealthStatus::Normal), HealthStatus::Warning));
        assert!(!should_notify(Some(HealthStatus::Warning), HealthStatus::Warning));
        assert!(should_notify(Some(HealthStatus::Warning), HealthStatus::Critical));
        assert!(!should_notify(Some(HealthStatus::Critical), HealthStatus::Critical));
        assert!(!should_notify(Some(HealthStatus::Critical), HealthStatus::Normal));
        assert!(should_notify(Some(HealthStatus::Normal), HealthStatus::Warning));
    }

    #[test]
    fn overall_health_ignores_disabled_accounts() {
        let accounts = vec![
            AccountRecord {
                id: "a".into(),
                name: "A".into(),
                provider: ProviderKind::Openai,
                api_key: "k".into(),
                threshold: None,
                enabled: true,
            },
            AccountRecord {
                id: "b".into(),
                name: "B".into(),
                provider: ProviderKind::Vapi,
                api_key: "k".into(),
                threshold: None,
                enabled: false,
            },
        ];
        let mut metrics = HashMap::new();
        metrics.insert(
            "a".into(),
            AccountMetricSnapshot {
                account_id: "a".into(),
                provider: ProviderKind::Openai,
                metric_mode: MetricMode::Spend,
                currency: "USD".into(),
                current_spend_usd: Some(5.0),
                remaining_balance_usd: None,
                limit_usd: None,
                usage_percent: None,
                primary_label: None,
                secondary_label: None,
                status: HealthStatus::Normal,
                status_reason: None,
                fetched_at: Utc::now(),
                error: None,
            },
        );
        metrics.insert(
            "b".into(),
            AccountMetricSnapshot {
                account_id: "b".into(),
                provider: ProviderKind::Vapi,
                metric_mode: MetricMode::Balance,
                currency: "USD".into(),
                current_spend_usd: None,
                remaining_balance_usd: Some(1.0),
                limit_usd: None,
                usage_percent: None,
                primary_label: None,
                secondary_label: None,
                status: HealthStatus::Critical,
                status_reason: None,
                fetched_at: Utc::now(),
                error: None,
            },
        );
        assert_eq!(compute_overall_health(&accounts, &metrics), HealthStatus::Normal);
    }
}
