use crate::notify::send_clipboard_toast;
use crate::AppState;
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{Emitter, Manager};
use tokio_util::sync::CancellationToken;
use veloce_core::naming::filename_from_url;

const DOWNLOADABLE_EXTENSIONS: &[&str] = &[
    "zip", "rar", "7z", "tar", "gz", "bz2", "xz", "zst", "exe", "msi", "dmg", "pkg", "deb", "rpm",
    "appimage", "apk", "iso", "mp4", "mkv", "mov", "avi", "webm", "flv", "mp3", "flac", "wav",
    "pdf", "epub", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "bin", "img", "torrent", "m3u8",
    "mpd",
];

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardDetectedPayload {
    pub url: String,
    pub filename_hint: String,
    pub auto_open: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClipboardRoute {
    /// A link copied while the user is already focused in Veloce: do not nag with a panel.
    Suppress,
    /// Auto-open the standalone download panel without raising the main window.
    HandoffWindow,
    /// Show the non-intrusive clipboard card inside the main window.
    MainPrompt,
    /// Main window is not created (silent tray mode): show a Windows toast.
    Toast,
}

fn clipboard_route(auto_open: bool, main_exists: bool, main_focused: bool) -> ClipboardRoute {
    if auto_open {
        if main_focused {
            ClipboardRoute::Suppress
        } else {
            ClipboardRoute::HandoffWindow
        }
    } else if main_exists {
        ClipboardRoute::MainPrompt
    } else {
        ClipboardRoute::Toast
    }
}

/// Clear the pending clipboard item only when it is the URL being acknowledged.
/// Returns true when an item was removed.
pub fn consume_pending_clipboard(pending: &Mutex<Option<ClipboardDetectedPayload>>, url: &str) -> bool {
    let target = url.trim();
    if target.is_empty() {
        return false;
    }
    if let Ok(mut slot) = pending.lock() {
        if slot
            .as_ref()
            .is_some_and(|item| item.url.trim() == target)
        {
            *slot = None;
            return true;
        }
    }
    false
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
                    let (enabled, auto_open) = app
                        .try_state::<AppState>()
                        .map(|s| {
                            let p = s.engine.preferences();
                            (p.clipboard_monitor, p.clipboard_auto_open)
                        })
                        .unwrap_or((false, false));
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
                    if let Some(state) = app.try_state::<AppState>() {
                        if let Ok(mut ignored) = state.ignored_clipboard_url.lock() {
                            if ignored.as_deref() == Some(url.as_str()) {
                                *ignored = None;
                                last_url = url;
                                continue;
                            }
                        }
                    }
                    last_url = url.clone();

                    let filename_hint = if url.starts_with("magnet:?") {
                        "磁力链接任务".to_string()
                    } else {
                        filename_from_url(&url).unwrap_or_else(|| "下载资源".to_string())
                    };
                    let payload = ClipboardDetectedPayload {
                        url: url.clone(),
                        filename_hint: filename_hint.clone(),
                        auto_open,
                    };

                    let main_window = app.get_webview_window("main");
                    let main_exists = main_window.is_some();
                    let main_focused = main_window.as_ref().is_some_and(|w| {
                        w.is_visible().unwrap_or(false)
                            && !w.is_minimized().unwrap_or(false)
                            && w.is_focused().unwrap_or(false)
                    });
                    let route = clipboard_route(auto_open, main_exists, main_focused);
                    if route == ClipboardRoute::Suppress {
                        // The user is already inside Veloce and said they will click
                        // "新增下载" manually. Do not create a pending prompt either,
                        // otherwise reopening the window would ask them again.
                        continue;
                    }

                    if let Some(state) = app.try_state::<AppState>() {
                        if let Ok(mut pending) = state.pending_clipboard_url.lock() {
                            *pending = Some(payload.clone());
                        }
                    }

                    match route {
                        ClipboardRoute::HandoffWindow => {
                            let app_c = app.clone();
                            let payload_c = payload.clone();
                            tauri::async_runtime::spawn(async move {
                                let _ = crate::handoff_window::show_handoff_window(&app_c);
                                let _ = app_c.emit_to(
                                    crate::handoff_window::HANDOFF_WINDOW_LABEL,
                                    "veloce://clipboard-detected",
                                    &payload_c,
                                );
                            });
                        }
                        ClipboardRoute::MainPrompt => {
                            let _ = app.emit_to("main", "veloce://clipboard-detected", &payload);
                        }
                        ClipboardRoute::Toast => send_clipboard_toast(&filename_hint),
                        ClipboardRoute::Suppress => {}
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

    if let Some(mag) = trimmed
        .split_whitespace()
        .find(|w| w.to_ascii_lowercase().starts_with("magnet:?xt="))
    {
        let cleaned = mag.trim_end_matches([',', '.', ';', ')', ']', '>', '"', '\'']);
        return Some(cleaned.to_string());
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
    let query_lower = parsed.query().unwrap_or("").to_ascii_lowercase();
    let has_dl_hint = path_lower.contains("/releases/download/")
        || path_lower.contains("/archive/")
        || path_lower.contains("/download/")
        || query_lower.contains("response-content-disposition=")
        || query_lower.contains("filename=")
        || query_lower.contains("attname=");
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
pub fn read_clipboard_unicode_text() -> Option<String> {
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
pub fn read_clipboard_unicode_text() -> Option<String> {
    None
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn payload(url: &str, auto_open: bool) -> ClipboardDetectedPayload {
        ClipboardDetectedPayload {
            url: url.to_string(),
            filename_hint: "sample.zip".to_string(),
            auto_open,
        }
    }

    #[test]
    fn clipboard_routing_never_auto_opens_inside_a_focused_main_window() {
        assert_eq!(clipboard_route(true, true, true), ClipboardRoute::Suppress);
        assert_eq!(clipboard_route(true, true, false), ClipboardRoute::HandoffWindow);
        assert_eq!(clipboard_route(true, false, false), ClipboardRoute::HandoffWindow);
        assert_eq!(clipboard_route(false, true, true), ClipboardRoute::MainPrompt);
        assert_eq!(clipboard_route(false, false, false), ClipboardRoute::Toast);
    }

    #[test]
    fn acknowledging_a_url_clears_only_the_matching_pending_item() {
        let slot = Mutex::new(Some(payload("https://example.com/a.zip", true)));
        assert!(!consume_pending_clipboard(&slot, "https://example.com/b.zip"));
        assert!(slot.lock().expect("lock").is_some());
        assert!(!consume_pending_clipboard(&slot, "   "));
        assert!(consume_pending_clipboard(&slot, " https://example.com/a.zip "));
        assert!(slot.lock().expect("lock").is_none());
        assert!(!consume_pending_clipboard(&slot, "https://example.com/a.zip"));
    }

    #[test]
    fn extract_downloadable_url_handles_links_and_plain_text() {
        assert_eq!(
            extract_downloadable_url("https://example.com/files/sample.zip").as_deref(),
            Some("https://example.com/files/sample.zip")
        );
        assert_eq!(
            extract_downloadable_url("下载这个 https://example.com/releases/download/v1/app.exe 吧").as_deref(),
            Some("https://example.com/releases/download/v1/app.exe")
        );
        assert!(extract_downloadable_url("https://example.com/article").is_none());
        assert!(extract_downloadable_url("just some text").is_none());
    }
}
