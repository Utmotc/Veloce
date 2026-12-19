use crate::config::{normalize_display_path, AppPaths};
use crate::db::Database;
use crate::error::VeloceResult;
use crate::network::proxy::sanitize_proxy_url;
use crate::types::{DiagnosticExportResult, Preferences};
use regex::Regex;
use serde::Serialize;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticAppInfo {
    version: String,
    os: String,
    arch: String,
    portable_mode: bool,
    data_dir: String,
    exported_at: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SanitizedTaskSummary {
    id: String,
    protocol: String,
    status: String,
    filename: String,
    url_origin: String,
    total_bytes: Option<u64>,
    downloaded_bytes: u64,
    resumable: bool,
    error_code: Option<String>,
    error_message: Option<String>,
    created_at: i64,
}

/// Strip sensitive headers, cookies, tokens, and query parameters before writing diagnostics.
pub fn redact_sensitive_text(input: &str) -> String {
    static RE_HEADER: OnceLock<Regex> = OnceLock::new();
    static RE_TOKEN: OnceLock<Regex> = OnceLock::new();

    let re_header = RE_HEADER.get_or_init(|| {
        Regex::new(r"(?i)(authorization|cookie|set-cookie|x-api-key|x-veloce-token)\s*[:=]\s*[^\r\n,;]+")
            .unwrap_or_else(|_| unreachable!())
    });
    let re_token = RE_TOKEN.get_or_init(|| {
        Regex::new(r"(?i)(token|secret|password|passwd|key|sig|signature)=[^&\s]+")
            .unwrap_or_else(|_| unreachable!())
    });

    let step1 = re_header.replace_all(input, "$1: [REDACTED]");
    re_token.replace_all(&step1, "$1=[REDACTED]").into_owned()
}

fn redact_url_query(raw: &str) -> String {
    match url::Url::parse(raw) {
        Ok(mut u) => {
            if u.query().is_some() {
                u.set_query(Some("[REDACTED]"));
            }
            if !u.username().is_empty() || u.password().is_some() {
                let _ = u.set_username("***");
                let _ = u.set_password(Some("***"));
            }
            u.to_string()
        }
        Err(_) => redact_sensitive_text(raw),
    }
}

pub fn export_diagnostics_zip(
    paths: &AppPaths,
    db: &Database,
    prefs: &Preferences,
    target_dir: &Path,
) -> VeloceResult<DiagnosticExportResult> {
    std::fs::create_dir_all(target_dir)?;
    let ts = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let zip_path = target_dir.join(format!("veloce-diagnostics-{ts}.zip"));
    let file = File::create(&zip_path)?;
    let mut zip = ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut included_files = Vec::new();

    // 1. app_info.json
    let app_info = DiagnosticAppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        portable_mode: paths.portable_mode,
        data_dir: normalize_display_path(&paths.data_dir),
        exported_at: chrono::Utc::now().to_rfc3339(),
    };
    zip.start_file("app_info.json", options)
        .map_err(|e| crate::error::VeloceError::Internal(format!("ZIP write error: {e}")))?;
    zip.write_all(&serde_json::to_vec_pretty(&app_info)?)?;
    included_files.push("app_info.json".to_string());

    // 2. preferences_sanitized.json
    let mut sanitized_prefs = prefs.clone();
    sanitized_prefs.proxy.custom_url = sanitize_proxy_url(&sanitized_prefs.proxy.custom_url);
    if !sanitized_prefs.api.token.trim().is_empty() {
        sanitized_prefs.api.token = "[REDACTED]".to_string();
    }
    if !sanitized_prefs.automation.webhook_secret.trim().is_empty() {
        sanitized_prefs.automation.webhook_secret = "[REDACTED]".to_string();
    }
    if !sanitized_prefs.automation.webhook_url.trim().is_empty() {
        sanitized_prefs.automation.webhook_url =
            redact_url_query(&sanitized_prefs.automation.webhook_url);
    }
    zip.start_file("preferences_sanitized.json", options)
        .map_err(|e| crate::error::VeloceError::Internal(format!("ZIP write error: {e}")))?;
    zip.write_all(&serde_json::to_vec_pretty(&sanitized_prefs)?)?;
    included_files.push("preferences_sanitized.json".to_string());

    // 3. db_integrity.json
    let integrity = db.check_integrity(&paths.db_path)?;
    zip.start_file("db_integrity.json", options)
        .map_err(|e| crate::error::VeloceError::Internal(format!("ZIP write error: {e}")))?;
    zip.write_all(&serde_json::to_vec_pretty(&integrity)?)?;
    included_files.push("db_integrity.json".to_string());

    // 4. tasks_summary.json (headers/referer/query redacted)
    let tasks = db.list_tasks()?;
    let summaries: Vec<SanitizedTaskSummary> = tasks
        .into_iter()
        .map(|t| SanitizedTaskSummary {
            id: t.id,
            protocol: t.protocol.as_str().to_string(),
            status: t.status.as_str().to_string(),
            filename: t.filename,
            url_origin: redact_url_query(&t.url),
            total_bytes: t.total_bytes,
            downloaded_bytes: t.downloaded_bytes,
            resumable: t.resumable,
            error_code: t.error_code,
            error_message: t.error_message.as_deref().map(redact_sensitive_text),
            created_at: t.created_at,
        })
        .collect();
    zip.start_file("tasks_summary.json", options)
        .map_err(|e| crate::error::VeloceError::Internal(format!("ZIP write error: {e}")))?;
    zip.write_all(&serde_json::to_vec_pretty(&summaries)?)?;
    included_files.push("tasks_summary.json".to_string());

    // 5. Recent sanitized log files (up to 5)
    if let Ok(entries) = std::fs::read_dir(&paths.logs_dir) {
        let mut log_files: Vec<_> = entries
            .flatten()
            .filter(|e| e.path().extension().and_then(|s| s.to_str()) == Some("log"))
            .collect();
        log_files.sort_by_key(|e| {
            std::cmp::Reverse(
                e.metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(std::time::SystemTime::UNIX_EPOCH),
            )
        });

        for entry in log_files.into_iter().take(5) {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
                continue;
            };
            let mut content = String::new();
            if let Ok(mut f) = File::open(&path) {
                let _ = f.read_to_string(&mut content);
            }
            let redacted = redact_sensitive_text(&content);
            let arc_name = format!("logs/{name}");
            zip.start_file(&arc_name, options)
                .map_err(|e| crate::error::VeloceError::Internal(format!("ZIP write error: {e}")))?;
            zip.write_all(redacted.as_bytes())?;
            included_files.push(arc_name);
        }
    }

    zip.finish()
        .map_err(|e| crate::error::VeloceError::Internal(format!("ZIP finish error: {e}")))?;
    let size_bytes = std::fs::metadata(&zip_path)?.len();

    Ok(DiagnosticExportResult {
        zip_path: normalize_display_path(&zip_path),
        size_bytes,
        included_files,
    })
}
