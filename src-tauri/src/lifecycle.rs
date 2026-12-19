use std::sync::atomic::{AtomicBool, Ordering};
use tauri::Manager;
use tracing::{info, warn};
use veloce_core::CloseBehavior;

pub struct AppLifecycleState {
    exiting: AtomicBool,
}

impl Default for AppLifecycleState {
    fn default() -> Self {
        Self::new()
    }
}

impl AppLifecycleState {
    pub fn new() -> Self {
        Self {
            exiting: AtomicBool::new(false),
        }
    }

    pub fn is_exiting(&self) -> bool {
        self.exiting.load(Ordering::SeqCst)
    }

    pub fn set_exiting(&self, exiting: bool) {
        self.exiting.store(exiting, Ordering::SeqCst);
    }
}

/// Show the existing main window, or dynamically recreate it if it was destroyed
/// while running in Lightweight Mode.
pub fn show_or_recreate_main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }

    let Some(win_cfg) = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .cloned()
        .or_else(|| app.config().app.windows.first().cloned())
    else {
        warn!("No main window config found when recreating WebView");
        return Ok(());
    };

    info!("Recreating main WebView window from Lightweight Mode");
    let win = tauri::WebviewWindowBuilder::from_config(app, &win_cfg)?.build()?;
    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}

/// Handle close request according to user's `close_behavior` and `lightweight_mode` preferences.
pub fn handle_close_requested(
    window: &tauri::Window,
    api: &tauri::CloseRequestApi,
    close_behavior: CloseBehavior,
    lightweight_mode: bool,
) {
    if window.label() != "main" {
        return;
    }
    let app = window.app_handle();
    if let Some(lifecycle) = app.try_state::<AppLifecycleState>() {
        if lifecycle.is_exiting() {
            return;
        }
        match close_behavior {
            CloseBehavior::MinimizeToTray => {
                api.prevent_close();
                if lightweight_mode {
                    info!("Entering Lightweight Mode: destroying main WebView to free memory");
                    let _ = window.destroy();
                } else {
                    let _ = window.hide();
                }
            }
            CloseBehavior::Exit => {
                lifecycle.set_exiting(true);
            }
        }
    }
}
