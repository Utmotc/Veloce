use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, LogicalSize, Manager};
use tracing::{info, warn};
use veloce_core::CloseBehavior;

pub const DEFAULT_MAIN_WIDTH: f64 = 896.0;
pub const DEFAULT_MAIN_HEIGHT: f64 = 676.0;
pub const MIN_MAIN_WIDTH: f64 = 820.0;
pub const MIN_MAIN_HEIGHT: f64 = 560.0;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedWindowState {
    #[serde(default = "default_main_width")]
    width: f64,
    #[serde(default = "default_main_height")]
    height: f64,
    #[serde(default)]
    orb_x: Option<i32>,
    #[serde(default)]
    orb_y: Option<i32>,
}

fn default_main_width() -> f64 {
    DEFAULT_MAIN_WIDTH
}

fn default_main_height() -> f64 {
    DEFAULT_MAIN_HEIGHT
}

fn window_state_path(data_dir: &Path) -> PathBuf {
    data_dir.join("window_state.json")
}

fn read_window_state(data_dir: &Path) -> SavedWindowState {
    let path = window_state_path(data_dir);
    if let Ok(raw) = std::fs::read_to_string(&path) {
        if let Ok(st) = serde_json::from_str::<SavedWindowState>(&raw) {
            return st;
        }
    }
    SavedWindowState {
        width: DEFAULT_MAIN_WIDTH,
        height: DEFAULT_MAIN_HEIGHT,
        orb_x: None,
        orb_y: None,
    }
}

fn write_window_state(data_dir: &Path, state: &SavedWindowState) {
    let path = window_state_path(data_dir);
    if let Ok(json) = serde_json::to_string(state) {
        let _ = std::fs::write(path, json);
    }
}

fn load_window_size(data_dir: &Path) -> (f64, f64) {
    let st = read_window_state(data_dir);
    if st.width.is_finite() && st.height.is_finite() {
        return (st.width.max(MIN_MAIN_WIDTH), st.height.max(MIN_MAIN_HEIGHT));
    }
    (DEFAULT_MAIN_WIDTH, DEFAULT_MAIN_HEIGHT)
}

pub fn load_orb_position(data_dir: &Path) -> Option<(i32, i32)> {
    let st = read_window_state(data_dir);
    match (st.orb_x, st.orb_y) {
        (Some(x), Some(y)) => Some((x, y)),
        _ => None,
    }
}

pub fn save_orb_position(data_dir: &Path, x: i32, y: i32) {
    let mut st = read_window_state(data_dir);
    if st.orb_x == Some(x) && st.orb_y == Some(y) {
        return;
    }
    st.orb_x = Some(x);
    st.orb_y = Some(y);
    write_window_state(data_dir, &st);
}

#[cfg(target_os = "windows")]
pub fn clamp_to_nearest_monitor(x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };

    let pt = POINT {
        x: x + w / 2,
        y: y + h / 2,
    };
    // SAFETY: valid POINT and MONITOR_DEFAULTTONEAREST returns a monitor handle or null.
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    if hmon.is_null() {
        return (x, y);
    }
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        rcMonitor: windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        rcWork: windows_sys::Win32::Foundation::RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        dwFlags: 0,
    };
    // SAFETY: cbSize initialized properly, writable pointer.
    let ok = unsafe { GetMonitorInfoW(hmon, &mut mi) };
    if ok == 0 {
        return (x, y);
    }
    let work = mi.rcWork;
    let max_x = (work.right - w).max(work.left);
    let max_y = (work.bottom - h).max(work.top);
    (x.clamp(work.left, max_x), y.clamp(work.top, max_y))
}

#[cfg(not(target_os = "windows"))]
pub fn clamp_to_nearest_monitor(x: i32, y: i32, _w: i32, _h: i32) -> (i32, i32) {
    (x, y)
}

pub fn save_main_window_size(app: &tauri::AppHandle, width_px: u32, height_px: u32) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    if win.is_minimized().unwrap_or(false) || win.is_maximized().unwrap_or(false) {
        return;
    }
    let scale = win.scale_factor().unwrap_or(1.0);
    if !scale.is_finite() || scale <= 0.0 {
        return;
    }
    let logical_w = (width_px as f64 / scale).round();
    let logical_h = (height_px as f64 / scale).round();
    if logical_w < MIN_MAIN_WIDTH || logical_h < MIN_MAIN_HEIGHT {
        return;
    }
    let Some(state) = app.try_state::<crate::AppState>() else {
        return;
    };
    let data_dir = &state.engine.paths().data_dir;
    let mut payload = read_window_state(data_dir);
    payload.width = logical_w;
    payload.height = logical_h;
    write_window_state(data_dir, &payload);
}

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

