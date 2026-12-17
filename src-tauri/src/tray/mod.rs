pub mod icon;
pub mod menu;

pub use icon::render_tray_icon;
pub use menu::{build_tray_menu, open_main_window, sync_tray, TRAY_ID};
