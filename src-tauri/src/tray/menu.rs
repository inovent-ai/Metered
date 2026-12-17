use crate::models::{
    AccountMetricSnapshot, AccountSummary, DashboardState, HealthStatus, MetricMode,
};
use crate::tray::icon::render_tray_icon;
use chrono::{DateTime, Utc};
use serde::Serialize;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::{AppHandle, Emitter, Manager, Wry};

pub const TRAY_ID: &str = "metered-tray";
pub const NAVIGATE_EVENT: &str = "metered://navigate";

pub const MENU_CONNECT_ACCOUNT: &str = "connect_account";
pub const MENU_REFRESH_NOW: &str = "refresh_now";
pub const MENU_OPEN_SETTINGS: &str = "open_settings";
pub const MENU_QUIT: &str = "quit";
pub const MENU_ACCOUNT_PREFIX: &str = "account:";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NavigatePayload {
    pub tab: String,
    pub account_id: Option<String>,
}

fn status_glyph(status: HealthStatus) -> &'static str {
    match status {
        HealthStatus::Normal => "🟢",
        HealthStatus::Warning | HealthStatus::Error => "🟡",
        HealthStatus::Critical => "🔴",
        HealthStatus::Unknown => "⚪",
    }
}

fn format_account_metric(
    account: &AccountSummary,
    snapshot: Option<&AccountMetricSnapshot>,
) -> String {
    if !account.enabled {
        return "Paused".to_string();
    }
    let Some(snap) = snapshot else {
        return "Pending sync".to_string();
    };
    if snap.error.is_some() {
        return "Sync error".to_string();
    }
    match snap.metric_mode {
        MetricMode::Balance => {
            if let Some(rem) = snap.remaining_balance_usd {
                format!("${rem:.2} left")
            } else if let Some(label) = &snap.primary_label {
                label.clone()
            } else {
                "—".to_string()
            }
        }
        MetricMode::Spend => match (snap.current_spend_usd, snap.limit_usd) {
            (Some(spend), Some(limit)) => format!("${spend:.2} / ${limit:.0}"),
            (Some(spend), None) => format!("${spend:.2} MTD"),
            _ => snap
                .primary_label
                .clone()
                .unwrap_or_else(|| "—".to_string()),
        },
    }
}

fn format_last_updated(last_poll_at: Option<DateTime<Utc>>, is_polling: bool) -> String {
    if is_polling {
        return "Syncing accounts...".to_string();
    }
    let Some(ts) = last_poll_at else {
        return "Last updated: Not synced yet".to_string();
    };
    let secs = (Utc::now() - ts).num_seconds().max(0);
    if secs < 45 {
        "Last updated: Just now".to_string()
    } else if secs < 3600 {
        format!("Last updated: {}m ago", secs / 60)
    } else if secs < 86400 {
        format!("Last updated: {}h ago", secs / 3600)
    } else {
        format!("Last updated: {}", ts.format("%b %d %H:%M UTC"))
    }
}

pub fn build_tray_menu(app: &AppHandle, state: &DashboardState) -> tauri::Result<Menu<Wry>> {
    let menu = Menu::new(app)?;

    let header_text = format!("Metered — {}", state.overall_status.tray_label());
    let header_item = MenuItem::with_id(app, "header_status", header_text, false, None::<&str>)?;
    menu.append(&header_item)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;

    if state.accounts.is_empty() {
        let connect_item = MenuItem::with_id(
            app,
            MENU_CONNECT_ACCOUNT,
            "Connect an account...",
            true,
            None::<&str>,
        )?;
        menu.append(&connect_item)?;
    } else {
        for account in &state.accounts {
            let snap = state.metrics.get(&account.id);
            let status = if !account.enabled {
                HealthStatus::Unknown
            } else {
                snap.map(|m| m.status).unwrap_or(HealthStatus::Unknown)
            };
            let metric_text = format_account_metric(account, snap);
            let label = format!(
                "{} {} [{}] — {}",
                status_glyph(status),
                account.name,
                account.provider.short_tag(),
                metric_text
            );
            let item_id = format!("{MENU_ACCOUNT_PREFIX}{}", account.id);
            let item = MenuItem::with_id(app, item_id, label, true, None::<&str>)?;
            menu.append(&item)?;
        }
    }

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let updated_label = format_last_updated(state.last_poll_at, state.is_polling);
    let updated_item = MenuItem::with_id(app, "last_updated", updated_label, false, None::<&str>)?;
    menu.append(&updated_item)?;

    let refresh_label = if state.is_polling {
        "Refreshing..."
    } else {
        "Refresh Now"
    };
    let refresh_item = MenuItem::with_id(
        app,
        MENU_REFRESH_NOW,
        refresh_label,
        !state.is_polling,
        None::<&str>,
    )?;
    menu.append(&refresh_item)?;

    let settings_item = MenuItem::with_id(
        app,
        MENU_OPEN_SETTINGS,
        "Open Settings...",
        true,
        None::<&str>,
    )?;
    menu.append(&settings_item)?;

    menu.append(&PredefinedMenuItem::separator(app)?)?;

    let quit_item = MenuItem::with_id(app, MENU_QUIT, "Quit Metered", true, None::<&str>)?;
    menu.append(&quit_item)?;

    Ok(menu)
}

pub fn sync_tray(app: &AppHandle, state: &DashboardState) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };

    let icon = render_tray_icon(state.overall_status);
    let _ = tray.set_icon(Some(icon));
    let _ = tray.set_tooltip(Some(format!(
        "Metered — {} ({} accounts)",
        state.overall_status.tray_label(),
        state.accounts.len()
    )));

    if let Ok(menu) = build_tray_menu(app, state) {
        let _ = tray.set_menu(Some(menu));
    }
}

pub fn open_main_window(app: &AppHandle, tab: &str, account_id: Option<String>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    let _ = app.emit(
        NAVIGATE_EVENT,
        NavigatePayload {
            tab: tab.to_string(),
            account_id,
        },
    );
}
