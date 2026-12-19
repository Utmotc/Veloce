use crate::lifecycle::show_or_recreate_main_window;
use tauri::image::Image;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;
use tracing::{error, warn};
use veloce_core::GlobalSnapshot;

pub const TRAY_ID: &str = "veloce-main-tray";

#[cfg(target_os = "windows")]
fn system_prefers_dark() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize") {
        if let Ok(val) = key.get_value::<u32, _>("AppsUseLightTheme") {
            return val == 0;
        }
    }
    false
}

#[cfg(not(target_os = "windows"))]
fn system_prefers_dark() -> bool {
    false
}

pub fn resolve_is_dark(theme: &str) -> bool {
    match theme {
        "dark" => true,
        "light" => false,
        _ => system_prefers_dark(),
    }
}

fn tray_icon_for_dark(is_dark: bool) -> tauri::Result<Image<'static>> {
    if is_dark {
        Image::from_bytes(include_bytes!("../icons/tray-dark.png"))
    } else {
        Image::from_bytes(include_bytes!("../icons/tray-light.png"))
    }
}

fn app_icon_for_dark(is_dark: bool) -> tauri::Result<Image<'static>> {
    if is_dark {
        Image::from_bytes(include_bytes!("../icons/app-dark.png"))
    } else {
        Image::from_bytes(include_bytes!("../icons/app-light.png"))
    }
}

/// Sync BOTH the system tray icon AND window/taskbar icons on the Win32 UI thread.
pub fn sync_theme_icons(app: &tauri::AppHandle, is_dark: bool) {
    let app_c = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(tray) = app_c.tray_by_id(TRAY_ID) {
            if let Ok(icon) = tray_icon_for_dark(is_dark) {
                let _ = tray.set_icon(Some(icon));
            }
        }
        if let Ok(app_icon) = app_icon_for_dark(is_dark) {
            for label in ["main", "handoff-dialog"] {
                if let Some(win) = app_c.get_webview_window(label) {
                    let _ = win.set_icon(app_icon.clone());
                }
            }
        }
    });
}

pub fn sync_theme_icons_for_pref(app: &tauri::AppHandle, theme: &str) {
    sync_theme_icons(app, resolve_is_dark(theme));
}

pub fn setup_tray(app: &tauri::AppHandle, initial_theme: &str) -> tauri::Result<()> {
    let icon = tray_icon_for_dark(resolve_is_dark(initial_theme))?;

    TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip("Veloce · 后台就绪")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| match event {
            TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            }
            | TrayIconEvent::DoubleClick {
                button: MouseButton::Left,
                ..
            } => {
                let app_c = tray.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = show_or_recreate_main_window(&app_c) {
                        error!(error = %err, "Failed to restore main window on tray click");
                    }
                });
            }
            TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Up,
                ..
            } => {
                let app_c = tray.app_handle().clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = crate::context_menu::show_context_menu(&app_c, "tray") {
                        warn!(error = %err, "Failed to open tray glass context menu");
                    }
                });
            }
            _ => {}
        })
        .build(app)?;

    if !is_tray_icon_registered(app) {
        warn!("System tray icon built but not registered with Windows shell (e.g. Low Integrity / UIPI); close will fall back to exiting");
    }

    Ok(())
}

/// Check whether the tray icon is actually registered with the OS shell.
/// On Windows, `tray-icon` returns `Ok` even when `Shell_NotifyIconW(NIM_ADD)` fails under UIPI/Low Integrity.
pub fn is_tray_icon_registered(app: &tauri::AppHandle) -> bool {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return false;
    };
    #[cfg(target_os = "windows")]
    {
        matches!(tray.rect(), Ok(Some(_)))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = tray;
        true
    }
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
