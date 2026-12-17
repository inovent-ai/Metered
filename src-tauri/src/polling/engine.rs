use crate::models::{
    AccountMetricSnapshot, AccountRecord, AccountSummary, AppSettings, DashboardState,
    HealthStatus, MetricMode,
};
use crate::polling::thresholds::{compute_overall_health, evaluate_metric, should_notify};
use crate::providers::ProviderRegistry;
use crate::storage::{CacheStore, CachedMetricsFile, SecretStore};
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{Notify, RwLock};
use tokio::task::JoinSet;

pub const STATE_UPDATED_EVENT: &str = "metered://state-updated";

#[derive(Debug, Default)]
pub struct RuntimeState {
    pub summaries: Vec<AccountSummary>,
    pub metrics: HashMap<String, AccountMetricSnapshot>,
    pub settings: AppSettings,
    pub last_poll_at: Option<DateTime<Utc>>,
    pub is_polling: bool,
    pub last_notified_status: HashMap<String, HealthStatus>,
}

pub struct AppState {
    pub secret_store: Arc<dyn SecretStore>,
    pub cache_store: CacheStore,
    pub providers: ProviderRegistry,
    pub http_client: reqwest::Client,
    pub runtime: RwLock<RuntimeState>,
    pub refresh_signal: Notify,
    pub reschedule_signal: Notify,
}

impl AppState {
    pub fn initialize(
        secret_store: Arc<dyn SecretStore>,
        cache_store: CacheStore,
    ) -> Result<Self, String> {
        let vault = secret_store.load_vault().map_err(|e| e.to_string())?;
        let summaries = vault.accounts.iter().map(|a| a.to_summary()).collect();
        let settings = cache_store.load_settings().unwrap_or_default();
        let cached = cache_store.load_metrics().unwrap_or_default();

        let http_client = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .user_agent("Metered/0.1.0")
            .build()
            .map_err(|e| e.to_string())?;

        Ok(Self {
            secret_store,
            cache_store,
            providers: ProviderRegistry::new(),
            http_client,
            runtime: RwLock::new(RuntimeState {
                summaries,
                metrics: cached.metrics,
                settings,
                last_poll_at: cached.last_poll_at,
                is_polling: false,
                last_notified_status: cached.last_notified_status,
            }),
            refresh_signal: Notify::new(),
            reschedule_signal: Notify::new(),
        })
    }

    pub async fn dashboard_snapshot(&self) -> DashboardState {
        let rt = self.runtime.read().await;
        let enabled_statuses = rt
            .summaries
            .iter()
            .filter(|a| a.enabled)
            .filter_map(|a| rt.metrics.get(&a.id).map(|m| m.status));
        let overall_status = HealthStatus::overall_tray_health(enabled_statuses);

        DashboardState {
            accounts: rt.summaries.clone(),
            metrics: rt.metrics.clone(),
            settings: rt.settings.clone(),
            overall_status,
            last_poll_at: rt.last_poll_at,
            is_polling: rt.is_polling,
        }
    }

    pub async fn sync_summaries_from_vault(&self, accounts: &[AccountRecord]) {
        let mut rt = self.runtime.write().await;
        rt.summaries = accounts.iter().map(|a| a.to_summary()).collect();
        let valid_ids: std::collections::HashSet<&str> =
            accounts.iter().map(|a| a.id.as_str()).collect();
        rt.metrics.retain(|id, _| valid_ids.contains(id.as_str()));
        rt.last_notified_status
            .retain(|id, _| valid_ids.contains(id.as_str()));
    }
}

pub fn emit_and_sync_tray(app: &AppHandle, snapshot: &DashboardState) {
    let _ = app.emit(STATE_UPDATED_EVENT, snapshot);
    crate::tray::sync_tray(app, snapshot);
}

