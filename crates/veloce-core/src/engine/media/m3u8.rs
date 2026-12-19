use crate::error::{VeloceError, VeloceResult};
use crate::types::MediaTrack;
use aes::Aes128;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, KeyIvInit};
use std::collections::HashMap;
use url::Url;

type Aes128CbcDec = cbc::Decryptor<Aes128>;

#[derive(Debug, Clone)]
pub struct HlsKeyInfo {
    pub method: String,
    pub uri: String,
    pub iv: Option<[u8; 16]>,
}

#[derive(Debug, Clone)]
pub struct HlsSegment {
    pub sequence: u64,
    pub url: String,
    pub duration: f64,
    pub key: Option<HlsKeyInfo>,
    pub init_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct HlsMediaPlaylist {
    pub target_duration: f64,
    pub media_sequence: u64,
    pub is_live: bool,
    pub total_duration: f64,
    pub encrypted: bool,
    pub segments: Vec<HlsSegment>,
}

#[derive(Debug, Clone)]
pub struct HlsMasterPlaylist {
    pub tracks: Vec<MediaTrack>,
}

pub fn is_hls_url_or_mime(url: &str, content_type: Option<&str>) -> bool {
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("mpegurl") || lower.contains("vnd.apple.mpegurl") {
            return true;
        }
    }
    let path = Url::parse(url)
        .ok()
        .map(|u| u.path().to_ascii_lowercase())
        .unwrap_or_else(|| url.to_ascii_lowercase());
    path.ends_with(".m3u8") || path.ends_with(".m3u")
}

pub fn is_master_playlist(text: &str) -> bool {
    text.contains("#EXT-X-STREAM-INF")
}

pub fn parse_master_playlist(text: &str, base_url: &str) -> VeloceResult<HlsMasterPlaylist> {
    let base = Url::parse(base_url).ok();
    let mut tracks = Vec::new();
    let mut pending_stream_attrs: Option<HashMap<String, String>> = None;
    let mut idx = 0usize;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA:") {
            let attrs = parse_attr_list(rest);
            if attrs.get("TYPE").is_some_and(|t| t.eq_ignore_ascii_case("AUDIO")) {
                if let Some(uri) = attrs.get("URI") {
                    let resolved = resolve_url(base.as_ref(), uri);
                    let lang = attrs.get("LANGUAGE").cloned();
                    let name = attrs
                        .get("NAME")
                        .cloned()
                        .or_else(|| lang.clone())
                        .unwrap_or_else(|| format!("音轨 {}", idx + 1));
                    tracks.push(MediaTrack {
                        id: format!("audio-{idx}"),
                        kind: "audio".to_string(),
                        url: resolved,
                        label: format!("音频 · {name}"),
                        bandwidth: None,
                        width: None,
                        height: None,
                        codecs: None,
                        language: lang,
                        frame_rate: None,
                        mime_type: None,
                    });
                    idx += 1;
                }
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            pending_stream_attrs = Some(parse_attr_list(rest));
            continue;
        }
        if line.starts_with('#') {
            continue;
        }
        if let Some(attrs) = pending_stream_attrs.take() {
            let resolved = resolve_url(base.as_ref(), line);
            let bandwidth = attrs.get("BANDWIDTH").and_then(|v| v.parse::<u64>().ok());
            let (width, height) = attrs
                .get("RESOLUTION")
                .and_then(|r| {
                    let mut p = r.split(['x', 'X']);
                    Some((p.next()?.parse::<u32>().ok()?, p.next()?.parse::<u32>().ok()?))
                })
                .map_or((None, None), |(w, h)| (Some(w), Some(h)));
            let codecs = attrs.get("CODECS").cloned();
            let frame_rate = attrs.get("FRAME-RATE").cloned();
            let label = match (width, height, bandwidth) {
                (Some(w), Some(h), Some(bw)) => {
                    format!("{w}x{h} · {:.2} Mbps", bw as f64 / 1_000_000.0)
                }
                (Some(w), Some(h), None) => format!("{w}x{h}"),
                (_, _, Some(bw)) => format!("{:.2} Mbps", bw as f64 / 1_000_000.0),
                _ => format!("画质 {}", idx + 1),
            };
            tracks.push(MediaTrack {
                id: format!("video-{idx}"),
                kind: "combined".to_string(),
                url: resolved,
                label,
                bandwidth,
                width,
                height,
                codecs,
                language: None,
                frame_rate,
                mime_type: Some("application/vnd.apple.mpegurl".to_string()),
            });
            idx += 1;
        }
    }

    tracks.sort_by(|a, b| {
        if a.kind == b.kind {
            b.bandwidth.unwrap_or(0).cmp(&a.bandwidth.unwrap_or(0))
        } else if a.kind == "audio" {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Less
        }
    });

    Ok(HlsMasterPlaylist { tracks })
}

