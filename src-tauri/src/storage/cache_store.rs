use crate::models::{AccountMetricSnapshot, AppSettings, HealthStatus};
use crate::storage::keyring_store::StorageError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CachedMetricsFile {
    #[serde(default)]
    pub metrics: HashMap<String, AccountMetricSnapshot>,
    #[serde(default)]
    pub last_poll_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub last_notified_status: HashMap<String, HealthStatus>,
}

#[derive(Debug, Clone)]
pub struct CacheStore {
    base_dir: PathBuf,
}

impl CacheStore {
    pub fn new(base_dir: PathBuf) -> Result<Self, StorageError> {
        fs::create_dir_all(&base_dir).map_err(|e| StorageError::Io(e.to_string()))?;
        Ok(Self { base_dir })
    }

    pub fn settings_path(&self) -> PathBuf {
        self.base_dir.join("settings.json")
    }

    pub fn metrics_path(&self) -> PathBuf {
        self.base_dir.join("metrics_cache.json")
    }

    pub fn load_settings(&self) -> Result<AppSettings, StorageError> {
        let path = self.settings_path();
        if !path.exists() {
            return Ok(AppSettings::default());
        }
        let raw = fs::read_to_string(&path).map_err(|e| StorageError::Io(e.to_string()))?;
        let settings: AppSettings =
            serde_json::from_str(&raw).map_err(|e| StorageError::Serialization(e.to_string()))?;
        Ok(settings.clamped())
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), StorageError> {
        let clamped = settings.clone().clamped();
        let json = serde_json::to_string_pretty(&clamped)
            .map_err(|e| StorageError::Serialization(e.to_string()))?;
        atomic_write(&self.settings_path(), json.as_bytes())
    }

    pub fn load_metrics(&self) -> Result<CachedMetricsFile, StorageError> {
        let path = self.metrics_path();
        if !path.exists() {
            return Ok(CachedMetricsFile::default());
        }
        let raw = fs::read_to_string(&path).map_err(|e| StorageError::Io(e.to_string()))?;
        serde_json::from_str(&raw).map_err(|e| StorageError::Serialization(e.to_string()))
    }

    pub fn save_metrics(&self, cache: &CachedMetricsFile) -> Result<(), StorageError> {
        let json = serde_json::to_string_pretty(cache)
            .map_err(|e| StorageError::Serialization(e.to_string()))?;
        atomic_write(&self.metrics_path(), json.as_bytes())
    }

    pub fn clear_metrics(&self) -> Result<(), StorageError> {
        let path = self.metrics_path();
        if path.exists() {
            fs::remove_file(&path).map_err(|e| StorageError::Io(e.to_string()))?;
        }
        Ok(())
    }
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), StorageError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| StorageError::Io(e.to_string()))?;
    }
    let tmp_name = format!(
        ".{}.tmp.{}",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("metered"),
        uuid::Uuid::new_v4()
    );
    let tmp_path = path.with_file_name(tmp_name);
    fs::write(&tmp_path, bytes).map_err(|e| StorageError::Io(e.to_string()))?;
    fs::rename(&tmp_path, path).map_err(|e| StorageError::Io(e.to_string()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{MetricMode, ProviderKind, ThemePreference};

    #[test]
    fn cache_store_persists_settings_and_metrics_without_secrets() {
        let dir = std::env::temp_dir().join(format!("metered-test-{}", uuid::Uuid::new_v4()));
        let store = CacheStore::new(dir.clone()).unwrap();

        let settings = AppSettings {
            poll_interval_minutes: 15,
            notifications_enabled: false,
            theme: ThemePreference::Dark,
        };
        store.save_settings(&settings).unwrap();
        assert_eq!(store.load_settings().unwrap(), settings);

        let mut cache = CachedMetricsFile::default();
        cache.metrics.insert(
            "acc-1".into(),
            AccountMetricSnapshot {
                account_id: "acc-1".into(),
                provider: ProviderKind::Dataforseo,
                metric_mode: MetricMode::Balance,
                currency: "USD".into(),
                current_spend_usd: None,
                remaining_balance_usd: Some(42.5),
                limit_usd: Some(100.0),
                usage_percent: Some(57.5),
                primary_label: None,
                secondary_label: Some("Deposited $100.00".into()),
                status: HealthStatus::Normal,
                status_reason: None,
                fetched_at: Utc::now(),
                error: None,
            },
        );
        store.save_metrics(&cache).unwrap();
        let loaded = store.load_metrics().unwrap();
        assert_eq!(
            loaded.metrics.get("acc-1").unwrap().remaining_balance_usd,
            Some(42.5)
        );

        store.clear_metrics().unwrap();
        assert!(store.load_metrics().unwrap().metrics.is_empty());

        let _ = fs::remove_dir_all(dir);
    }
}