async fn fetch_account_snapshot(
    providers: &ProviderRegistry,
    http_client: &reqwest::Client,
    account: &AccountRecord,
    previous_snapshot: Option<&AccountMetricSnapshot>,
) -> AccountMetricSnapshot {
    let Some(adapter) = providers.get(account.provider) else {
        return AccountMetricSnapshot {
            account_id: account.id.clone(),
            provider: account.provider,
            metric_mode: MetricMode::Spend,
            currency: "USD".into(),
            current_spend_usd: None,
            remaining_balance_usd: None,
            limit_usd: None,
            usage_percent: None,
            primary_label: None,
            secondary_label: None,
            status: HealthStatus::Error,
            status_reason: Some("Missing provider adapter".into()),
            fetched_at: Utc::now(),
            error: Some("Unsupported provider".into()),
        };
    };

    match adapter.fetch_metrics(http_client, account).await {
        Ok(metric) => {
            let (status, reason) = evaluate_metric(account, &metric);
            AccountMetricSnapshot {
                account_id: account.id.clone(),
                provider: account.provider,
                metric_mode: metric.metric_mode,
                currency: metric.currency,
                current_spend_usd: metric.current_spend_usd,
                remaining_balance_usd: metric.remaining_balance_usd,
                limit_usd: metric.limit_usd,
                usage_percent: metric.usage_percent,
                primary_label: metric.primary_label,
                secondary_label: metric.secondary_label,
                status,
                status_reason: reason,
                fetched_at: metric.fetched_at,
                error: None,
            }
        }
        Err(err) => {
            let prev = previous_snapshot;
            AccountMetricSnapshot {
                account_id: account.id.clone(),
                provider: account.provider,
                metric_mode: prev
                    .map(|p| p.metric_mode)
                    .unwrap_or(MetricMode::Spend),
                currency: "USD".into(),
                current_spend_usd: prev.and_then(|p| p.current_spend_usd),
                remaining_balance_usd: prev.and_then(|p| p.remaining_balance_usd),
                limit_usd: prev.and_then(|p| p.limit_usd),
                usage_percent: prev.and_then(|p| p.usage_percent),
                primary_label: prev.and_then(|p| p.primary_label.clone()),
                secondary_label: prev.and_then(|p| p.secondary_label.clone()),
                status: HealthStatus::Error,
                status_reason: Some(err.to_string()),
                fetched_at: Utc::now(),
                error: Some(err.to_string()),
            }
        }
    }
}

pub async fn poll_all_accounts(app: &AppHandle, state: &AppState) -> Result<DashboardState, String> {
    {
        let mut rt = state.runtime.write().await;
        if rt.is_polling {
            drop(rt);
            return Ok(state.dashboard_snapshot().await);
        }
        rt.is_polling = true;
    }
    emit_and_sync_tray(app, &state.dashboard_snapshot().await);

    let vault = match state.secret_store.load_vault() {
        Ok(v) => v,
        Err(e) => {
            let mut rt = state.runtime.write().await;
            rt.is_polling = false;
            drop(rt);
            emit_and_sync_tray(app, &state.dashboard_snapshot().await);
            return Err(e.to_string());
        }
    };

    let previous_metrics = {
        let rt = state.runtime.read().await;
        rt.metrics.clone()
    };

    let mut join_set = JoinSet::new();
    for account in vault.accounts.iter().filter(|a| a.enabled).cloned() {
        let adapter_opt = state.providers.get(account.provider).cloned();
        let client = state.http_client.clone();
        let prev = previous_metrics.get(&account.id).cloned();
        join_set.spawn(async move {
            let snapshot = match adapter_opt {
                Some(adapter) => match adapter.fetch_metrics(&client, &account).await {
                    Ok(metric) => {
                        let (status, reason) = evaluate_metric(&account, &metric);
                        AccountMetricSnapshot {
                            account_id: account.id.clone(),
                            provider: account.provider,
                            metric_mode: metric.metric_mode,
                            currency: metric.currency,
                            current_spend_usd: metric.current_spend_usd,
                            remaining_balance_usd: metric.remaining_balance_usd,
                            limit_usd: metric.limit_usd,
                            usage_percent: metric.usage_percent,
                            primary_label: metric.primary_label,
                            secondary_label: metric.secondary_label,
                            status,
                            status_reason: reason,
                            fetched_at: metric.fetched_at,
                            error: None,
                        }
                    }
                    Err(err) => AccountMetricSnapshot {
                        account_id: account.id.clone(),
                        provider: account.provider,
                        metric_mode: prev.as_ref().map(|p| p.metric_mode).unwrap_or(MetricMode::Spend),
                        currency: "USD".into(),
                        current_spend_usd: prev.as_ref().and_then(|p| p.current_spend_usd),
                        remaining_balance_usd: prev.as_ref().and_then(|p| p.remaining_balance_usd),
                        limit_usd: prev.as_ref().and_then(|p| p.limit_usd),
                        usage_percent: prev.as_ref().and_then(|p| p.usage_percent),
                        primary_label: prev.as_ref().and_then(|p| p.primary_label.clone()),
                        secondary_label: prev.as_ref().and_then(|p| p.secondary_label.clone()),
                        status: HealthStatus::Error,
                        status_reason: Some(err.to_string()),
                        fetched_at: Utc::now(),
                        error: Some(err.to_string()),
                    },
                },
                None => AccountMetricSnapshot {
                    account_id: account.id.clone(),
                    provider: account.provider,
                    metric_mode: MetricMode::Spend,
                    currency: "USD".into(),
                    current_spend_usd: None,
                    remaining_balance_usd: None,
                    limit_usd: None,
                    usage_percent: None,
                    primary_label: None,
                    secondary_label: None,
                    status: HealthStatus::Error,
                    status_reason: Some("Unsupported provider".into()),
                    fetched_at: Utc::now(),
                    error: Some("Unsupported provider".into()),
                },
            };
            (account, snapshot)
        });
    }

    let mut results = Vec::new();
    while let Some(res) = join_set.join_next().await {
        if let Ok(pair) = res {
            results.push(pair);
        }
    }

    let mut pending_notifications = Vec::new();
    let now = Utc::now();

    let cache_snapshot = {
        let mut rt = state.runtime.write().await;
        rt.summaries = vault.accounts.iter().map(|a| a.to_summary()).collect();
        let valid_ids: std::collections::HashSet<String> =
            vault.accounts.iter().map(|a| a.id.clone()).collect();
        rt.metrics.retain(|id, _| valid_ids.contains(id));
        rt.last_notified_status
            .retain(|id, _| valid_ids.contains(id));

        for (account, snapshot) in results {
            let prev_notified = rt.last_notified_status.get(&account.id).copied();
            if rt.settings.notifications_enabled && should_notify(prev_notified, snapshot.status) {
                if let Some(reason) = &snapshot.status_reason {
                    pending_notifications.push(reason.clone());
                }
            }
            if snapshot.status != HealthStatus::Error {
                rt.last_notified_status
                    .insert(account.id.clone(), snapshot.status);
            }
            rt.metrics.insert(account.id.clone(), snapshot);
        }

        if !vault.accounts.is_empty() {
            rt.last_poll_at = Some(now);
        }
        rt.is_polling = false;

        let _ = compute_overall_health(&vault.accounts, &rt.metrics);

        CachedMetricsFile {
            metrics: rt.metrics.clone(),
            last_poll_at: rt.last_poll_at,
            last_notified_status: rt.last_notified_status.clone(),
        }
    };

    let _ = state.cache_store.save_metrics(&cache_snapshot);

    for body in pending_notifications {
        let _ = app
            .notification()
            .builder()
            .title("Metered Alert")
            .body(body)
            .show();
    }

    let dashboard = state.dashboard_snapshot().await;
    emit_and_sync_tray(app, &dashboard);
    Ok(dashboard)
}

