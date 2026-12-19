use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

pub const FLOATING_ORB_LABEL: &str = "floating-orb";

pub fn toggle_floating_orb(app: &AppHandle, show: bool) -> Result<(), String> {
    if !show {
        if let Some(win) = app.get_webview_window(FLOATING_ORB_LABEL) {
            let _ = win.destroy();
        }
        return Ok(());
    }

    if let Some(win) = app.get_webview_window(FLOATING_ORB_LABEL) {
        let _ = win.show();
        return Ok(());
    }

    WebviewWindowBuilder::new(
        app,
        FLOATING_ORB_LABEL,
        WebviewUrl::App("index.html#floating-orb".into()),
    )
    .title("Veloce 悬浮球")
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .shadow(false)
    .inner_size(164.0, 48.0)
    .build()
    .map_err(|e| format!("创建悬浮进度球失败: {e}"))?;

    Ok(())
}

pub fn is_floating_orb_visible(app: &AppHandle) -> bool {
    app.get_webview_window(FLOATING_ORB_LABEL).is_some()
}
