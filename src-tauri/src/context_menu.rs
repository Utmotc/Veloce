use crate::floating_orb::{is_floating_orb_visible, sync_floating_orb, toggle_floating_orb};
use crate::lifecycle::{request_app_exit, show_or_recreate_main_window};
use crate::AppState;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindowBuilder};
use tracing::{error, warn};
use veloce_core::{FloatingOrbStyle, TaskStatus};

pub const CONTEXT_MENU_LABEL: &str = "context-menu";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextMenuItem {
    pub id: String,
    pub label: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub checked: bool,
    #[serde(default)]
    pub danger: bool,
    #[serde(default)]
    pub separator: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextMenuPayload {
    pub kind: String,
    pub items: Vec<ContextMenuItem>,
}

pub struct ContextMenuState {
    payload: Mutex<Option<ContextMenuPayload>>,
    last_shown_ms: AtomicI64,
}

impl Default for ContextMenuState {
    fn default() -> Self {
        Self {
            payload: Mutex::new(None),
            last_shown_ms: AtomicI64::new(0),
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl ContextMenuState {
    pub fn set_payload(&self, payload: ContextMenuPayload) {
        if let Ok(mut g) = self.payload.lock() {
            *g = Some(payload);
        }
    }

    pub fn get_payload(&self) -> Option<ContextMenuPayload> {
        self.payload.lock().ok().and_then(|g| g.clone())
    }

    pub fn mark_shown(&self) {
        self.last_shown_ms.store(now_ms(), Ordering::SeqCst);
    }

    pub fn can_auto_hide(&self) -> bool {
        now_ms().saturating_sub(self.last_shown_ms.load(Ordering::SeqCst)) > 160
    }
}

fn sep() -> ContextMenuItem {
    ContextMenuItem {
        id: String::new(),
        label: String::new(),
        icon: String::new(),
        enabled: false,
        checked: false,
        danger: false,
        separator: true,
    }
}

fn item(
    id: &str,
    label: &str,
    icon: &str,
    enabled: bool,
    checked: bool,
    danger: bool,
) -> ContextMenuItem {
    ContextMenuItem {
        id: id.to_string(),
        label: label.to_string(),
        icon: icon.to_string(),
        enabled,
        checked,
        danger,
        separator: false,
    }
}

fn build_payload(app: &AppHandle, kind: &str) -> ContextMenuPayload {
    let (has_active, has_paused, has_any, current_style) = app
        .try_state::<AppState>()
        .map(|s| {
            let snap = s.engine.get_snapshot().ok();
            let active = snap.as_ref().is_some_and(|x| x.active_count + x.queued_count > 0);
            let paused = snap.as_ref().is_some_and(|x| x.paused_count > 0);
            let any = snap.as_ref().is_some_and(|x| !x.tasks.is_empty());
            let style = s.engine.preferences().floating_orb.style;
            (active, paused, any, style)
        })
        .unwrap_or((false, false, false, FloatingOrbStyle::Bar));

    let items = if kind == "tray" {
        let orb_visible = is_floating_orb_visible(app);
        vec![
            item("tray_show", "显示 Veloce", "external", true, false, false),
            item("tray_toggle_orb", "悬浮进度球", "orb", true, orb_visible, false),
            sep(),
            item("tray_pause_all", "全部暂停", "pause", has_active, false, false),
            item("tray_resume_all", "全部继续", "play", has_paused, false, false),
            sep(),
            item("tray_quit", "退出 Veloce", "power", true, false, true),
        ]
    } else {
        vec![
            item("orb_show_main", "打开 Veloce 主窗口", "external", true, false, false),
            sep(),
            item("orb_pause_all", "暂停全部任务", "pause", has_active, false, false),
            item("orb_resume_all", "继续全部任务", "play", has_paused, false, false),
            item("orb_del_record", "删除当前任务（仅记录）", "trash", has_any, false, false),
            item("orb_del_trash", "删除当前任务（移入回收站）", "trash", has_any, false, true),
            sep(),
            item(
                "orb_style_bar",
                "横条样式",
                "bar",
                true,
                current_style != FloatingOrbStyle::Circle,
                false,
            ),
            item(
                "orb_style_circle",
                "圆形鱼缸",
                "circle",
                true,
                current_style == FloatingOrbStyle::Circle,
                false,
            ),
            sep(),
            item("orb_hide", "隐藏悬浮窗", "eyeoff", true, false, false),
        ]
    };

    ContextMenuPayload {
        kind: kind.to_string(),
        items,
    }
}

fn measure_logical_size(payload: &ContextMenuPayload) -> (f64, f64) {
    // 10px transparent outer shadow padding on each side (+20px total w/h)
    let outer_pad = 20.0_f64;
    let width = if payload.kind == "orb" { 252.0_f64 } else { 208.0_f64 };
    let mut inner_h = 16.0_f64;
    for entry in &payload.items {
        if entry.separator {
            inner_h += 11.0;
        } else {
            inner_h += 36.0;
        }
    }
    let height: f64 = inner_h + outer_pad;
    let min_h: f64 = if payload.kind == "orb" { 360.0 } else { 236.0 };
    (width, height.max(min_h))
}

#[cfg(target_os = "windows")]
fn cursor_popup_position(pw: i32, ph: i32) -> (i32, i32) {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: writable POINT pointer.
    if unsafe { GetCursorPos(&mut pt) } == 0 {
        return (100, 100);
    }

    let mut work = RECT {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    // SAFETY: valid POINT and monitor handle query.
    let hmon = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
    if !hmon.is_null() {
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            rcMonitor: work,
            rcWork: work,
            dwFlags: 0,
        };
        // SAFETY: cbSize initialized properly, writable pointer.
        if unsafe { GetMonitorInfoW(hmon, &mut mi) } != 0 {
            work = mi.rcWork;
        }
    }

    let mut x = pt.x + 2;
    let mut y = pt.y + 2;
    if x + pw > work.right - 6 {
        x = pt.x - pw - 2;
    }
    // When clicking tray icon inside the bottom taskbar, always place the full menu cleanly above work.bottom
    if pt.y >= work.bottom - 4 || y + ph > work.bottom - 6 {
        y = (pt.y.min(work.bottom) - ph - 6).max(work.top + 6);
    }
    let max_x = (work.right - pw - 4).max(work.left + 4);
    let max_y = (work.bottom - ph - 4).max(work.top + 4);
    (x.clamp(work.left + 4, max_x), y.clamp(work.top + 4, max_y))
}

#[cfg(not(target_os = "windows"))]
fn cursor_popup_position(_pw: i32, _ph: i32) -> (i32, i32) {
    (200, 200)
}

pub fn show_context_menu(app: &AppHandle, kind: &str) -> Result<(), String> {
    let payload = build_payload(app, kind);
    let (lw, lh) = measure_logical_size(&payload);

    if let Some(cm_state) = app.try_state::<ContextMenuState>() {
        cm_state.set_payload(payload.clone());
    }

    let win = if let Some(existing) = app.get_webview_window(CONTEXT_MENU_LABEL) {
        existing
    } else {
        WebviewWindowBuilder::new(
            app,
            CONTEXT_MENU_LABEL,
            WebviewUrl::App("index.html#context-menu".into()),
        )
        .data_directory(app.state::<crate::lifecycle::WebviewProfile>().0.clone())
        .title("Veloce 菜单")
        .decorations(false)
        .transparent(true)
        .background_color(tauri::window::Color(0, 0, 0, 0))
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .visible(false)
        .min_inner_size(120.0, 80.0)
        .inner_size(lw, lh)
        .build()
        .map_err(|e| format!("创建右键菜单窗口失败: {e}"))?
    };

    let scale = win.scale_factor().unwrap_or(1.0);
    let pw = (lw * scale).round() as u32;
    let ph = (lh * scale).round() as u32;
    let (x, y) = cursor_popup_position(pw as i32, ph as i32);

    let _ = win.set_size(PhysicalSize::new(pw, ph));
    let _ = win.set_position(PhysicalPosition::new(x, y));
    let _ = win.emit("veloce://context-menu-open", &payload);

    if let Some(cm_state) = app.try_state::<ContextMenuState>() {
        cm_state.mark_shown();
    }
    let _ = win.show();
    let _ = win.set_focus();
    Ok(())
}

pub fn hide_context_menu(app: &AppHandle) {
    if let Some(win) = app.get_webview_window(CONTEXT_MENU_LABEL) {
        let _ = win.hide();
    }
}

pub fn on_context_menu_focus_lost(app: &AppHandle) {
    let should_hide = app
        .try_state::<ContextMenuState>()
        .map(|s| s.can_auto_hide())
        .unwrap_or(true);
    if should_hide {
        hide_context_menu(app);
    }
}

pub fn get_context_menu_payload(app: &AppHandle) -> Option<ContextMenuPayload> {
    app.try_state::<ContextMenuState>().and_then(|s| s.get_payload())
}

pub fn execute_context_menu_action(app: &AppHandle, action: &str) -> Result<(), String> {
    hide_context_menu(app);
    let app_c = app.clone();
    match action {
        "orb_show_main" | "tray_show" => {
            tauri::async_runtime::spawn(async move {
                if let Err(err) = show_or_recreate_main_window(&app_c) {
                    error!(error = %err, "Failed to restore main window from context menu");
                }
            });
        }
        "tray_toggle_orb" => {
            tauri::async_runtime::spawn(async move {
                let next = !is_floating_orb_visible(&app_c);
                if let Err(err) = toggle_floating_orb(&app_c, next) {
                    warn!(error = %err, "Failed to toggle floating orb from context menu");
                    return;
                }
                if let Some(state) = app_c.try_state::<AppState>() {
                    let mut prefs = state.engine.preferences();
                    if prefs.floating_orb_enabled != next {
                        prefs.floating_orb_enabled = next;
                        if let Ok(updated) = state.engine.update_preferences(prefs) {
                            let _ = app_c.emit("veloce://preferences-updated", &updated);
                        }
                    }
                }
            });
        }
        "orb_pause_all" | "tray_pause_all" => {
            if let Some(state) = app_c.try_state::<AppState>() {
                if let Err(err) = state.engine.pause_all() {
                    warn!(error = %err, "Context menu pause_all failed");
                }
            }
        }
        "orb_resume_all" | "tray_resume_all" => {
            if let Some(state) = app_c.try_state::<AppState>() {
                if let Err(err) = state.engine.resume_all() {
                    warn!(error = %err, "Context menu resume_all failed");
                }
            }
        }
        "orb_del_record" | "orb_del_trash" => {
            let delete_files = action == "orb_del_trash";
            if let Some(state) = app_c.try_state::<AppState>() {
                if let Ok(snap) = state.engine.get_snapshot() {
                    if let Some(target) = snap
                        .tasks
                        .iter()
                        .find(|t| t.record.status.is_active())
                        .or_else(|| snap.tasks.iter().find(|t| t.record.status == TaskStatus::Paused))
                        .or_else(|| snap.tasks.first())
                    {
                        let _ = state.engine.delete_task(&target.record.id, delete_files);
                    }
                }
            }
        }
        "orb_style_bar" | "orb_style_circle" => {
            let action_owned = action.to_string();
            tauri::async_runtime::spawn(async move {
                let next_style = if action_owned == "orb_style_circle" {
                    FloatingOrbStyle::Circle
                } else {
                    FloatingOrbStyle::Bar
                };
                if let Some(state) = app_c.try_state::<AppState>() {
                    let mut prefs = state.engine.preferences();
                    prefs.floating_orb.style = next_style;
                    if let Ok(updated) = state.engine.update_preferences(prefs) {
                        sync_floating_orb(&app_c, updated.floating_orb_enabled, &updated.floating_orb, true);
                        let _ = app_c.emit("veloce://preferences-updated", &updated);
                    }
                }
            });
        }
        "orb_hide" => {
            tauri::async_runtime::spawn(async move {
                if let Err(err) = toggle_floating_orb(&app_c, false) {
                    warn!(error = %err, "Failed to hide floating orb from context menu");
                }
                if let Some(state) = app_c.try_state::<AppState>() {
                    let mut prefs = state.engine.preferences();
                    prefs.floating_orb_enabled = false;
                    if let Ok(updated) = state.engine.update_preferences(prefs) {
                        let _ = app_c.emit("veloce://preferences-updated", &updated);
                    }
                }
            });
        }
        "tray_quit" => {
            tauri::async_runtime::spawn(async move {
                request_app_exit(&app_c);
            });
        }
        _ => {}
    }
    Ok(())
}