pub fn parse_media_playlist(text: &str, base_url: &str) -> VeloceResult<HlsMediaPlaylist> {
    let base = Url::parse(base_url).ok();
    let mut target_duration = 6.0f64;
    let mut media_sequence = 0u64;
    let mut has_endlist = false;
    let mut current_key: Option<HlsKeyInfo> = None;
    let mut current_init: Option<String> = None;
    let mut encrypted = false;
    let mut pending_duration = 0.0f64;
    let mut total_duration = 0.0f64;
    let mut segments = Vec::new();
    let mut seq = 0u64;

    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-TARGETDURATION:") {
            if let Ok(v) = rest.trim().parse::<f64>() {
                target_duration = v.max(1.0);
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MEDIA-SEQUENCE:") {
            if let Ok(v) = rest.trim().parse::<u64>() {
                media_sequence = v;
                seq = v;
            }
            continue;
        }
        if line == "#EXT-X-ENDLIST" {
            has_endlist = true;
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            let attrs = parse_attr_list(rest);
            if let Some(uri) = attrs.get("URI") {
                current_init = Some(resolve_url(base.as_ref(), uri));
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-KEY:") {
            let attrs = parse_attr_list(rest);
            let method = attrs
                .get("METHOD")
                .cloned()
                .unwrap_or_else(|| "NONE".to_string())
                .to_ascii_uppercase();
            if method == "NONE" {
                current_key = None;
            } else if method == "AES-128" {
                encrypted = true;
                if let Some(uri) = attrs.get("URI") {
                    let iv = attrs.get("IV").and_then(|s| parse_hex_iv(s));
                    current_key = Some(HlsKeyInfo {
                        method,
                        uri: resolve_url(base.as_ref(), uri),
                        iv,
                    });
                }
            } else {
                return Err(VeloceError::InvalidInput(format!(
                    "不支持的 HLS 加密方式: {method}（仅支持无加密或 AES-128）"
                )));
            }
            continue;
        }
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let dur_part = rest.split(',').next().unwrap_or("0").trim();
            pending_duration = dur_part.parse::<f64>().unwrap_or(target_duration);
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        let url = resolve_url(base.as_ref(), line);
        let dur = if pending_duration > 0.0 {
            pending_duration
        } else {
            target_duration
        };
        pending_duration = 0.0;
        total_duration += dur;

        segments.push(HlsSegment {
            sequence: seq,
            url,
            duration: dur,
            key: current_key.clone(),
            init_url: current_init.clone(),
        });
        seq = seq.saturating_add(1);
    }

    Ok(HlsMediaPlaylist {
        target_duration,
        media_sequence,
        is_live: !has_endlist,
        total_duration,
        encrypted,
        segments,
    })
}

pub fn sequence_to_iv(sequence: u64) -> [u8; 16] {
    let mut iv = [0u8; 16];
    iv[8..16].copy_from_slice(&sequence.to_be_bytes());
    iv
}

pub fn decrypt_aes128_cbc(data: &[u8], key: &[u8; 16], iv: &[u8; 16]) -> VeloceResult<Vec<u8>> {
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return Err(VeloceError::Internal("AES-128-CBC 密文长度不是 16 的倍数".into()));
    }
    let mut buf = data.to_vec();
    let dec = Aes128CbcDec::new(key.into(), iv.into());
    let plain = dec
        .decrypt_padded_mut::<Pkcs7>(&mut buf)
        .map_err(|_| VeloceError::Internal("AES-128-CBC 解密或 PKCS7 去填充失败".into()))?;
    Ok(plain.to_vec())
}

fn parse_attr_list(input: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b',') {
            i += 1;
        }
        let key_start = i;
        while i < bytes.len() && bytes[i] != b'=' {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let key = input[key_start..i].trim().to_ascii_uppercase();
        i += 1; // skip '='
        let val = if i < bytes.len() && bytes[i] == b'"' {
            i += 1;
            let v_start = i;
            while i < bytes.len() && bytes[i] != b'"' {
                i += 1;
            }
            let s = input[v_start..i].to_string();
            if i < bytes.len() {
                i += 1;
            }
            s
        } else {
            let v_start = i;
            while i < bytes.len() && bytes[i] != b',' {
                i += 1;
            }
            input[v_start..i].trim().to_string()
        };
        if !key.is_empty() {
            map.insert(key, val);
        }
    }
    map
}

fn parse_hex_iv(raw: &str) -> Option<[u8; 16]> {
    let s = raw
        .trim()
        .strip_prefix("0x")
        .or_else(|| raw.trim().strip_prefix("0X"))
        .unwrap_or(raw.trim());
    let padded = if s.len() < 32 {
        format!("{s:0>32}")
    } else {
        s.to_string()
    };
    let bytes = hex::decode(padded).ok()?;
    if bytes.len() != 16 {
        return None;
    }
    let mut iv = [0u8; 16];
    iv.copy_from_slice(&bytes);
    Some(iv)
}

fn resolve_url(base: Option<&Url>, raw: &str) -> String {
    if raw.starts_with("http://") || raw.starts_with("https://") {
        return raw.to_string();
    }
    if let Some(b) = base {
        if let Ok(joined) = b.join(raw) {
            return joined.to_string();
        }
    }
    raw.to_string()
}