pub async fn poll_single_account(
    app: &AppHandle,
    state: &AppState,
    account_id: &str,
) -> Result<DashboardState, String> {
    let vault = state.secret_store.load_vault().map_err(|e| e.to_string())?;
    let account = vault
        .accounts
        .iter()
        .find(|a| a.id == account_id)
        .cloned()
        .ok_or_else(|| format!("Account '{account_id}' not found."))?;

    let prev = {
        let rt = state.runtime.read().await;
        rt.metrics.get(account_id).cloned()
    };

    let snapshot =
        fetch_account_snapshot(&state.providers, &state.http_client, &account, prev.as_ref())
            .await;

    let mut notify_msg: Option<String> = None;
    let cache_snapshot = {
        let mut rt = state.runtime.write().await;
        let prev_notified = rt.last_notified_status.get(&account.id).copied();
        if rt.settings.notifications_enabled && should_notify(prev_notified, snapshot.status) {
            notify_msg = snapshot.status_reason.clone();
        }
        if snapshot.status != HealthStatus::Error {
            rt.last_notified_status
                .insert(account.id.clone(), snapshot.status);
        }
        rt.metrics.insert(account.id.clone(), snapshot);
        rt.last_poll_at = Some(Utc::now());

        CachedMetricsFile {
            metrics: rt.metrics.clone(),
            last_poll_at: rt.last_poll_at,
            last_notified_status: rt.last_notified_status.clone(),
        }
    };

    let _ = state.cache_store.save_metrics(&cache_snapshot);

    if let Some(body) = notify_msg {
        let _ = app
            .notification()
            .builder()
            .title("Metered Alert")
            .body(body)
            .show();
    }

    let dashboard = state.dashboard_snapshot().await;
    emit_and_sync_tray(app, &dashboard);
    Ok(dashboard)
}

pub fn start_background_poller(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        let has_accounts = {
            let rt = state.runtime.read().await;
            !rt.summaries.is_empty()
        };
        if has_accounts {
            let _ = poll_all_accounts(&app, &state).await;
        }

        loop {
            let interval_mins = {
                let rt = state.runtime.read().await;
                rt.settings.poll_interval_minutes.clamp(1, 120)
            };
            let sleep = tokio::time::sleep(Duration::from_secs(interval_mins * 60));
            tokio::pin!(sleep);

            tokio::select! {
                _ = &mut sleep => {
                    let _ = poll_all_accounts(&app, &state).await;
                }
                _ = state.refresh_signal.notified() => {
                    let _ = poll_all_accounts(&app, &state).await;
                }
                _ = state.reschedule_signal.notified() => {
                    // Restart sleep with updated interval
                }
            }
        }
    });
}
