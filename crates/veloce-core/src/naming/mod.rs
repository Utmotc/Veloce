use crate::error::{VeloceError, VeloceResult};
use crate::types::{CategoryRule, DirectoryMode};
use base64::Engine as _;
use percent_encoding::percent_decode_str;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use url::Url;

const MAX_FILENAME_BYTES: usize = 200;

const WINDOWS_RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Sanitize a candidate filename into a single safe basename.
/// Rejects path traversal components, strips control characters and illegal OS characters,
/// and protects Windows reserved device names.
pub fn sanitize_filename(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // Take only the last path segment if a remote header erroneously included directories
    let candidate = trimmed
        .rsplit(['/', '\\'])
        .find(|seg| !seg.is_empty() && *seg != "." && *seg != "..")?;

    let mut clean = String::with_capacity(candidate.len());
    for ch in candidate.chars() {
        if ch.is_control() {
            continue;
        }
        match ch {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => clean.push('_'),
            _ => clean.push(ch),
        }
    }

    let clean = clean.trim().trim_end_matches(['.', ' ']).to_string();
    if clean.is_empty() || clean == "." || clean == ".." {
        return None;
    }

    // Guard Windows reserved device names (e.g. "CON" or "CON.txt")
    let stem_upper = clean
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    let mut final_name = if WINDOWS_RESERVED.contains(&stem_upper.as_str()) {
        format!("_{clean}")
    } else {
        clean
    };

    // Clamp overly long filenames while preserving extension
    if final_name.len() > MAX_FILENAME_BYTES {
        let (stem, ext) = split_stem_ext(&final_name);
        let max_stem = MAX_FILENAME_BYTES.saturating_sub(ext.len() + 1).max(16);
        let truncated: String = stem.chars().take(max_stem).collect();
        final_name = if ext.is_empty() {
            truncated
        } else {
            format!("{truncated}.{ext}")
        };
    }

    Some(final_name)
}

/// Strictly validate a user-entered explicit basename (rejects path separators & traversal).
pub fn validate_explicit_basename(raw: &str) -> VeloceResult<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(VeloceError::InvalidFilename("Filename cannot be empty".into()));
    }
    if trimmed.contains('/') || trimmed.contains('\\') || trimmed == "." || trimmed == ".." {
        return Err(VeloceError::InvalidFilename(
            "Filename must be a single name without path separators".into(),
        ));
    }
    sanitize_filename(trimmed).ok_or_else(|| {
        VeloceError::InvalidFilename(format!("Filename '{trimmed}' is not valid"))
    })
}

