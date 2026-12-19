use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{Emitter, Manager};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use veloce_core::GlobalSnapshot;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerState {
    pub keep_awake_active: bool,
    pub shutdown_armed: bool,
    pub shutdown_countdown_active: bool,
    pub shutdown_remaining_seconds: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShutdownCountdownPayload {
    pub active: bool,
    pub remaining_seconds: u32,
}

pub struct PowerManager {
    keep_awake_active: AtomicBool,
    shutdown_armed: AtomicBool,
    observed_active_while_armed: AtomicBool,
    countdown_active: AtomicBool,
    remaining_seconds: AtomicU32,
    countdown_cancel: Mutex<Option<CancellationToken>>,
}

impl Default for PowerManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PowerManager {
    pub fn new() -> Self {
        Self {
            keep_awake_active: AtomicBool::new(false),
            shutdown_armed: AtomicBool::new(false),
            observed_active_while_armed: AtomicBool::new(false),
            countdown_active: AtomicBool::new(false),
            remaining_seconds: AtomicU32::new(0),
            countdown_cancel: Mutex::new(None),
        }
    }

    pub fn state(&self) -> PowerState {
        PowerState {
            keep_awake_active: self.keep_awake_active.load(Ordering::Relaxed),
            shutdown_armed: self.shutdown_armed.load(Ordering::Relaxed),
            shutdown_countdown_active: self.countdown_active.load(Ordering::Relaxed),
            shutdown_remaining_seconds: self.remaining_seconds.load(Ordering::Relaxed),
        }
    }

    pub fn sync_keep_awake(&self, should_keep_awake: bool) {
        let prev = self
            .keep_awake_active
            .swap(should_keep_awake, Ordering::Relaxed);
        if prev != should_keep_awake {
            set_keep_awake(should_keep_awake);
        }
    }

    pub fn set_shutdown_armed(&self, armed: bool, has_active_or_queued: bool) {
        self.shutdown_armed.store(armed, Ordering::SeqCst);
        self.observed_active_while_armed
            .store(armed && has_active_or_queued, Ordering::SeqCst);
        if !armed {
            self.cancel_countdown_inner();
        }
    }

    pub fn cancel_shutdown(&self, app: &tauri::AppHandle) {
        self.shutdown_armed.store(false, Ordering::SeqCst);
        self.observed_active_while_armed
            .store(false, Ordering::SeqCst);
        self.cancel_countdown_inner();
        emit_countdown(app, false, 0);
    }

    fn cancel_countdown_inner(&self) {
        if let Ok(mut g) = self.countdown_cancel.lock() {
            if let Some(tok) = g.take() {
                tok.cancel();
            }
        }
        self.countdown_active.store(false, Ordering::SeqCst);
        self.remaining_seconds.store(0, Ordering::SeqCst);
    }

    pub fn observe_snapshot(self: &Arc<Self>, app: &tauri::AppHandle, snapshot: &GlobalSnapshot) {
        if !self.shutdown_armed.load(Ordering::SeqCst) {
            return;
        }
        let pending = snapshot.active_count + snapshot.queued_count;
        if pending > 0 {
            self.observed_active_while_armed
                .store(true, Ordering::SeqCst);
            return;
        }

        if self.observed_active_while_armed.load(Ordering::SeqCst) {
            // All downloads finished while auto-shutdown was armed!
            self.shutdown_armed.store(false, Ordering::SeqCst);
            self.observed_active_while_armed
                .store(false, Ordering::SeqCst);
            self.start_shutdown_countdown(app.clone());
        }
    }

    fn start_shutdown_countdown(self: &Arc<Self>, app: tauri::AppHandle) {
        self.cancel_countdown_inner();
        let cancel = CancellationToken::new();
        if let Ok(mut g) = self.countdown_cancel.lock() {
            *g = Some(cancel.clone());
        }
        self.countdown_active.store(true, Ordering::SeqCst);
        self.remaining_seconds.store(60, Ordering::SeqCst);
        emit_countdown(&app, true, 60);
        info!("All downloads completed; starting 60s cancellable shutdown countdown");

        let pm = Arc::clone(self);
        tauri::async_runtime::spawn(async move {
            for remaining in (1..=60u32).rev() {
                pm.remaining_seconds.store(remaining, Ordering::SeqCst);
                emit_countdown(&app, true, remaining);
                tokio::select! {
                    _ = cancel.cancelled() => {
                        info!("Auto-shutdown countdown cancelled by user");
                        return;
                    }
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {}
                }
            }
            pm.countdown_active.store(false, Ordering::SeqCst);
            pm.remaining_seconds.store(0, Ordering::SeqCst);
            emit_countdown(&app, false, 0);
            warn!("Auto-shutdown countdown elapsed; issuing system shutdown command");
            execute_os_shutdown();
        });
    }
}

fn emit_countdown(app: &tauri::AppHandle, active: bool, remaining_seconds: u32) {
    if app.get_webview_window("main").is_some() {
        let _ = app.emit(
            "veloce://shutdown-countdown",
            ShutdownCountdownPayload {
                active,
                remaining_seconds,
            },
        );
    }
}

#[cfg(windows)]
pub fn set_keep_awake(active: bool) {
    use windows_sys::Win32::System::Power::{
        SetThreadExecutionState, ES_CONTINUOUS, ES_SYSTEM_REQUIRED,
    };
    let flags = if active {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    // SAFETY: Win32 thread execution state API with documented bitflags.
    unsafe {
        SetThreadExecutionState(flags);
    }
}

#[cfg(not(windows))]
pub fn set_keep_awake(active: bool) {
    tracing::debug!(active, "Keep-awake toggle (non-Windows stub)");
}

fn execute_os_shutdown() {
    #[cfg(target_os = "windows")]
    {
        if let Err(err) = std::process::Command::new("shutdown")
            .args(["/s", "/t", "0"])
            .spawn()
        {
            error!(error = %err, "Failed to invoke Windows shutdown command");
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Err(err) = std::process::Command::new("shutdown")
            .args(["-h", "now"])
            .spawn()
        {
            error!(error = %err, "Failed to invoke shutdown command");
        }
    }
}
