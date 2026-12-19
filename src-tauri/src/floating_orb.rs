use crate::lifecycle::{clamp_to_nearest_monitor, load_orb_position};
use crate::AppState;
use std::sync::{Mutex, OnceLock};
use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};
use veloce_core::{FloatingOrbConfig, FloatingOrbStyle};

pub const FLOATING_ORB_LABEL: &str = "floating-orb";

static LAST_ORB_STYLE: OnceLock<Mutex<Option<FloatingOrbStyle>>> = OnceLock::new();

fn last_orb_style() -> &'static Mutex<Option<FloatingOrbStyle>> {
    LAST_ORB_STYLE.get_or_init(|| Mutex::new(None))
}

fn set_last_orb_style(style: Option<FloatingOrbStyle>) {
    if let Ok(mut guard) = last_orb_style().lock() {
        *guard = style;
    }
}

fn get_last_orb_style() -> Option<FloatingOrbStyle> {
    last_orb_style().lock().ok().and_then(|g| *g)
}

fn effective_style(style: FloatingOrbStyle) -> FloatingOrbStyle {
    match style {
        FloatingOrbStyle::Circle => FloatingOrbStyle::Circle,
        // Taskbar embed mode is temporarily disabled ("敬请期待"); fall back to Bar.
        FloatingOrbStyle::Bar | FloatingOrbStyle::Taskbar => FloatingOrbStyle::Bar,
    }
}

pub fn orb_logical_size(cfg: &FloatingOrbConfig) -> (f64, f64) {
    match effective_style(cfg.style) {
        // 24px transparent shadow margin on each side so drop shadows fade naturally without clipping
        FloatingOrbStyle::Circle => (118.0, 118.0),
        FloatingOrbStyle::Bar | FloatingOrbStyle::Taskbar => (204.0, 82.0),
    }
}

fn apply_saved_orb_position(app: &AppHandle, win: &tauri::WebviewWindow, cfg: &FloatingOrbConfig) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let Some((saved_x, saved_y)) = load_orb_position(&state.engine.paths().data_dir) else {
        return;
    };
    let scale = win.scale_factor().unwrap_or(1.0);
    let (lw, lh) = orb_logical_size(cfg);
    let pw = (lw * scale).round() as i32;
    let ph = (lh * scale).round() as i32;
    let (cx, cy) = clamp_to_nearest_monitor(saved_x, saved_y, pw, ph);
    let _ = win.set_position(PhysicalPosition::new(cx, cy));
}

pub fn toggle_floating_orb(app: &AppHandle, show: bool) -> Result<(), String> {
    if !show {
        if let Some(win) = app.get_webview_window(FLOATING_ORB_LABEL) {
            let _ = win.destroy();
        }
        set_last_orb_style(None);
        return Ok(());
    }

    let cfg = app
        .try_state::<AppState>()
        .map(|s| s.engine.preferences().floating_orb)
        .unwrap_or_default();
    let style = effective_style(cfg.style);
    let (w, h) = orb_logical_size(&cfg);

    if let Some(win) = app.get_webview_window(FLOATING_ORB_LABEL) {
        let _ = win.set_size(LogicalSize::new(w, h));
        let _ = win.set_always_on_top(cfg.always_on_top);
        if get_last_orb_style() != Some(style) {
            apply_saved_orb_position(app, &win, &cfg);
        }
        let _ = win.show();
        set_last_orb_style(Some(style));
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(
        app,
        FLOATING_ORB_LABEL,
        WebviewUrl::App("index.html#floating-orb".into()),
    )
    .data_directory(app.state::<crate::lifecycle::WebviewProfile>().0.clone())
    .title("Veloce 悬浮球")
    .decorations(false)
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .always_on_top(cfg.always_on_top)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .inner_size(w, h)
    .build()
    .map_err(|e| format!("创建悬浮进度球失败: {e}"))?;

    apply_saved_orb_position(app, &win, &cfg);
    set_last_orb_style(Some(style));

    Ok(())
}

pub fn show_floating_orb_context_menu(app: &AppHandle) -> Result<(), String> {
    crate::context_menu::show_context_menu(app, "orb")
}

pub fn sync_floating_orb(
    app: &AppHandle,
    enabled: bool,
    cfg: &FloatingOrbConfig,
    has_active: bool,
) {
    let should_show = enabled && (!cfg.auto_hide_when_idle || has_active);
    let _ = toggle_floating_orb(app, should_show);
    if should_show {
        if let Some(win) = app.get_webview_window(FLOATING_ORB_LABEL) {
            let (w, h) = orb_logical_size(cfg);
            let _ = win.set_size(LogicalSize::new(w, h));
            let _ = win.set_always_on_top(cfg.always_on_top);
        }
    }
}

pub fn is_floating_orb_visible(app: &AppHandle) -> bool {
    app.get_webview_window(FLOATING_ORB_LABEL).is_some()
}