/// Parse RFC 5987 `filename*`, RFC 2047 encoded words, and legacy `filename=` from Content-Disposition.
pub fn parse_content_disposition(header: &str) -> Option<String> {
    // 1. Priority: RFC 5987 extended parameter filename*=charset'lang'percent-encoded
    static RE_EXT: OnceLock<Regex> = OnceLock::new();
    let re_ext = RE_EXT.get_or_init(|| {
        Regex::new(r#"(?i)filename\*\s*=\s*(?:"([^"]+)"|([^;\r\n]+))"#)
            .unwrap_or_else(|_| unreachable!())
    });

    if let Some(caps) = re_ext.captures(header) {
        let raw_val = caps
            .get(1)
            .or_else(|| caps.get(2))
            .map(|m| m.as_str().trim())
            .unwrap_or("");
        if let Some(decoded) = decode_rfc5987(raw_val) {
            if let Some(safe) = sanitize_filename(&decoded) {
                return Some(safe);
            }
        }
    }

    // 2. Standard filename="..." or filename=...
    static RE_STD: OnceLock<Regex> = OnceLock::new();
    let re_std = RE_STD.get_or_init(|| {
        Regex::new(r#"(?i)(?:^|[;\s])filename\s*=\s*(?:"((?:[^"\\]|\\.)*)"|([^;\r\n]+))"#)
            .unwrap_or_else(|_| unreachable!())
    });

    if let Some(caps) = re_std.captures(header) {
        let raw_val = if let Some(quoted) = caps.get(1) {
            quoted.as_str().replace("\\\"", "\"").replace("\\\\", "\\")
        } else if let Some(plain) = caps.get(2) {
            plain.as_str().trim().to_string()
        } else {
            String::new()
        };

        if !raw_val.is_empty() {
            let decoded = decode_rfc2047_or_percent(&raw_val);
            if let Some(safe) = sanitize_filename(&decoded) {
                return Some(safe);
            }
        }
    }

    None
}

fn decode_rfc5987(val: &str) -> Option<String> {
    let mut parts = val.splitn(3, '\'');
    let charset = parts.next()?.trim();
    let _lang = parts.next()?;
    let encoded = parts.next()?.trim();

    let raw_bytes: Vec<u8> = percent_decode_str(encoded).collect();
    decode_bytes_with_charset(&raw_bytes, charset)
}

fn decode_rfc2047_or_percent(val: &str) -> String {
    static RE_2047: OnceLock<Regex> = OnceLock::new();
    let re = RE_2047.get_or_init(|| {
        Regex::new(r"(?i)=\?([^?]+)\?([BQ])\?([^?]+)\?=").unwrap_or_else(|_| unreachable!())
    });

    if re.is_match(val) {
        let replaced = re.replace_all(val, |caps: &regex::Captures<'_>| {
            let charset = caps.get(1).map(|m| m.as_str()).unwrap_or("utf-8");
            let enc = caps
                .get(2)
                .map(|m| m.as_str().to_ascii_uppercase())
                .unwrap_or_default();
            let payload = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let bytes_opt = if enc == "B" {
                base64::engine::general_purpose::STANDARD
                    .decode(payload)
                    .ok()
            } else {
                Some(decode_q_encoding(payload))
            };
            bytes_opt
                .and_then(|b| decode_bytes_with_charset(&b, charset))
                .unwrap_or_else(|| payload.to_string())
        });
        return replaced.into_owned();
    }

    // Single-pass percent decode if valid UTF-8, otherwise try GBK/Latin1 bytes
    let raw_bytes: Vec<u8> = percent_decode_str(val).collect();
    if let Ok(s) = String::from_utf8(raw_bytes.clone()) {
        s
    } else {
        decode_bytes_with_charset(&raw_bytes, "gbk").unwrap_or_else(|| val.to_string())
    }
}

fn decode_q_encoding(input: &str) -> Vec<u8> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'_' {
            out.push(b' ');
            i += 1;
        } else if bytes[i] == b'=' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex_str, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out
}

fn decode_bytes_with_charset(bytes: &[u8], charset: &str) -> Option<String> {
    if charset.eq_ignore_ascii_case("utf-8") || charset.eq_ignore_ascii_case("utf8") {
        return Some(String::from_utf8_lossy(bytes).into_owned());
    }
    if let Some(enc) = encoding_rs::Encoding::for_label(charset.as_bytes()) {
        let (cow, _, _) = enc.decode(bytes);
        return Some(cow.into_owned());
    }
    Some(String::from_utf8_lossy(bytes).into_owned())
}

/// Extract a best-effort filename from a URL query string (`rscd` / `response-content-disposition`
/// / `attname` / `filename` / `file`) or fall back to the decoded last path segment.
pub fn filename_from_url(raw_url: &str) -> Option<String> {
    let parsed = Url::parse(raw_url).ok()?;
    let mut fallback_param: Option<String> = None;
    for (k, v) in parsed.query_pairs() {
        let key = k.to_ascii_lowercase();
        let val = v.trim();
        if val.is_empty() {
            continue;
        }
        if key == "rscd" || key == "response-content-disposition" {
            if let Some(name) = parse_content_disposition(val) {
                if !is_opaque_filename(&name) {
                    return Some(name);
                }
            }
        } else if fallback_param.is_none()
            && matches!(key.as_str(), "attname" | "filename" | "file")
        {
            if let Some(name) = sanitize_filename(val) {
                if !is_opaque_filename(&name) {
                    fallback_param = Some(name);
                }
            }
        }
    }
    if fallback_param.is_some() {
        return fallback_param;
    }

    let segment = parsed.path_segments()?.rfind(|s| !s.is_empty())?;
    let raw_bytes: Vec<u8> = percent_decode_str(segment).collect();
    let decoded = String::from_utf8(raw_bytes.clone())
        .or_else(|_| decode_bytes_with_charset(&raw_bytes, "gbk").ok_or(()))
        .unwrap_or_else(|_| segment.to_string());
    sanitize_filename(&decoded)
}

