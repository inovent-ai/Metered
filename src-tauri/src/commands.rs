use crate::models::{
    AccountRecord, AppSettings, CreateAccountInput, DashboardState, ProviderMetric,
    TestConnectionInput, TestConnectionResult, ThresholdConfig, UpdateAccountInput,
};
use crate::polling::{emit_and_sync_tray, poll_all_accounts, poll_single_account, AppState};
use chrono::Utc;
use tauri::{AppHandle, State};
use tauri_plugin_notification::NotificationExt;

fn normalize_threshold(
    mut incoming: ThresholdConfig,
    previous: Option<&ThresholdConfig>,
) -> ThresholdConfig {
    match incoming.balance_snapshot_usd {
        Some(val) => {
            let unchanged = previous
                .and_then(|p| p.balance_snapshot_usd)
                .is_some_and(|prev_val| (prev_val - val).abs() < 1e-9);
            if !unchanged || incoming.balance_snapshot_at.is_none() {
                incoming.balance_snapshot_at = Some(Utc::now());
            }
        }
        None => {
            incoming.balance_snapshot_at = None;
        }
    }
    incoming
}

fn format_test_summary(metric: &ProviderMetric) -> String {
    match (metric.remaining_balance_usd, metric.current_spend_usd, metric.limit_usd) {
        (Some(rem), _, Some(limit)) if metric.metric_mode == crate::models::MetricMode::Balance => {
            format!("Connected — Balance: ${rem:.2} (Limit/Total: ${limit:.2})")
        }
        (Some(rem), _, None) => format!("Connected — Balance: ${rem:.2}"),
        (_, Some(spend), Some(limit)) => {
            format!("Connected — MTD Spend: ${spend:.2} / ${limit:.2}")
        }
        (_, Some(spend), None) => format!("Connected — MTD Spend: ${spend:.2}"),
        _ => match (&metric.primary_label, &metric.secondary_label) {
            (Some(p), Some(s)) => format!("Connected — {p} ({s})"),
            (Some(p), None) => format!("Connected — {p}"),
            _ => "Connection verified".to_string(),
        },
    }
}

#[tauri::command]
pub async fn get_dashboard_state(state: State<'_, AppState>) -> Result<DashboardState, String> {
    Ok(state.dashboard_snapshot().await)
}

#[tauri::command]
pub async fn add_account(
    app: AppHandle,
    state: State<'_, AppState>,
    input: CreateAccountInput,
) -> Result<DashboardState, String> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err("Account name cannot be empty.".into());
    }
    let api_key = input.api_key.trim().to_string();
    if api_key.is_empty() {
        return Err("API key cannot be empty.".into());
    }
    input.threshold.validate()?;
    let threshold = normalize_threshold(input.threshold, None);

    let id = uuid::Uuid::new_v4().to_string();
    let record = AccountRecord {
        id: id.clone(),
        name,
        provider: input.provider,
        api_key,
        threshold: Some(threshold),
        enabled: input.enabled,
    };

    let mut vault = state.secret_store.load_vault().map_err(|e| e.to_string())?;
    vault.accounts.push(record);
    state
        .secret_store
        .save_vault(&vault)
        .map_err(|e| e.to_string())?;
    state.sync_summaries_from_vault(&vault.accounts).await;

    if input.enabled {
        let _ = poll_single_account(&app, &state, &id).await;
    } else {
        emit_and_sync_tray(&app, &state.dashboard_snapshot().await);
    }

    Ok(state.dashboard_snapshot().await)
}

#[tauri::command]
pub async fn update_account(
    app: AppHandle,
    state: State<'_, AppState>,
    input: UpdateAccountInput,
) -> Result<DashboardState, String> {
    let name = input.name.trim().to_string();
    if name.is_empty() {
        return Err("Account name cannot be empty.".into());
    }
    input.threshold.validate()?;

    let mut vault = state.secret_store.load_vault().map_err(|e| e.to_string())?;
    let target = vault
        .accounts
        .iter_mut()
        .find(|a| a.id == input.id)
        .ok_or_else(|| format!("Account '{}' not found.", input.id))?;

    let threshold = normalize_threshold(input.threshold, target.threshold.as_ref());

    target.name = name;
    target.provider = input.provider;
    target.threshold = Some(threshold);
    target.enabled = input.enabled;

    if let Some(raw_key) = input.api_key {
        let trimmed = raw_key.trim();
        if !trimmed.is_empty() {
            target.api_key = trimmed.to_string();
        }
    }

    state
        .secret_store
        .save_vault(&vault)
        .map_err(|e| e.to_string())?;
    state.sync_summaries_from_vault(&vault.accounts).await;
    {
        let mut rt = state.runtime.write().await;
        rt.last_notified_status.remove(&input.id);
    }

    if input.enabled {
        let _ = poll_single_account(&app, &state, &input.id).await;
    } else {
        emit_and_sync_tray(&app, &state.dashboard_snapshot().await);
    }

    Ok(state.dashboard_snapshot().await)
}

