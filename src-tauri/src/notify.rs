use crate::tray::format_speed_short;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use veloce_core::{GlobalSnapshot, TaskStatus};

const PROGRESS_TOAST_THROTTLE: Duration = Duration::from_secs(1);

pub struct NotificationTracker {
    prev_statuses: HashMap<String, TaskStatus>,
    last_progress_toast: Option<Instant>,
    progress_toast_shown: bool,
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
            last_progress_toast: None,
            progress_toast_shown: false,
        }
    }

    pub fn process_snapshot(&mut self, snapshot: &GlobalSnapshot, toast_progress_enabled: bool) {
        // 1. Detect transitions to Completed / Failed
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

        // 2. Aggregated native Windows in-place progress bar toast while downloading
        if !toast_progress_enabled {
            return;
        }

        if snapshot.active_count > 0 {
            let should_send = match self.last_progress_toast {
                None => true,
                Some(t) => t.elapsed() >= PROGRESS_TOAST_THROTTLE,
            };
            if should_send {
                let mut total_known = 0u64;
                let mut downloaded_known = 0u64;
                for task in &snapshot.tasks {
                    if task.record.status.is_active() {
                        if let Some(total) = task.record.total_bytes.filter(|&v| v > 0) {
                            total_known = total_known.saturating_add(total);
                            downloaded_known = downloaded_known
                                .saturating_add(task.record.downloaded_bytes.min(total));
                        }
                    }
                }
                let ratio = if total_known > 0 {
                    (downloaded_known as f32 / total_known as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let title = format!("正在下载 {} 个任务", snapshot.active_count);
                let status = format!("当前速率 {}", format_speed_short(snapshot.total_download_bps));
                let value_str = if total_known > 0 {
                    format!("{:.1}%", ratio * 100.0)
                } else {
                    "下载中…".to_string()
                };
                self.update_progress_toast(&title, &status, ratio, &value_str);
                self.last_progress_toast = Some(Instant::now());
            }
        } else if self.progress_toast_shown {
            self.finish_progress_toast();
            self.last_progress_toast = None;
        }
    }

    #[cfg(target_os = "windows")]
    fn update_progress_toast(&mut self, title: &str, status: &str, value: f32, value_str: &str) {
        use tauri_winrt_notification::{Duration as ToastDuration, Progress, Toast};
        let progress = Progress {
            tag: "veloce-dl-progress".to_string(),
            title: title.to_string(),
            status: status.to_string(),
            value,
            value_string: value_str.to_string(),
        };
        if self.progress_toast_shown {
            let updater = Toast::new(Toast::POWERSHELL_APP_ID);
            if updater.set_progress(&progress).is_ok() {
                return;
            }
        }
        let toast = Toast::new(Toast::POWERSHELL_APP_ID)
            .title("Veloce 下载器")
            .sound(None)
            .duration(ToastDuration::Short)
            .progress(&progress);
        if toast.show().is_ok() {
            self.progress_toast_shown = true;
        }
    }

    #[cfg(target_os = "windows")]
    fn finish_progress_toast(&mut self) {
        use tauri_winrt_notification::{Progress, Toast};
        let updater = Toast::new(Toast::POWERSHELL_APP_ID);
        let progress = Progress {
            tag: "veloce-dl-progress".to_string(),
            title: "队列已完成".to_string(),
            status: "全部任务处理结束".to_string(),
            value: 1.0,
            value_string: "100%".to_string(),
        };
        let _ = updater.set_progress(&progress);
        self.progress_toast_shown = false;
    }

    #[cfg(not(target_os = "windows"))]
    fn update_progress_toast(&mut self, title: &str, status: &str, value: f32, value_str: &str) {
        tracing::debug!(title, status, value, value_str, "Progress notification (stub)");
        self.progress_toast_shown = true;
    }

    #[cfg(not(target_os = "windows"))]
    fn finish_progress_toast(&mut self) {
        self.progress_toast_shown = false;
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
    let _ = Toast::new(Toast::POWERSHELL_APP_ID)
        .title(title)
        .text1(body)
        .duration(ToastDuration::Short)
        .show();
}

#[cfg(not(target_os = "windows"))]
fn send_event_toast(title: &str, body: &str) {
    tracing::info!(title, body, "Notification event");
}