/// Detect empty, placeholder `"download"`, or bare numeric/UUID/long-hex IDs without an extension.
pub fn is_opaque_filename(name: &str) -> bool {
    let s = name.trim();
    if s.is_empty() || s.eq_ignore_ascii_case("download") {
        return true;
    }
    if s.contains('.') {
        return false;
    }
    let is_digits = s.bytes().all(|b| b.is_ascii_digit());
    let is_uuid = s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
    let is_long_hex = s.len() >= 24 && s.bytes().all(|b| b.is_ascii_hexdigit());
    is_digits || is_uuid || is_long_hex
}

/// Five-level safe filename resolution chain:
/// 1. Explicit user override
/// 2. Browser extension hint
/// 3. Content-Disposition header
/// 4. Suggested hint or final URL basename
/// 5. Fallback default name + MIME extension inference
pub fn resolve_filename(
    explicit: Option<&str>,
    browser_hint: Option<&str>,
    content_disposition: Option<&str>,
    final_url: &str,
    content_type: Option<&str>,
) -> String {
    if let Some(name) = explicit.and_then(sanitize_filename) {
        return name;
    }
    if let Some(name) = browser_hint.and_then(sanitize_filename) {
        return name;
    }
    if let Some(cd) = content_disposition.and_then(parse_content_disposition) {
        return cd;
    }
    if let Some(mut from_url) = filename_from_url(final_url) {
        // Append inferred extension if URL basename has none and MIME is meaningful
        let (_, ext) = split_stem_ext(&from_url);
        if ext.is_empty() {
            if let Some(inferred) = infer_extension_from_mime(content_type) {
                from_url.push('.');
                from_url.push_str(inferred);
            }
        }
        return from_url;
    }

    let mut fallback = "download".to_string();
    if let Some(inferred) = infer_extension_from_mime(content_type) {
        fallback.push('.');
        fallback.push_str(inferred);
    }
    fallback
}

fn infer_extension_from_mime(content_type: Option<&str>) -> Option<&'static str> {
    let ct = content_type?.split(';').next()?.trim().to_ascii_lowercase();
    if ct == "application/octet-stream" || ct == "binary/octet-stream" || ct.is_empty() {
        return None;
    }
    match ct.as_str() {
        "text/html" => Some("html"),
        "application/json" => Some("json"),
        "application/pdf" => Some("pdf"),
        "application/zip" => Some("zip"),
        "application/gzip" | "application/x-gzip" => Some("gz"),
        "video/mp4" => Some("mp4"),
        "video/webm" => Some("webm"),
        "audio/mpeg" => Some("mp3"),
        "image/png" => Some("png"),
        "image/jpeg" => Some("jpg"),
        "image/webp" => Some("webp"),
        _ => mime_guess::get_mime_extensions_str(&ct).and_then(|exts| exts.first().copied()),
    }
}

/// Split filename into (stem, ext_without_dot). Preserves dotfiles like `.env`.
pub fn split_stem_ext(filename: &str) -> (&str, &str) {
    if let Some(pos) = filename.rfind('.') {
        if pos > 0 && pos < filename.len() - 1 {
            return (&filename[..pos], &filename[pos + 1..]);
        }
    }
    (filename, "")
}

/// Compute a non-colliding output path in `dir` (`name (1).ext`, `name (2).ext`, ...).
pub fn resolve_conflict_path(dir: &Path, filename: &str) -> PathBuf {
    let base_candidate = dir.join(filename);
    if !base_candidate.exists() && !part_path_for(&base_candidate).exists() {
        return base_candidate;
    }

    let (stem, ext) = split_stem_ext(filename);
    for idx in 1..=9999u32 {
        let candidate_name = if ext.is_empty() {
            format!("{stem} ({idx})")
        } else {
            format!("{stem} ({idx}).{ext}")
        };
        let candidate = dir.join(candidate_name);
        if !candidate.exists() && !part_path_for(&candidate).exists() {
            return candidate;
        }
    }

    let ts = chrono::Utc::now().timestamp_millis();
    let fallback = if ext.is_empty() {
        format!("{stem}_{ts}")
    } else {
        format!("{stem}_{ts}.{ext}")
    };
    dir.join(fallback)
}

