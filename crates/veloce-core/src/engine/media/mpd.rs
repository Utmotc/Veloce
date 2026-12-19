use crate::error::{VeloceError, VeloceResult};
use crate::types::MediaTrack;
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;
use std::collections::HashMap;
use url::Url;

#[derive(Debug, Clone)]
pub struct DashRepresentationInfo {
    pub track: MediaTrack,
    pub init_url: Option<String>,
    pub segment_urls: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct DashManifest {
    pub is_live: bool,
    pub duration_seconds: Option<f64>,
    pub representations: Vec<DashRepresentationInfo>,
}

pub fn is_dash_url_or_mime(url: &str, content_type: Option<&str>) -> bool {
    if let Some(ct) = content_type {
        let lower = ct.to_ascii_lowercase();
        if lower.contains("dash+xml") {
            return true;
        }
    }
    let path = Url::parse(url)
        .ok()
        .map(|u| u.path().to_ascii_lowercase())
        .unwrap_or_else(|| url.to_ascii_lowercase());
    path.ends_with(".mpd")
}

#[derive(Debug, Clone, Default)]
struct SegmentTemplate {
    media: Option<String>,
    initialization: Option<String>,
    timescale: u64,
    duration: u64,
    start_number: u64,
    timeline: Vec<(Option<u64>, u64, u64)>, // (t, d, r)
}

#[derive(Debug, Clone, Default)]
struct SegmentList {
    init_url: Option<String>,
    media_urls: Vec<String>,
}

pub fn parse_mpd(xml: &str, base_url: &str) -> VeloceResult<DashManifest> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut is_live = false;
    let mut duration_seconds: Option<f64> = None;

    let mut mpd_base: Option<String> = None;
    let mut period_base: Option<String> = None;
    let mut adapt_base: Option<String> = None;
    let mut rep_base: Option<String> = None;

    let mut in_period = false;
    let mut in_adapt = false;
    let mut in_rep = false;
    let mut in_base_url = false;
    let mut in_seg_template = false;
    let mut in_seg_list = false;

    let mut adapt_kind = "video".to_string();
    let mut adapt_lang: Option<String> = None;
    let mut adapt_mime: Option<String> = None;
    let mut adapt_template: Option<SegmentTemplate> = None;
    let mut adapt_list: Option<SegmentList> = None;

    let mut cur_rep_id = String::new();
    let mut cur_rep_bw: Option<u64> = None;
    let mut cur_rep_w: Option<u32> = None;
    let mut cur_rep_h: Option<u32> = None;
    let mut cur_rep_codecs: Option<String> = None;
    let mut cur_rep_fps: Option<String> = None;
    let mut cur_rep_mime: Option<String> = None;
    let mut rep_template: Option<SegmentTemplate> = None;
    let mut rep_list: Option<SegmentList> = None;

