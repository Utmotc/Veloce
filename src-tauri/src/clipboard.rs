use crate::notify::send_clipboard_toast;
use crate::AppState;
use serde::Serialize;
use std::time::Duration;
use tauri::{Emitter, Manager};
use tokio_util::sync::CancellationToken;
use veloce_core::naming::filename_from_url;

const DOWNLOADABLE_EXTENSIONS: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "bz2", "xz", "zst", "exe", "msi", "dmg", "pkg", "deb", "rpm",
    "appimage", "apk", "iso", "mp4", "mkv", "mov", "avi", "webm", "flv", "mp3", "flac", "wav",
    "pdf", "epub", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "bin", "img",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardDetectedPayload {
    pub url: String,
    pub filename_hint: String,
}

pub fn spawn_clipboard_monitor(app: tauri::AppHandle, cancel: CancellationToken) {
    tauri::async_runtime::spawn(async move {
        let mut last_seq = get_clipboard_sequence_number();
        let mut last_url = String::new();
        let mut interval = tokio::time::interval(Duration::from_secs(1));

        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                _ = interval.tick() => {
                    let enabled = app
                        .try_state::<AppState>()
                        .map(|s| s.engine.preferences().clipboard_monitor)
                        .unwrap_or(false);
                    if !enabled {
                        last_seq = get_clipboard_sequence_number();
                        continue;
                    }

                    let seq = get_clipboard_sequence_number();
                    if seq == last_seq {
                        continue;
                    }
                    last_seq = seq;

                    let Some(text) = read_clipboard_unicode_text() else {
                        continue;
                    };
                    let Some(url) = extract_downloadable_url(&text) else {
                        continue;
                    };
                    if url == last_url {
                        continue;
                    }
                    last_url = url.clone();

                    let filename_hint = filename_from_url(&url).unwrap_or_else(|| "下载资源".to_string());
                    let payload = ClipboardDetectedPayload {
                        url: url.clone(),
                        filename_hint: filename_hint.clone(),
                    };

                    if let Some(state) = app.try_state::<AppState>() {
                        if let Ok(mut pending) = state.pending_clipboard_url.lock() {
                            *pending = Some(payload.clone());
                        }
                    }

                    if app.get_webview_window("main").is_some() {
                        let _ = app.emit("veloce://clipboard-detected", &payload);
                    } else {
                        send_clipboard_toast(&filename_hint);
                    }
                }
            }
        }
    });
}

pub fn extract_downloadable_url(text: &str) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 2048 {
        return None;
    }

    let token = trimmed
        .split_whitespace()
        .find(|w| w.starts_with("http://") || w.starts_with("https://"))?;
    let cleaned = token.trim_end_matches([',', '.', ';', ')', ']', '>', '"', '\'']);
    let parsed = url::Url::parse(cleaned).ok()?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return None;
    }

    let path_lower = parsed.path().to_ascii_lowercase();
    let has_dl_hint = path_lower.contains("/releases/download/")
        || path_lower.contains("/archive/")
        || path_lower.contains("/download/");
    let has_ext = path_lower
        .rsplit('.')
        .next()
        .map(|ext| DOWNLOADABLE_EXTENSIONS.contains(&ext))
        .unwrap_or(false);

    if has_dl_hint || has_ext {
        Some(parsed.to_string())
    } else {
        None
    }
}

#[cfg(windows)]
fn get_clipboard_sequence_number() -> u32 {
    use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
    // SAFETY: Lock-free Win32 query requiring no clipboard open.
    unsafe { GetClipboardSequenceNumber() }
}

#[cfg(not(windows))]
fn get_clipboard_sequence_number() -> u32 {
    0
}

#[cfg(windows)]
fn read_clipboard_unicode_text() -> Option<String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    const CF_UNICODETEXT: u32 = 13;

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            // SAFETY: Matches a successful OpenClipboard call.
            unsafe {
                CloseClipboard();
            }
        }
    }

    // SAFETY: Balanced OpenClipboard/CloseClipboard via RAII guard and bounded UTF-16 read.
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let _guard = ClipboardGuard;

        let handle = GetClipboardData(CF_UNICODETEXT);
        if handle.is_null() {
            return None;
        }
        let size_bytes = GlobalSize(handle);
        if size_bytes == 0 || size_bytes > 16 * 1024 {
            return None;
        }
        let ptr = GlobalLock(handle) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let max_u16 = size_bytes / 2;
        let slice = std::slice::from_raw_parts(ptr, max_u16);
        let len = slice.iter().position(|&c| c == 0).unwrap_or(max_u16);
        let text = String::from_utf16_lossy(&slice[..len]);
        GlobalUnlock(handle);
        Some(text)
    }
}

#[cfg(not(windows))]
fn read_clipboard_unicode_text() -> Option<String> {
    None
}