// The app and floating orb share a profile. Login windows keep their own isolated profiles.
pub struct WebviewProfile(pub PathBuf);

/// Register the shared WebView2 profile without instantiating the main window (for silent tray boot).
pub fn init_webview_profile_only(app: &tauri::AppHandle) {
    let data = app.state::<crate::AppState>().engine.paths().data_dir.clone();
    if app.try_state::<WebviewProfile>().is_none() {
        app.manage(WebviewProfile(data.join("webview2")));
    }
    if let Some(state) = app.try_state::<crate::AppState>() {
        crate::tray::sync_theme_icons_for_pref(app, &state.engine.preferences().theme);
    }
}

pub fn create_main_window(app: &tauri::AppHandle) -> tauri::Result<()> {
    let data = app.state::<crate::AppState>().engine.paths().data_dir.clone();
    let (init_w, init_h) = load_window_size(&data);
    let mut profile = data.join("webview2");
    let build = |path: &PathBuf| {
        let cfg = app
            .config()
            .app
            .windows
            .iter()
            .find(|w| w.label == "main")
            .ok_or_else(|| std::io::Error::other("找不到主窗口配置"))?;
        let win = tauri::WebviewWindowBuilder::from_config(app, cfg)?
            .data_directory(path.clone())
            .build()?;
        let _ = win.set_size(LogicalSize::new(init_w, init_h));
        let _ = win.center();
        tauri::Result::Ok(win)
    };
    if let Err(first) = build(&profile) {
        // A previous WebView2 process may still have the profile open during a quick restart.
        warn!(error = %first, "Could not open main WebView profile, trying recovery profile");
        profile = data.join("webview2-recovery");
        build(&profile)?;
    }
    app.manage(WebviewProfile(profile));
    if let Some(state) = app.try_state::<crate::AppState>() {
        crate::tray::sync_theme_icons_for_pref(app, &state.engine.preferences().theme);
    }
    Ok(())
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
    let Some(profile) = app.try_state::<WebviewProfile>() else {
        // Startup is still creating the main window.
        return Ok(());
    };
    let data = app.state::<crate::AppState>().engine.paths().data_dir.clone();
    let (init_w, init_h) = load_window_size(&data);
    let build = |path: &PathBuf| {
        let win = tauri::WebviewWindowBuilder::from_config(app, &win_cfg)?
            .data_directory(path.clone())
            .build()?;
        let _ = win.set_size(LogicalSize::new(init_w, init_h));
        tauri::Result::Ok(win)
    };
    let win = match build(&profile.0) {
        Ok(w) => w,
        Err(first) => {
            // A previous WebView2 process may still have the profile open during a quick recreate.
            warn!(error = %first, "Could not reopen main WebView profile, trying recovery profile");
            let recovery = data.join("webview2-recovery");
            build(&recovery)?
        }
    };
    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
    if let Some(state) = app.try_state::<crate::AppState>() {
        crate::tray::sync_theme_icons_for_pref(app, &state.engine.preferences().theme);
    }
    Ok(())
}

/// Gracefully shut down background services, release the single-instance marker, and exit.
pub fn request_app_exit(app: &tauri::AppHandle) {
    if let Some(lifecycle) = app.try_state::<AppLifecycleState>() {
        lifecycle.set_exiting(true);
    }
    if let Some(state) = app.try_state::<crate::AppState>() {
        state.bg_cancel.cancel();
        if let Ok(mut srv) = state.api_server.lock() {
            if let Some(s) = srv.take() {
                s.shutdown();
            }
        }
        if let Ok(mut guard) = state.instance_guard.lock() {
            if let Some(g) = guard.take() {
                g.cleanup();
            }
        }
        state.engine.shutdown();
    }
    crate::power::set_keep_awake(false);
    app.exit(0);
}

pub fn minimize_main_to_tray_or_exit(app: &tauri::AppHandle, lightweight_mode: bool) {
    if !crate::tray::is_tray_icon_registered(app) {
        warn!("Tray icon is not registered; exiting instead of hiding to unreachable background process");
        request_app_exit(app);
        return;
    }
    if let Some(win) = app.get_webview_window("main") {
        if lightweight_mode {
            info!("Entering Lightweight Mode: destroying main WebView to free memory");
            let _ = win.destroy();
        } else {
            let _ = win.hide();
        }
    }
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
            CloseBehavior::Ask => {
                api.prevent_close();
                let _ = app.emit("veloce://close-confirm-requested", ());
            }
            CloseBehavior::MinimizeToTray => {
                if !crate::tray::is_tray_icon_registered(app) {
                    warn!("Tray icon is not registered; exiting instead of hiding to unreachable background process");
                    lifecycle.set_exiting(true);
                    return;
                }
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
