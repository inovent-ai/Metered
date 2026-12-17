use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt;

fn default_true() -> bool {
    true
}

fn default_poll_interval() -> u64 {
    10
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Openai,
    Vapi,
    Claude,
    Dataforseo,
    Perplexity,
    Gemini,
    Grok,
}

impl ProviderKind {
    pub fn display_name(self) -> &'static str {
        match self {
            ProviderKind::Openai => "OpenAI",
            ProviderKind::Vapi => "Vapi",
            ProviderKind::Claude => "Claude",
            ProviderKind::Dataforseo => "DataForSEO",
            ProviderKind::Perplexity => "Perplexity",
            ProviderKind::Gemini => "Gemini",
            ProviderKind::Grok => "Grok",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            ProviderKind::Openai => "OpenAI",
            ProviderKind::Vapi => "Vapi",
            ProviderKind::Claude => "Claude",
            ProviderKind::Dataforseo => "DataForSEO",
            ProviderKind::Perplexity => "Perplexity",
            ProviderKind::Gemini => "Gemini",
            ProviderKind::Grok => "Grok",
        }
    }

    pub fn default_threshold(self) -> ThresholdConfig {
        match self {
            ProviderKind::Openai => ThresholdConfig {
                mode: ThresholdMode::Percentage,
                monthly_limit_usd: Some(100.0),
                warning_value: 80.0,
                critical_value: 95.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            },
            ProviderKind::Claude => ThresholdConfig {
                mode: ThresholdMode::Percentage,
                monthly_limit_usd: Some(100.0),
                warning_value: 80.0,
                critical_value: 95.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            },
            ProviderKind::Vapi => ThresholdConfig {
                mode: ThresholdMode::DollarSpend,
                monthly_limit_usd: None,
                warning_value: 20.0,
                critical_value: 50.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            },
            ProviderKind::Dataforseo => ThresholdConfig {
                mode: ThresholdMode::DollarBalance,
                monthly_limit_usd: None,
                warning_value: 15.0,
                critical_value: 5.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            },
            ProviderKind::Perplexity => ThresholdConfig {
                mode: ThresholdMode::Percentage,
                monthly_limit_usd: Some(50.0),
                warning_value: 80.0,
                critical_value: 95.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            },
            ProviderKind::Gemini => ThresholdConfig {
                mode: ThresholdMode::DollarSpend,
                monthly_limit_usd: None,
                warning_value: 20.0,
                critical_value: 50.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            },
            ProviderKind::Grok => ThresholdConfig {
                mode: ThresholdMode::DollarBalance,
                monthly_limit_usd: None,
                warning_value: 15.0,
                critical_value: 5.0,
                balance_snapshot_usd: None,
                balance_snapshot_at: None,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThresholdMode {
    Percentage,
    DollarBalance,
    DollarSpend,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThresholdConfig {
    pub mode: ThresholdMode,
    #[serde(default)]
    pub monthly_limit_usd: Option<f64>,
    pub warning_value: f64,
    pub critical_value: f64,
    #[serde(default)]
    pub balance_snapshot_usd: Option<f64>,
    #[serde(default)]
    pub balance_snapshot_at: Option<DateTime<Utc>>,
}

impl ThresholdConfig {
    pub fn validate(&self) -> Result<(), String> {
        if !self.warning_value.is_finite() || self.warning_value < 0.0 {
            return Err("Warning threshold must be a non-negative number.".into());
        }
        if !self.critical_value.is_finite() || self.critical_value < 0.0 {
            return Err("Critical threshold must be a non-negative number.".into());
        }
        if let Some(limit) = self.monthly_limit_usd {
            if !limit.is_finite() || limit <= 0.0 {
                return Err("Monthly limit / budget must be greater than $0.".into());
            }
        }
        if let Some(snapshot) = self.balance_snapshot_usd {
            if !snapshot.is_finite() || snapshot < 0.0 {
                return Err("Current balance calibration must be $0 or greater.".into());
            }
        }
        match self.mode {
            ThresholdMode::Percentage => {
                if self.warning_value >= self.critical_value {
                    return Err(
                        "Warning percentage must be lower than critical percentage.".into(),
                    );
                }
                if self.critical_value > 100.0 {
                    return Err("Critical percentage cannot exceed 100%.".into());
                }
            }
            ThresholdMode::DollarSpend => {
                if self.warning_value >= self.critical_value {
                    return Err("Warning spend must be lower than critical spend.".into());
                }
            }
            ThresholdMode::DollarBalance => {
                if self.warning_value <= self.critical_value {
                    return Err(
                        "Warning balance must be higher than critical balance (e.g. warn at $10, critical at $5)."
                            .into(),
                    );
                }
            }
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountRecord {
    pub id: String,
    pub name: String,
    pub provider: ProviderKind,
    pub api_key: String,
    #[serde(default)]
    pub threshold: Option<ThresholdConfig>,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

impl fmt::Debug for AccountRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AccountRecord")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("provider", &self.provider)
            .field("api_key", &"[REDACTED]")
            .field("threshold", &self.threshold)
            .field("enabled", &self.enabled)
            .finish()
    }
}

impl AccountRecord {
    pub fn effective_threshold(&self) -> ThresholdConfig {
        self.threshold
            .clone()
            .unwrap_or_else(|| self.provider.default_threshold())
    }

    pub fn to_summary(&self) -> AccountSummary {
        AccountSummary {
            id: self.id.clone(),
            name: self.name.clone(),
            provider: self.provider,
            masked_key: mask_secret(&self.api_key),
            threshold: self.effective_threshold(),
            enabled: self.enabled,
        }
    }
}

pub fn mask_secret(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return "••••".to_string();
    }
    if let Some((login, _)) = trimmed.split_once(':') {
        let safe_login: String = login.chars().take(12).collect();
        return format!("{safe_login}:••••");
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 8 {
        return "••••".to_string();
    }
    let prefix: String = chars.iter().take(4).collect();
    let suffix: String = chars.iter().skip(chars.len() - 4).collect();
    format!("{prefix}••••{suffix}")
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AccountsVault {
    #[serde(default)]
    pub accounts: Vec<AccountRecord>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountSummary {
    pub id: String,
    pub name: String,
    pub provider: ProviderKind,
    pub masked_key: String,
    pub threshold: ThresholdConfig,
    pub enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    Normal,
    Warning,
    Critical,
    Error,
    Unknown,
}

impl HealthStatus {
    pub fn severity_rank(self) -> u8 {
        match self {
            HealthStatus::Critical => 3,
            HealthStatus::Warning | HealthStatus::Error => 2,
            HealthStatus::Normal => 1,
            HealthStatus::Unknown => 0,
        }
    }

    pub fn tray_label(self) -> &'static str {
        match self {
            HealthStatus::Normal => "All Normal",
            HealthStatus::Warning => "Warning",
            HealthStatus::Critical => "Critical",
            HealthStatus::Error => "Sync Attention Needed",
            HealthStatus::Unknown => "Idle",
        }
    }

    pub fn overall_tray_health<I>(statuses: I) -> HealthStatus
    where
        I: IntoIterator<Item = HealthStatus>,
    {
        let mut worst = HealthStatus::Unknown;
        for status in statuses {
            if status.severity_rank() > worst.severity_rank() {
                worst = status;
            } else if status.severity_rank() == worst.severity_rank()
                && status == HealthStatus::Warning
                && worst == HealthStatus::Error
            {
                worst = HealthStatus::Warning;
            }
        }
        if worst == HealthStatus::Unknown {
            HealthStatus::Normal
        } else {
            worst
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MetricMode {
    Balance,
    Spend,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProviderMetric {
    pub metric_mode: MetricMode,
    pub currency: String,
    pub current_spend_usd: Option<f64>,
    pub remaining_balance_usd: Option<f64>,
    pub limit_usd: Option<f64>,
    pub usage_percent: Option<f64>,
    #[serde(default)]
    pub primary_label: Option<String>,
    pub secondary_label: Option<String>,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccountMetricSnapshot {
    pub account_id: String,
    pub provider: ProviderKind,
    pub metric_mode: MetricMode,
    pub currency: String,
    pub current_spend_usd: Option<f64>,
    pub remaining_balance_usd: Option<f64>,
    pub limit_usd: Option<f64>,
    pub usage_percent: Option<f64>,
    #[serde(default)]
    pub primary_label: Option<String>,
    pub secondary_label: Option<String>,
    pub status: HealthStatus,
    pub status_reason: Option<String>,
    pub fetched_at: DateTime<Utc>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_poll_interval")]
    pub poll_interval_minutes: u64,
    #[serde(default = "default_true")]
    pub notifications_enabled: bool,
    #[serde(default)]
    pub theme: ThemePreference,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            poll_interval_minutes: default_poll_interval(),
            notifications_enabled: true,
            theme: ThemePreference::System,
        }
    }
}

impl AppSettings {
    pub fn clamped(mut self) -> Self {
        self.poll_interval_minutes = self.poll_interval_minutes.clamp(1, 120);
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardState {
    pub accounts: Vec<AccountSummary>,
    pub metrics: HashMap<String, AccountMetricSnapshot>,
    pub settings: AppSettings,
    pub overall_status: HealthStatus,
    pub last_poll_at: Option<DateTime<Utc>>,
    pub is_polling: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateAccountInput {
    pub name: String,
    pub provider: ProviderKind,
    pub api_key: String,
    pub threshold: ThresholdConfig,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateAccountInput {
    pub id: String,
    pub name: String,
    pub provider: ProviderKind,
    pub api_key: Option<String>,
    pub threshold: ThresholdConfig,
    pub enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TestConnectionInput {
    pub account_id: Option<String>,
    pub name: Option<String>,
    pub provider: ProviderKind,
    pub api_key: Option<String>,
    pub threshold: Option<ThresholdConfig>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TestConnectionResult {
    pub ok: bool,
    pub summary: String,
    pub metric: Option<ProviderMetric>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_minimal_spec_vault_json() {
        let raw = r#"{
          "accounts": [
            {
              "id": "uuid-1",
              "name": "OpenAI - Personal",
              "provider": "openai",
              "api_key": "sk-secret-123456"
            },
            {
              "id": "uuid-5",
              "name": "DataForSEO Main",
              "provider": "dataforseo",
              "api_key": "login@example.com:hashvalue"
            }
          ]
        }"#;

        let vault: AccountsVault = serde_json::from_str(raw).expect("parse minimal vault json");
        assert_eq!(vault.accounts.len(), 2);
        assert_eq!(vault.accounts[0].provider, ProviderKind::Openai);
        assert!(vault.accounts[0].enabled);
        assert!(vault.accounts[0].threshold.is_none());
        assert_eq!(
            vault.accounts[0].effective_threshold().mode,
            ThresholdMode::Percentage
        );
        assert_eq!(
            vault.accounts[1].to_summary().masked_key,
            "login@exampl:••••"
        );
    }

    #[test]
    fn account_debug_redacts_api_key() {
        let rec = AccountRecord {
            id: "1".into(),
            name: "Test".into(),
            provider: ProviderKind::Claude,
            api_key: "sk-ant-super-secret-token-value".into(),
            threshold: None,
            enabled: true,
        };
        let debug_str = format!("{rec:?}");
        assert!(!debug_str.contains("super-secret"));
        assert!(debug_str.contains("[REDACTED]"));
    }

    #[test]
    fn overall_tray_health_picks_worst_status() {
        assert_eq!(
            HealthStatus::overall_tray_health([HealthStatus::Normal, HealthStatus::Warning]),
            HealthStatus::Warning
        );
        assert_eq!(
            HealthStatus::overall_tray_health([
                HealthStatus::Normal,
                HealthStatus::Warning,
                HealthStatus::Critical
            ]),
            HealthStatus::Critical
        );
        assert_eq!(
            HealthStatus::overall_tray_health([]),
            HealthStatus::Normal
        );
    }

    #[test]
    fn threshold_validation_rejects_inverted_values() {
        let bad_pct = ThresholdConfig {
            mode: ThresholdMode::Percentage,
            monthly_limit_usd: Some(50.0),
            warning_value: 90.0,
            critical_value: 80.0,
            balance_snapshot_usd: None,
            balance_snapshot_at: None,
        };
        assert!(bad_pct.validate().is_err());

        let bad_bal = ThresholdConfig {
            mode: ThresholdMode::DollarBalance,
            monthly_limit_usd: None,
            warning_value: 5.0,
            critical_value: 10.0,
            balance_snapshot_usd: None,
            balance_snapshot_at: None,
        };
        assert!(bad_bal.validate().is_err());
    }
}
