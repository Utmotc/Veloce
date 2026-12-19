use std::collections::HashMap;
use std::path::Path;
use veloce_core::{GlobalSnapshot, TaskStatus};

pub const VELOCE_AUMID: &str = "dev.veloce.downloader";

/// Register Veloce's own Windows AppUserModelId so toast notifications show "Veloce"
/// with the app icon instead of "Windows PowerShell".
#[cfg(target_os = "windows")]
pub fn init_windows_notifications(data_dir: &Path) {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let icon_path = data_dir.join("veloce-notify.png");
    let icon_bytes = include_bytes!("../icons/128x128.png");
    let needs_write = std::fs::metadata(&icon_path)
        .map(|m| m.len() != icon_bytes.len() as u64)
        .unwrap_or(true);
    if needs_write {
        if let Err(err) = std::fs::write(&icon_path, icon_bytes) {
            tracing::warn!(error = %err, "Failed to write notification icon file");
        }
    }

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let subkey = format!(r"Software\Classes\AppUserModelId\{VELOCE_AUMID}");
    match hkcu.create_subkey(&subkey) {
        Ok((key, _)) => {
            let _ = key.set_value("DisplayName", &"Veloce");
            if icon_path.exists() {
                let _ = key.set_value("IconUri", &icon_path.to_string_lossy().to_string());
            }
            let _ = key.set_value("IconBackgroundColor", &"0");
        }
        Err(err) => {
            tracing::warn!(error = %err, "Failed to register Veloce AppUserModelId for notifications");
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub fn init_windows_notifications(_data_dir: &Path) {}

pub struct NotificationTracker {
    prev_statuses: HashMap<String, TaskStatus>,
}

impl Default for NotificationTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationTracker {
    pub fn new() -> Self {
        Self {
            prev_statuses: HashMap::new(),
        }
    }

    pub fn process_snapshot(&mut self, snapshot: &GlobalSnapshot, _toast_progress_enabled: bool) {
        // Only emit Windows event toasts when a task completes or fails (no ongoing progress toast).
        let mut next_statuses = HashMap::with_capacity(snapshot.tasks.len());
        for task in &snapshot.tasks {
            let id = &task.record.id;
            let status = task.record.status;
            if let Some(prev) = self.prev_statuses.get(id) {
                if prev.is_active() && status == TaskStatus::Completed {
                    send_event_toast("下载完成", &task.record.filename);
                } else if prev.is_active() && status == TaskStatus::Failed {
                    let detail = task
                        .record
                        .error_message
                        .as_deref()
                        .unwrap_or("未知错误");
                    send_event_toast("下载失败", &format!("{} · {}", task.record.filename, detail));
                }
            }
            next_statuses.insert(id.clone(), status);
        }
        self.prev_statuses = next_statuses;
    }
}

pub fn send_clipboard_toast(filename_hint: &str) {
    send_event_toast(
        "检测到可下载链接",
        &format!("{filename_hint} — 点击托盘图标打开 Veloce"),
    );
}

#[cfg(target_os = "windows")]
fn send_event_toast(title: &str, body: &str) {
    use tauri_winrt_notification::{Duration as ToastDuration, Toast};
    let _ = Toast::new(VELOCE_AUMID)
        .title(title)
        .text1(body)
        .duration(ToastDuration::Short)
        .show();
}

#[cfg(not(target_os = "windows"))]
fn send_event_toast(title: &str, body: &str) {
    tracing::info!(title, body, "Notification event");
}