    let mut representations = Vec::new();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = read_attrs(e);
                match name.as_str() {
                    "MPD" => {
                        is_live = attrs
                            .get("type")
                            .is_some_and(|t| t.eq_ignore_ascii_case("dynamic"));
                        duration_seconds = attrs
                            .get("mediaPresentationDuration")
                            .and_then(|s| parse_iso_duration(s));
                    }
                    "Period" => {
                        in_period = true;
                        period_base = None;
                    }
                    "AdaptationSet" => {
                        in_adapt = true;
                        adapt_base = None;
                        adapt_template = None;
                        adapt_list = None;
                        adapt_lang = attrs.get("lang").cloned();
                        adapt_mime = attrs.get("mimeType").cloned();
                        let ct = attrs
                            .get("contentType")
                            .or_else(|| attrs.get("mimeType"))
                            .map(|s| s.to_ascii_lowercase())
                            .unwrap_or_default();
                        adapt_kind = if ct.contains("audio") {
                            "audio".to_string()
                        } else {
                            "video".to_string()
                        };
                    }
                    "Representation" => {
                        in_rep = true;
                        rep_base = None;
                        rep_template = None;
                        rep_list = None;
                        cur_rep_id = attrs
                            .get("id")
                            .cloned()
                            .unwrap_or_else(|| format!("rep-{}", representations.len()));
                        cur_rep_bw = attrs.get("bandwidth").and_then(|v| v.parse().ok());
                        cur_rep_w = attrs.get("width").and_then(|v| v.parse().ok());
                        cur_rep_h = attrs.get("height").and_then(|v| v.parse().ok());
                        cur_rep_codecs = attrs.get("codecs").cloned();
                        cur_rep_fps = attrs.get("frameRate").cloned();
                        cur_rep_mime = attrs.get("mimeType").cloned().or_else(|| adapt_mime.clone());
                    }
                    "BaseURL" => {
                        in_base_url = true;
                    }
                    "SegmentTemplate" => {
                        in_seg_template = true;
                        let st = parse_seg_template(&attrs);
                        if in_rep {
                            rep_template = Some(st);
                        } else if in_adapt {
                            adapt_template = Some(st);
                        }
                    }
                    "SegmentList" => {
                        in_seg_list = true;
                        if in_rep {
                            rep_list = Some(SegmentList::default());
                        } else if in_adapt {
                            adapt_list = Some(SegmentList::default());
                        }
                    }
                    "S" if in_seg_template => {
                        let t = attrs.get("t").and_then(|v| v.parse().ok());
                        let d = attrs.get("d").and_then(|v| v.parse().ok()).unwrap_or(0);
                        let r = attrs.get("r").and_then(|v| v.parse().ok()).unwrap_or(0);
                        if let Some(st) = if in_rep {
                            rep_template.as_mut()
                        } else {
                            adapt_template.as_mut()
                        } {
                            st.timeline.push((t, d, r));
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let attrs = read_attrs(e);
                match name.as_str() {
                    "SegmentTemplate" => {
                        let st = parse_seg_template(&attrs);
                        if in_rep {
                            rep_template = Some(st);
                        } else if in_adapt {
                            adapt_template = Some(st);
                        }
                    }
                    "S" if in_seg_template => {
                        let t = attrs.get("t").and_then(|v| v.parse().ok());
                        let d = attrs.get("d").and_then(|v| v.parse().ok()).unwrap_or(0);
                        let r = attrs.get("r").and_then(|v| v.parse().ok()).unwrap_or(0);
                        if let Some(st) = if in_rep {
                            rep_template.as_mut()
                        } else {
                            adapt_template.as_mut()
                        } {
                            st.timeline.push((t, d, r));
                        }
                    }
                    "Initialization" if in_seg_list => {
                        if let Some(src) = attrs.get("sourceURL") {
                            let target = if in_rep {
                                rep_list.as_mut()
                            } else {
                                adapt_list.as_mut()
                            };
                            if let Some(sl) = target {
                                sl.init_url = Some(src.clone());
                            }
                        }
                    }
                    "SegmentURL" if in_seg_list => {
                        if let Some(media) = attrs.get("media") {
                            let target = if in_rep {
                                rep_list.as_mut()
                            } else {
                                adapt_list.as_mut()
                            };
                            if let Some(sl) = target {
                                sl.media_urls.push(media.clone());
                            }
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref e)) if in_base_url => {
                let text = e.unescape().unwrap_or_default().trim().to_string();
                if !text.is_empty() {
                    if in_rep {
                        rep_base = Some(text);
                    } else if in_adapt {
                        adapt_base = Some(text);
                    } else if in_period {
                        period_base = Some(text);
                    } else {
                        mpd_base = Some(text);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let name = String::from_utf8_lossy(e.name().as_ref()).to_string();
                match name.as_str() {
                    "BaseURL" => in_base_url = false,
                    "SegmentTemplate" => in_seg_template = false,
                    "SegmentList" => in_seg_list = false,
                    "Representation" => {
                        in_rep = false;
                        let effective_base = chain_base_url(
                            base_url,
                            &[
                                mpd_base.as_deref(),
                                period_base.as_deref(),
                                adapt_base.as_deref(),
                                rep_base.as_deref(),
                            ],
                        );
                        let eff_template = rep_template.clone().or_else(|| adapt_template.clone());
                        let eff_list = rep_list.clone().or_else(|| adapt_list.clone());
                        let (init_url, segment_urls) = build_dash_segments(
                            &effective_base,
                            eff_template.as_ref(),
                            eff_list.as_ref(),
                            &cur_rep_id,
                            cur_rep_bw.unwrap_or(0),
                            duration_seconds,
                        );
                        let label = if adapt_kind == "audio" {
                            let lang = adapt_lang.as_deref().unwrap_or("默认");
                            let bw = cur_rep_bw
                                .map(|b| format!(" · {} kbps", b / 1000))
                                .unwrap_or_default();
                            format!("音频 · {lang}{bw}")
                        } else {
                            match (cur_rep_w, cur_rep_h, cur_rep_bw) {
                                (Some(w), Some(h), Some(bw)) => {
                                    format!("{w}x{h} · {:.2} Mbps", bw as f64 / 1_000_000.0)
                                }
                                (Some(w), Some(h), None) => format!("{w}x{h}"),
                                (_, _, Some(bw)) => format!("{:.2} Mbps", bw as f64 / 1_000_000.0),
                                _ => format!("视频轨道 {}", cur_rep_id),
                            }
                        };
                        let track_url = format!("{base_url}#veloce_rep={cur_rep_id}");
                        representations.push(DashRepresentationInfo {
                            track: MediaTrack {
                                id: cur_rep_id.clone(),
                                kind: adapt_kind.clone(),
                                url: track_url,
                                label,
                                bandwidth: cur_rep_bw,
                                width: cur_rep_w,
                                height: cur_rep_h,
                                codecs: cur_rep_codecs.clone(),
                                language: adapt_lang.clone(),
                                frame_rate: cur_rep_fps.clone(),
                                mime_type: cur_rep_mime.clone(),
                            },
                            init_url,
                            segment_urls,
                        });
                    }
                    "AdaptationSet" => in_adapt = false,
                    "Period" => in_period = false,
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(VeloceError::InvalidInput(format!("解析 DASH MPD 失败: {e}")));
            }
            _ => {}
        }
        buf.clear();
    }

    representations.sort_by(|a, b| {
        if a.track.kind == b.track.kind {
            b.track
                .bandwidth
                .unwrap_or(0)
                .cmp(&a.track.bandwidth.unwrap_or(0))
        } else if a.track.kind == "audio" {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Less
        }
    });

    Ok(DashManifest {
        is_live,
        duration_seconds,
        representations,
    })
}

fn read_attrs(e: &BytesStart<'_>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref()).to_string();
        let val = attr
            .unescape_value()
            .map(std::borrow::Cow::into_owned)
            .unwrap_or_default();
        map.insert(key, val);
    }
    map
}

fn parse_seg_template(attrs: &HashMap<String, String>) -> SegmentTemplate {
    SegmentTemplate {
        media: attrs.get("media").cloned(),
        initialization: attrs.get("initialization").cloned(),
        timescale: attrs
            .get("timescale")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1)
            .max(1),
        duration: attrs.get("duration").and_then(|v| v.parse().ok()).unwrap_or(0),
        start_number: attrs
            .get("startNumber")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1),
        timeline: Vec::new(),
    }
}

fn chain_base_url(root: &str, parts: &[Option<&str>]) -> String {
    let mut current = Url::parse(root).ok();
    for part in parts.iter().flatten() {
        if part.starts_with("http://") || part.starts_with("https://") {
            current = Url::parse(part).ok();
        } else if let Some(base) = current.as_ref() {
            if let Ok(joined) = base.join(part) {
                current = Some(joined);
            }
        }
    }
    current.map_or_else(|| root.to_string(), |u| u.to_string())
}

fn resolve_against(base: &str, rel: &str) -> String {
    if rel.starts_with("http://") || rel.starts_with("https://") {
        return rel.to_string();
    }
    Url::parse(base)
        .ok()
        .and_then(|b| b.join(rel).ok())
        .map_or_else(|| rel.to_string(), |u| u.to_string())
}

fn expand_template(tpl: &str, rep_id: &str, bandwidth: u64, number: u64, time: u64) -> String {
    tpl.replace("$RepresentationID$", rep_id)
        .replace("$Bandwidth$", &bandwidth.to_string())
        .replace("$Number$", &number.to_string())
        .replace("$Time$", &time.to_string())
}

fn build_dash_segments(
    effective_base: &str,
    template: Option<&SegmentTemplate>,
    list: Option<&SegmentList>,
    rep_id: &str,
    bandwidth: u64,
    duration_seconds: Option<f64>,
) -> (Option<String>, Vec<String>) {
    if let Some(st) = template {
        let init_url = st.initialization.as_ref().map(|tpl| {
            resolve_against(
                effective_base,
                &expand_template(tpl, rep_id, bandwidth, st.start_number, 0),
            )
        });
        let mut urls = Vec::new();
        if let Some(media_tpl) = st.media.as_deref() {
            if !st.timeline.is_empty() {
                let mut cur_time = 0u64;
                let mut num = st.start_number;
                for (t_opt, d, r) in &st.timeline {
                    if let Some(t) = t_opt {
                        cur_time = *t;
                    }
                    let count = r.saturating_add(1).min(10_000);
                    for _ in 0..count {
                        let expanded = expand_template(media_tpl, rep_id, bandwidth, num, cur_time);
                        urls.push(resolve_against(effective_base, &expanded));
                        cur_time = cur_time.saturating_add(*d);
                        num = num.saturating_add(1);
                    }
                }
            } else if st.duration > 0 {
                if let Some(total_dur) = duration_seconds {
                    let seg_sec = st.duration as f64 / st.timescale as f64;
                    if seg_sec > 0.0 {
                        let count = ((total_dur / seg_sec).ceil() as u64).clamp(1, 20_000);
                        for i in 0..count {
                            let num = st.start_number + i;
                            let time = i * st.duration;
                            let expanded =
                                expand_template(media_tpl, rep_id, bandwidth, num, time);
                            urls.push(resolve_against(effective_base, &expanded));
                        }
                    }
                }
            }
        }
        return (init_url, urls);
    }

    if let Some(sl) = list {
        let init_url = sl
            .init_url
            .as_ref()
            .map(|u| resolve_against(effective_base, u));
        let media_urls = sl
            .media_urls
            .iter()
            .map(|u| resolve_against(effective_base, u))
            .collect();
        return (init_url, media_urls);
    }

    (None, vec![effective_base.to_string()])
}

fn parse_iso_duration(s: &str) -> Option<f64> {
    let s = s.trim();
    let rest = s.strip_prefix("PT").or_else(|| s.strip_prefix('P'))?;
    let mut total = 0.0f64;
    let mut num = String::new();
    for ch in rest.chars() {
        if ch.is_ascii_digit() || ch == '.' {
            num.push(ch);
        } else {
            let v: f64 = num.parse().unwrap_or(0.0);
            num.clear();
            match ch {
                'D' => total += v * 86_400.0,
                'H' => total += v * 3_600.0,
                'M' => total += v * 60.0,
                'S' => total += v,
                _ => {}
            }
        }
    }
    if total > 0.0 {
        Some(total)
    } else {
        None
    }
}
