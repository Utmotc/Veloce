use crate::types::{AutomationConfig, TaskRecord};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::Duration;
use tracing::{info, warn};

const WEBHOOK_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebhookPayload<'a> {
    event: &'static str,
    timestamp: i64,
    task: WebhookTaskView<'a>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebhookTaskView<'a> {
    id: &'a str,
    filename: &'a str,
    save_dir: &'a str,
    status: &'static str,
    total_bytes: Option<u64>,
    downloaded_bytes: u64,
    checksum_sha256: Option<&'a str>,
    error_message: Option<&'a str>,
}

/// Standard RFC 2104 HMAC-SHA256 hex digest using `sha2::Sha256`.
pub fn hmac_sha256_hex(secret: &str, message: &[u8]) -> String {
    const BLOCK_SIZE: usize = 64;
    let key_bytes = secret.as_bytes();
    let mut padded = [0u8; BLOCK_SIZE];
    if key_bytes.len() > BLOCK_SIZE {
        let hashed = Sha256::digest(key_bytes);
        padded[..hashed.len()].copy_from_slice(&hashed);
    } else {
        padded[..key_bytes.len()].copy_from_slice(key_bytes);
    }

    let mut inner_pad = [0x36u8; BLOCK_SIZE];
    let mut outer_pad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        inner_pad[i] ^= padded[i];
        outer_pad[i] ^= padded[i];
    }

    let mut inner = Sha256::new();
    inner.update(inner_pad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(outer_pad);
    outer.update(inner_hash);
    hex::encode(outer.finalize())
}

/// Dispatch configured Webhook notifications and post-download scripts asynchronously.
/// Script metadata is passed strictly via environment variables (never interpolated into command strings).
pub fn trigger_task_event(
    client: reqwest::Client,
    cfg: AutomationConfig,
    event_name: &'static str,
    task: TaskRecord,
) {
    let want_webhook = cfg.webhook_enabled
        && !cfg.webhook_url.trim().is_empty()
        && ((event_name == "task.completed" && cfg.webhook_on_complete)
            || (event_name == "task.failed" && cfg.webhook_on_fail));

    let want_script = event_name == "task.completed"
        && cfg.post_script_enabled
        && !cfg.post_script_command.trim().is_empty();

    if !want_webhook && !want_script {
        return;
    }

    tokio::spawn(async move {
        if want_webhook {
            if let Err(err) = send_webhook(&client, &cfg, event_name, &task).await {
                warn!(task_id = %task.id, event = event_name, error = %err, "Webhook delivery failed");
            }
        }
        if want_script {
            run_post_script(&cfg.post_script_command, &task).await;
        }
    });
}

async fn send_webhook(
    client: &reqwest::Client,
    cfg: &AutomationConfig,
    event_name: &'static str,
    task: &TaskRecord,
) -> Result<(), String> {
    let payload = WebhookPayload {
        event: event_name,
        timestamp: chrono::Utc::now().timestamp_millis(),
        task: WebhookTaskView {
            id: &task.id,
            filename: &task.filename,
            save_dir: &task.save_dir,
            status: task.status.as_str(),
            total_bytes: task.total_bytes,
            downloaded_bytes: task.downloaded_bytes,
            checksum_sha256: task.checksum_sha256.as_deref(),
            error_message: task.error_message.as_deref(),
        },
    };
    let body = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;

    let mut req = client
        .post(cfg.webhook_url.trim())
        .timeout(WEBHOOK_TIMEOUT)
        .header("Content-Type", "application/json")
        .header("X-Veloce-Event", event_name);

    let secret = cfg.webhook_secret.trim();
    if !secret.is_empty() {
        let sig = hmac_sha256_hex(secret, &body);
        req = req.header("X-Veloce-Signature", format!("sha256={sig}"));
    }

    let resp = req.body(body).send().await.map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    info!(task_id = %task.id, event = event_name, "Webhook delivered");
    Ok(())
}

async fn run_post_script(command_str: &str, task: &TaskRecord) {
    let file_path = Path::new(&task.save_dir).join(&task.filename);
    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = tokio::process::Command::new("cmd");
        c.args(["/C", command_str.trim()]);
        c
    } else {
        let mut c = tokio::process::Command::new("sh");
        c.args(["-c", command_str.trim()]);
        c
    };

    cmd.env("VELOCE_TASK_ID", &task.id)
        .env("VELOCE_FILENAME", &task.filename)
        .env("VELOCE_FILE_PATH", file_path.to_string_lossy().as_ref())
        .env("VELOCE_SAVE_DIR", &task.save_dir)
        .env("VELOCE_URL", &task.url)
        .env(
            "VELOCE_SHA256",
            task.checksum_sha256.as_deref().unwrap_or(""),
        )
        .env("VELOCE_BYTES", task.downloaded_bytes.to_string());

    match cmd.output().await {
        Ok(out) => {
            if out.status.success() {
                info!(task_id = %task.id, "Post-download script finished successfully");
            } else {
                let stderr = String::from_utf8_lossy(&out.stderr);
                warn!(
                    task_id = %task.id,
                    status = %out.status,
                    stderr = %stderr.trim(),
                    "Post-download script exited with non-zero status"
                );
            }
        }
        Err(err) => {
            warn!(task_id = %task.id, error = %err, "Failed to spawn post-download script");
        }
    }
}
