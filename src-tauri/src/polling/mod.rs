pub mod engine;
pub mod thresholds;

pub use engine::{
    emit_and_sync_tray, poll_all_accounts, poll_single_account, start_background_poller, AppState,
};
pub use thresholds::{compute_overall_health, evaluate_metric, should_notify};