#[tauri::command]
pub async fn rename_account(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> Result<DashboardState, String> {
    let trimmed = name.trim().to_string();
    if trimmed.is_empty() {
        return Err("Account name cannot be empty.".into());
    }

    let mut vault = state.secret_store.load_vault().map_err(|e| e.to_string())?;
    let target = vault
        .accounts
        .iter_mut()
        .find(|a| a.id == id)
        .ok_or_else(|| format!("Account '{id}' not found."))?;
    target.name = trimmed;

    state
        .secret_store
        .save_vault(&vault)
        .map_err(|e| e.to_string())?;
    state.sync_summaries_from_vault(&vault.accounts).await;

    let dashboard = state.dashboard_snapshot().await;
    emit_and_sync_tray(&app, &dashboard);
    Ok(dashboard)
}

#[tauri::command]
pub async fn delete_account(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<DashboardState, String> {
    let mut vault = state.secret_store.load_vault().map_err(|e| e.to_string())?;
    let before = vault.accounts.len();
    vault.accounts.retain(|a| a.id != id);
    if vault.accounts.len() == before {
        return Err(format!("Account '{id}' not found."));
    }

    state
        .secret_store
        .save_vault(&vault)
        .map_err(|e| e.to_string())?;
    state.sync_summaries_from_vault(&vault.accounts).await;

    let cache_file = {
        let rt = state.runtime.read().await;
        crate::storage::CachedMetricsFile {
            metrics: rt.metrics.clone(),
            last_poll_at: rt.last_poll_at,
            last_notified_status: rt.last_notified_status.clone(),
        }
    };
    let _ = state.cache_store.save_metrics(&cache_file);

    let dashboard = state.dashboard_snapshot().await;
    emit_and_sync_tray(&app, &dashboard);
    Ok(dashboard)
}

#[tauri::command]
pub async fn test_account_connection(
    state: State<'_, AppState>,
    input: TestConnectionInput,
) -> Result<TestConnectionResult, String> {
    let existing = if let Some(acc_id) = &input.account_id {
        let vault = state.secret_store.load_vault().map_err(|e| e.to_string())?;
        vault.accounts.into_iter().find(|a| &a.id == acc_id)
    } else {
        None
    };

    let api_key = match input.api_key {
        Some(k) if !k.trim().is_empty() => k.trim().to_string(),
        _ => existing
            .as_ref()
            .map(|a| a.api_key.clone())
            .ok_or_else(|| "API key is required to test connection.".to_string())?,
    };

    let threshold = input
        .threshold
        .map(|t| normalize_threshold(t, existing.as_ref().and_then(|a| a.threshold.as_ref())))
        .or_else(|| existing.as_ref().and_then(|a| a.threshold.clone()));

    let probe = AccountRecord {
        id: input
            .account_id
            .unwrap_or_else(|| "connection-test".to_string()),
        name: input
            .name
            .or_else(|| existing.map(|a| a.name))
            .unwrap_or_else(|| "Test Account".to_string()),
        provider: input.provider,
        api_key,
        threshold,
        enabled: true,
    };

    let adapter = state
        .providers
        .get(input.provider)
        .ok_or_else(|| "Unsupported provider.".to_string())?;

    match adapter.fetch_metrics(&state.http_client, &probe).await {
        Ok(metric) => Ok(TestConnectionResult {
            ok: true,
            summary: format_test_summary(&metric),
            metric: Some(metric),
        }),
        Err(err) => Ok(TestConnectionResult {
            ok: false,
            summary: err.to_string(),
            metric: None,
        }),
    }
}

#[tauri::command]
pub async fn refresh_now(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: Option<String>,
) -> Result<DashboardState, String> {
    match account_id {
        Some(id) => poll_single_account(&app, &state, &id).await,
        None => poll_all_accounts(&app, &state).await,
    }
}

#[tauri::command]
pub async fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<DashboardState, String> {
    let clamped = settings.clamped();
    state
        .cache_store
        .save_settings(&clamped)
        .map_err(|e| e.to_string())?;

    {
        let mut rt = state.runtime.write().await;
        rt.settings = clamped;
    }
    state.reschedule_signal.notify_one();

    let dashboard = state.dashboard_snapshot().await;
    emit_and_sync_tray(&app, &dashboard);
    Ok(dashboard)
}

#[tauri::command]
pub async fn send_test_notification(app: AppHandle) -> Result<(), String> {
    app.notification()
        .builder()
        .title("Metered Alert")
        .body("Test notification: desktop alerts are working.")
        .show()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn clear_metrics_cache(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DashboardState, String> {
    state
        .cache_store
        .clear_metrics()
        .map_err(|e| e.to_string())?;
    {
        let mut rt = state.runtime.write().await;
        rt.metrics.clear();
        rt.last_poll_at = None;
        rt.last_notified_status.clear();
    }
    let dashboard = state.dashboard_snapshot().await;
    emit_and_sync_tray(&app, &dashboard);
    Ok(dashboard)
}
