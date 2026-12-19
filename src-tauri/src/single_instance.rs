use crate::{lifecycle, AppState};
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tauri::{Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use veloce_core::generate_api_token;

const INSTANCE_FILE: &str = "desktop-instance.json";
const MAX_MESSAGE_BYTES: u64 = 8 * 1024;
const CLIENT_CONNECT_TIMEOUT: Duration = Duration::from_millis(250);
const CLIENT_IO_TIMEOUT: Duration = Duration::from_millis(2000);
const SERVER_IO_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct InstanceEndpoint {
    port: u16,
    token: String,
    pid: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ActivationRequest {
    token: String,
    target: Option<String>,
}

pub struct DesktopInstanceGuard {
    path: PathBuf,
    pid: u32,
    token: String,
}

impl DesktopInstanceGuard {
    pub fn cleanup(&self) {
        cleanup_if_owned(&self.path, self.pid, &self.token);
    }
}

impl Drop for DesktopInstanceGuard {
    fn drop(&mut self) {
        self.cleanup();
    }
}

fn instance_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(INSTANCE_FILE)
}

fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() || ab.is_empty() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn read_endpoint(path: &Path) -> Option<InstanceEndpoint> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn write_endpoint(path: &Path, endpoint: &InstanceEndpoint) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(endpoint)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp_path = path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &bytes)?;
    if let Err(err) = std::fs::rename(&tmp_path, path) {
        // Windows rename can fail if destination exists on older filesystems/handles; fallback to direct write.
        let _ = std::fs::remove_file(&tmp_path);
        std::fs::write(path, &bytes).map_err(|_| err)?;
    }
    Ok(())
}

fn cleanup_if_owned(path: &Path, pid: u32, token: &str) {
    let Some(existing) = read_endpoint(path) else {
        return;
    };
    if existing.pid == pid && constant_time_eq(&existing.token, token) {
        let _ = std::fs::remove_file(path);
    }
}

/// If a Veloce desktop instance is already running for `data_dir`, ask it to show its main window
/// (and optionally open `open_target`) and return `true`.
pub fn try_activate_existing(data_dir: &Path, open_target: Option<&str>) -> bool {
    let path = instance_file_path(data_dir);
    let Some(endpoint) = read_endpoint(&path) else {
        return false;
    };

    let addr = SocketAddr::from(([127, 0, 0, 1], endpoint.port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, CLIENT_CONNECT_TIMEOUT) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(CLIENT_IO_TIMEOUT));
    let _ = stream.set_write_timeout(Some(CLIENT_IO_TIMEOUT));

    let req = ActivationRequest {
        token: endpoint.token,
        target: open_target.map(ToString::to_string),
    };
    let Ok(mut payload) = serde_json::to_vec(&req) else {
        return false;
    };
    payload.push(b'\n');

    if stream.write_all(&payload).is_err() {
        return false;
    }
    let _ = stream.flush();

    let mut reader = BufReader::new(stream.take(MAX_MESSAGE_BYTES));
    let mut line = String::new();
    match reader.read_line(&mut line) {
        Ok(n) if n > 0 => line.starts_with("OK"),
        _ => false,
    }
}

/// Start the per-`data_dir` single-instance activation listener and write `desktop-instance.json`.
pub fn start_listener(
    app: tauri::AppHandle,
    data_dir: PathBuf,
    cancel: CancellationToken,
) -> std::io::Result<DesktopInstanceGuard> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    listener.set_nonblocking(true)?;
    let port = listener.local_addr()?.port();
    let token = generate_api_token();
    let pid = std::process::id();
    let path = instance_file_path(&data_dir);

    let endpoint = InstanceEndpoint {
        port,
        token: token.clone(),
        pid,
    };
    write_endpoint(&path, &endpoint)?;

    let token_expected = token.clone();
    tauri::async_runtime::spawn(async move {
        let listener = match tokio::net::TcpListener::from_std(listener) {
            Ok(l) => l,
            Err(err) => {
                error!(error = %err, "Failed to register single-instance listener with Tokio");
                return;
            }
        };
        info!(port, "Single-instance wake-up listener ready");

        loop {
            tokio::select! {
                _ = cancel.cancelled() => break,
                accepted = listener.accept() => {
                    let Ok((stream, _peer)) = accepted else {
                        continue;
                    };
                    let app_c = app.clone();
                    let expected_c = token_expected.clone();
                    tauri::async_runtime::spawn(async move {
                        handle_connection(stream, &app_c, &expected_c).await;
                    });
                }
            }
        }
    });

    Ok(DesktopInstanceGuard { path, pid, token })
}

