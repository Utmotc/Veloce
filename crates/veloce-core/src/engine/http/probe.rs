use crate::error::{VeloceError, VeloceResult};
use crate::naming::{classify_directory, resolve_filename};
use crate::types::{CategoryRule, ProbeResult};
use chrono::DateTime;
use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT_RANGES, CONTENT_DISPOSITION, CONTENT_LENGTH,
    CONTENT_RANGE, CONTENT_TYPE, DATE, ETAG, LAST_MODIFIED, RANGE, REFERER, USER_AGENT,
};
use std::collections::HashMap;
use std::path::Path;
use url::Url;

pub struct RawProbe {
    pub final_url: String,
    pub total_bytes: Option<u64>,
    pub resumable: bool,
    pub content_disposition: Option<String>,
    pub content_type: Option<String>,
    pub etag: Option<String>,
    pub last_modified: Option<String>,
}

/// Build request HeaderMap from user custom headers + referer + user-agent.
pub fn build_headers(
    custom: &HashMap<String, String>,
    referer: Option<&str>,
    user_agent: &str,
) -> HeaderMap {
    let mut map = HeaderMap::new();
    if let Ok(ua) = HeaderValue::from_str(user_agent) {
        map.insert(USER_AGENT, ua);
    }
    if let Some(ref_val) = referer.filter(|s| !s.trim().is_empty()) {
        if let Ok(hv) = HeaderValue::from_str(ref_val.trim()) {
            map.insert(REFERER, hv);
        }
    }
    for (k, v) in custom {
        if let (Ok(name), Ok(val)) = (
            HeaderName::from_bytes(k.trim().as_bytes()),
            HeaderValue::from_str(v.trim()),
        ) {
            map.insert(name, val);
        }
    }
    map
}

/// Perform a lightweight first-byte Range probe (`Range: bytes=0-0`).
/// Falls back cleanly to a plain GET inspection if the server rejects 206/416.
pub async fn probe_http_raw(
    client: &reqwest::Client,
    raw_url: &str,
    headers: &HeaderMap,
) -> VeloceResult<RawProbe> {
    let parsed = Url::parse(raw_url.trim())
        .map_err(|e| VeloceError::InvalidUrl(format!("{raw_url}: {e}")))?;
    if parsed.scheme() != "http" && parsed.scheme() != "https" {
        return Err(VeloceError::InvalidUrl(format!(
            "Unsupported scheme '{}'; expected http or https",
            parsed.scheme()
        )));
    }

    let mut req_headers = headers.clone();
    req_headers.insert(RANGE, HeaderValue::from_static("bytes=0-0"));

    let resp = client.get(parsed.clone()).headers(req_headers).send().await?;
    let status = resp.status();

    // Some servers return 416 for 0-byte files or reject Range headers with 400/405/501
    if status.as_u16() == 416 || status.as_u16() == 400 || status.as_u16() == 501 {
        let fallback = client.get(parsed).headers(headers.clone()).send().await?;
        let fb_status = fallback.status();
        if !fb_status.is_success() {
            return Err(VeloceError::HttpStatus {
                status: fb_status.as_u16(),
                message: fb_status.canonical_reason().unwrap_or("HTTP error").into(),
            });
        }
        return Ok(extract_probe_from_response(&fallback, false));
    }

    if !status.is_success() {
        return Err(VeloceError::HttpStatus {
            status: status.as_u16(),
            message: status.canonical_reason().unwrap_or("HTTP error").into(),
        });
    }

    let is_partial = status.as_u16() == 206;
    Ok(extract_probe_from_response(&resp, is_partial))
}

fn extract_probe_from_response(resp: &reqwest::Response, is_partial: bool) -> RawProbe {
    let headers = resp.headers();
    let final_url = resp.url().to_string();

    let mut total_bytes: Option<u64> = None;
    let mut resumable = is_partial;

    if is_partial {
        if let Some(cr) = headers.get(CONTENT_RANGE).and_then(|v| v.to_str().ok()) {
            // Format: "bytes 0-0/123456" or "bytes 0-0/*"
            if let Some((_, total_part)) = cr.rsplit_once('/') {
                if let Ok(total) = total_part.trim().parse::<u64>() {
                    total_bytes = Some(total);
                }
            }
        }
    } else {
        if let Some(cl) = headers.get(CONTENT_LENGTH).and_then(|v| v.to_str().ok()) {
            if let Ok(len) = cl.trim().parse::<u64>() {
                total_bytes = Some(len);
            }
        }
        if let Some(ar) = headers.get(ACCEPT_RANGES).and_then(|v| v.to_str().ok()) {
            if ar.to_ascii_lowercase().contains("bytes") {
                resumable = true;
            }
        }
    }

    let content_disposition = headers
        .get(CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);

    let content_type = headers
        .get(CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);

    // Only keep strong ETag (weak ETags start with W/)
    let etag = headers
        .get(ETAG)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && !s.starts_with("W/") && !s.starts_with("w/"));

    // Accept Last-Modified as resume validator if at least 60s older than server Date (or if Date absent)
    let raw_lm = headers
        .get(LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());
    let server_date = headers
        .get(DATE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| DateTime::parse_from_rfc2822(s).ok());
    let last_modified = raw_lm.filter(|lm| {
        if let (Some(lm_dt), Some(srv_dt)) = (DateTime::parse_from_rfc2822(lm).ok(), server_date) {
            srv_dt.signed_duration_since(lm_dt).num_seconds() >= 60
        } else {
            true
        }
    });

    RawProbe {
        final_url,
        total_bytes,
        resumable: resumable && total_bytes.unwrap_or(0) > 0,
        content_disposition,
        content_type,
        etag,
        last_modified,
    }
}

/// High-level probe returning resolved filename, size, resumability, and auto-categorized destination.
pub async fn probe_url(
    client: &reqwest::Client,
    raw_url: &str,
    headers: &HeaderMap,
    default_dir: &Path,
    rules: &[CategoryRule],
    auto_categorize: bool,
) -> VeloceResult<ProbeResult> {
    let raw = probe_http_raw(client, raw_url, headers).await?;
    let filename = resolve_filename(
        None,
        None,
        raw.content_disposition.as_deref(),
        &raw.final_url,
        raw.content_type.as_deref(),
    );

    let (suggested_path, matched_category) = if auto_categorize {
        classify_directory(&filename, default_dir, rules)
    } else {
        (default_dir.to_path_buf(), None)
    };

    Ok(ProbeResult {
        original_url: raw_url.to_string(),
        final_url: raw.final_url,
        filename,
        total_bytes: raw.total_bytes,
        resumable: raw.resumable,
        content_type: raw.content_type,
        etag: raw.etag,
        last_modified: raw.last_modified,
        suggested_dir: crate::config::normalize_display_path(&suggested_path),
        matched_category,
    })
}
