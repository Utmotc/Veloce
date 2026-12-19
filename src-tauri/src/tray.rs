use crate::lifecycle::{show_or_recreate_main_window, AppLifecycleState};
use crate::power;
use crate::AppState;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;
use tracing::{error, warn};
use veloce_core::GlobalSnapshot;

pub const TRAY_ID: &str = "veloce-main-tray";

pub fn setup_tray(app: &tauri::AppHandle) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "显示 Veloce", true, None::<&str>)?;
    let orb_item = MenuItem::with_id(app, "toggle_orb", "切换悬浮进度球", true, None::<&str>)?;
    let pause_all_item = MenuItem::with_id(app, "pause_all", "全部暂停", true, None::<&str>)?;
    let resume_all_item = MenuItem::with_id(app, "resume_all", "全部继续", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 Veloce", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &orb_item,
            &pause_all_item,
            &resume_all_item,
            &sep,
            &quit_item,
        ],
    )?;

    let icon = Image::from_bytes(include_bytes!("../icons/32x32.png"))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Veloce · 后台就绪")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => {
                if let Err(err) = show_or_recreate_main_window(app) {
                    error!(error = %err, "Failed to restore main window from tray");
                }
            }
            "toggle_orb" => {
                let next = !crate::floating_orb::is_floating_orb_visible(app);
                if let Err(err) = crate::floating_orb::toggle_floating_orb(app, next) {
                    warn!(error = %err, "Failed to toggle floating orb from tray");
                }
            }
            "pause_all" => {
                if let Some(state) = app.try_state::<AppState>() {
                    if let Err(err) = state.engine.pause_all() {
                        warn!(error = %err, "Tray pause_all failed");
                    }
                }
            }
            "resume_all" => {
                if let Some(state) = app.try_state::<AppState>() {
                    if let Err(err) = state.engine.resume_all() {
                        warn!(error = %err, "Tray resume_all failed");
                    }
                }
            }
            "quit" => {
                if let Some(lifecycle) = app.try_state::<AppLifecycleState>() {
                    lifecycle.set_exiting(true);
                }
                if let Some(state) = app.try_state::<AppState>() {
                    state.engine.shutdown();
                }
                power::set_keep_awake(false);
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Err(err) = show_or_recreate_main_window(app) {
                    error!(error = %err, "Failed to restore main window on tray click");
                }
            }
        })
        .build(app)?;

    Ok(())
}

pub fn update_tray_tooltip(
    app: &tauri::AppHandle,
    snapshot: &GlobalSnapshot,
    show_speed: bool,
    lightweight_resident: bool,
) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    let text = if show_speed && (snapshot.active_count > 0 || snapshot.total_download_bps > 0) {
        format!(
            "Veloce · 下载中 ({}) · {}",
            snapshot.active_count,
            format_speed_short(snapshot.total_download_bps)
        )
    } else if lightweight_resident {
        "Veloce · 轻量驻留".to_string()
    } else {
        "Veloce · 后台就绪".to_string()
    };
    let _ = tray.set_tooltip(Some(text));
}

pub fn format_speed_short(bps: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bps as f64;
    if b >= GB {
        format!("{:.2} GB/s", b / GB)
    } else if b >= MB {
        format!("{:.1} MB/s", b / MB)
    } else if b >= KB {
        format!("{:.0} KB/s", b / KB)
    } else {
        format!("{bps} B/s")
    }
}