async fn handle_connection(
    stream: tokio::net::TcpStream,
    app: &tauri::AppHandle,
    expected_token: &str,
) {
    let _ = tokio::time::timeout(SERVER_IO_TIMEOUT, async move {
        let (read_half, mut write_half) = stream.into_split();
        let mut reader = TokioBufReader::new(read_half.take(MAX_MESSAGE_BYTES));
        let mut line = String::new();
        let Ok(n) = reader.read_line(&mut line).await else {
            return;
        };
        if n == 0 {
            return;
        }
        let Ok(req) = serde_json::from_str::<ActivationRequest>(line.trim()) else {
            let _ = write_half.write_all(b"ERR\n").await;
            return;
        };
        if !constant_time_eq(&req.token, expected_token) {
            warn!("Rejected unauthorized single-instance activation attempt");
            let _ = write_half.write_all(b"ERR\n").await;
            return;
        }

        if let Some(target) = req.target.filter(|t| !t.trim().is_empty()) {
            let target = target.trim().to_string();
            if let Some(state) = app.try_state::<AppState>() {
                if let Ok(mut slot) = state.pending_external_open.lock() {
                    *slot = Some(target.clone());
                }
            }
            if let Err(err) = lifecycle::show_or_recreate_main_window(app) {
                error!(error = %err, "Failed to restore main window for activation target");
            }
            let _ = app.emit("veloce://external-open", target);
        } else if let Err(err) = lifecycle::show_or_recreate_main_window(app) {
            error!(error = %err, "Failed to restore main window for single-instance activation");
        }

        let _ = write_half.write_all(b"OK\n").await;
        let _ = write_half.flush().await;
    })
    .await;
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("veloce-si-{name}-{nanos}"));
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn constant_time_eq_rejects_mismatch_and_empty() {
        assert!(constant_time_eq("abc123", "abc123"));
        assert!(!constant_time_eq("", ""));
        assert!(!constant_time_eq("abc123", "abc124"));
        assert!(!constant_time_eq("abc", "abcd"));
    }

    #[test]
    fn endpoint_round_trip_and_owned_cleanup() {
        let dir = scratch_dir("roundtrip");
        let path = instance_file_path(&dir);
        let ep = InstanceEndpoint {
            port: 41234,
            token: "tok-a".to_string(),
            pid: 1234,
        };
        write_endpoint(&path, &ep).expect("write endpoint");
        assert_eq!(read_endpoint(&path), Some(ep));

        // Different pid or token must NOT delete the file.
        cleanup_if_owned(&path, 9999, "tok-a");
        assert!(path.exists());
        cleanup_if_owned(&path, 1234, "tok-b");
        assert!(path.exists());

        // Matching pid and token cleans up the file.
        cleanup_if_owned(&path, 1234, "tok-a");
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn try_activate_returns_false_for_missing_or_stale_endpoint() {
        let dir = scratch_dir("stale");
        assert!(!try_activate_existing(&dir, None));

        // Invalid JSON is ignored gracefully.
        let path = instance_file_path(&dir);
        std::fs::write(&path, "{not-json").expect("write corrupt");
        assert!(!try_activate_existing(&dir, None));

        // Closed loopback port returns false.
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
        let unused_port = listener.local_addr().expect("addr").port();
        drop(listener);
        write_endpoint(
            &path,
            &InstanceEndpoint {
                port: unused_port,
                token: "stale-tok".to_string(),
                pid: 1,
            },
        )
        .expect("write stale");
        assert!(!try_activate_existing(&dir, None));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
