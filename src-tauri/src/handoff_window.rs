use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const HANDOFF_WINDOW_LABEL: &str = "handoff-dialog";
const HANDOFF_LOGICAL_W: f64 = 536.0;
const HANDOFF_LOGICAL_H: f64 = 492.0;

/// Show the standalone draggable download/handoff panel without raising the main window.
pub fn show_handoff_window(app: &AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(HANDOFF_WINDOW_LABEL) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        return Ok(());
    }

    let win = WebviewWindowBuilder::new(
        app,
        HANDOFF_WINDOW_LABEL,
        WebviewUrl::App("index.html#handoff".into()),
    )
    .data_directory(app.state::<crate::lifecycle::WebviewProfile>().0.clone())
    .title("Veloce 下载面板")
    .decorations(false)
    .transparent(true)
    .background_color(tauri::window::Color(0, 0, 0, 0))
    .always_on_top(true)
    .skip_taskbar(false)
    .resizable(false)
    .shadow(false)
    .inner_size(HANDOFF_LOGICAL_W, HANDOFF_LOGICAL_H)
    .center()
    .build()
    .map_err(|e| format!("创建独立下载面板失败: {e}"))?;

    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}

pub fn hide_handoff_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(HANDOFF_WINDOW_LABEL) {
        let _ = win.hide();
    }
}