pub fn part_path_for(final_path: &Path) -> PathBuf {
    let mut os = final_path.as_os_str().to_os_string();
    os.push(".vpart");
    PathBuf::from(os)
}

/// Apply batch rename template:
/// Supports `{name}`, `{ext}`, `{date}`, and counter pattern `(01+1)` or `(10-2)`.
/// If a pattern contains neither `{name}` nor a counter, appends `_1`, `_2`, ... automatically.
pub fn apply_batch_template(
    template: &str,
    index: usize,
    original_name: &str,
    date_str: &str,
) -> String {
    let trimmed = template.trim();
    if trimmed.is_empty() {
        return original_name.to_string();
    }

    let (stem, ext) = split_stem_ext(original_name);
    let has_name_var = trimmed.contains("{name}");
    let mut result = trimmed
        .replace("{name}", stem)
        .replace("{ext}", ext)
        .replace("{date}", date_str);

    static RE_COUNTER: OnceLock<Regex> = OnceLock::new();
    let re_counter = RE_COUNTER.get_or_init(|| {
        Regex::new(r"\((\d+)([+-])(\d+)\)").unwrap_or_else(|_| unreachable!())
    });

    let has_counter = re_counter.is_match(&result);
    if has_counter {
        result = re_counter
            .replace_all(&result, |caps: &regex::Captures<'_>| {
                let start_str = caps.get(1).map(|m| m.as_str()).unwrap_or("1");
                let op = caps.get(2).map(|m| m.as_str()).unwrap_or("+");
                let step_str = caps.get(3).map(|m| m.as_str()).unwrap_or("1");
                let width = start_str.len();
                let start_num: i64 = start_str.parse().unwrap_or(1);
                let step_num: i64 = step_str.parse().unwrap_or(1);
                let delta = (index as i64) * step_num;
                let value = if op == "-" {
                    (start_num - delta).max(0)
                } else {
                    start_num + delta
                };
                format!("{value:0width$}")
            })
            .into_owned();
    }

    // Decide extension & disambiguation suffix cleanly without overlapping borrows
    let (res_stem_owned, res_ext_owned) = {
        let (s, e) = split_stem_ext(&result);
        (s.to_string(), e.to_string())
    };
    let needs_suffix = !has_counter && !has_name_var;
    let suffix = index + 1;
    let needs_original_ext = !trimmed.contains("{ext}") && res_ext_owned.is_empty() && !ext.is_empty();

    let final_str = if needs_suffix {
        if needs_original_ext {
            format!("{res_stem_owned}_{suffix}.{ext}")
        } else if res_ext_owned.is_empty() {
            format!("{res_stem_owned}_{suffix}")
        } else {
            format!("{res_stem_owned}_{suffix}.{res_ext_owned}")
        }
    } else if needs_original_ext {
        format!("{result}.{ext}")
    } else {
        result
    };

    sanitize_filename(&final_str).unwrap_or_else(|| original_name.to_string())
}

/// Match filename against enabled category rules. Returns `(resolved_dir, matched_rule_name)`.
pub fn classify_directory(
    filename: &str,
    default_dir: &Path,
    rules: &[CategoryRule],
) -> (PathBuf, Option<String>) {
    let (_, ext) = split_stem_ext(filename);
    if ext.is_empty() {
        return (default_dir.to_path_buf(), None);
    }
    let ext_lower = ext.to_ascii_lowercase();

    for rule in rules {
        if !rule.enabled {
            continue;
        }
        let matched = rule
            .extensions
            .iter()
            .any(|e| e.trim().trim_start_matches('.').eq_ignore_ascii_case(&ext_lower));
        if matched {
            let target = match rule.directory_mode {
                DirectoryMode::Relative => default_dir.join(rule.target_dir.trim()),
                DirectoryMode::Absolute => PathBuf::from(rule.target_dir.trim()),
            };
            return (target, Some(rule.name.clone()));
        }
    }

    (default_dir.to_path_buf(), None)
}
