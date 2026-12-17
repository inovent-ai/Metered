pub mod commands;
pub mod models;
pub mod polling;
pub mod providers;
pub mod storage;
pub mod tray;

use polling::{start_background_poller, AppState};
use std::sync::Arc;
use storage::{CacheStore, KeyringStore};
use tauri::tray::TrayIconBuilder;
use tauri::{Manager, WindowEvent};
use tray::menu::{
    open_main_window, sync_tray, MENU_ACCOUNT_PREFIX, MENU_CONNECT_ACCOUNT, MENU_OPEN_SETTINGS,
    MENU_QUIT, MENU_REFRESH_NOW, TRAY_ID,
};
use tray::{build_tray_menu, render_tray_icon};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let data_dir = app
                .path()
                .app_data_dir()
                .map_err(|e| format!("Failed to resolve app data dir: {e}"))?;
            let cache_store = CacheStore::new(data_dir).map_err(|e| e.to_string())?;
            let secret_store = Arc::new(KeyringStore::new());
            let app_state = AppState::initialize(secret_store, cache_store)?;

            let initial_dashboard =
                tauri::async_runtime::block_on(app_state.dashboard_snapshot());

            app.manage(app_state);

            let initial_menu = build_tray_menu(app.handle(), &initial_dashboard)?;
            let initial_icon = render_tray_icon(initial_dashboard.overall_status);

            TrayIconBuilder::with_id(TRAY_ID)
                .icon(initial_icon)
                .menu(&initial_menu)
                .show_menu_on_left_click(true)
                .tooltip(format!(
                    "Metered — {} ({} accounts)",
                    initial_dashboard.overall_status.tray_label(),
                    initial_dashboard.accounts.len()
                ))
                .on_menu_event(|app, event| {
                    let id = event.id().as_ref();
                    if id == MENU_QUIT {
                        app.exit(0);
                    } else if id == MENU_OPEN_SETTINGS {
                        open_main_window(app, "overview", None);
                    } else if id == MENU_CONNECT_ACCOUNT {
                        open_main_window(app, "accounts", None);
                    } else if id == MENU_REFRESH_NOW {
                        let state = app.state::<AppState>();
                        state.refresh_signal.notify_one();
                    } else if let Some(account_id) = id.strip_prefix(MENU_ACCOUNT_PREFIX) {
                        open_main_window(app, "overview", Some(account_id.to_string()));
                    }
                })
                .build(app)?;

            sync_tray(app.handle(), &initial_dashboard);

            if initial_dashboard.accounts.is_empty() {
                open_main_window(app.handle(), "accounts", None);
            }

            start_background_poller(app.handle().clone());

            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_dashboard_state,
            commands::add_account,
            commands::update_account,
            commands::rename_account,
            commands::delete_account,
            commands::test_account_connection,
            commands::refresh_now,
            commands::update_settings,
            commands::send_test_notification,
            commands::clear_metrics_cache,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Metered");
}
