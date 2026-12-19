use crate::db::Database;
use crate::engine::http::downloader::LiveTaskMetrics;
use crate::engine::http::probe::build_headers;
use crate::engine::http::rate_limit::RateLimiter;
use crate::engine::media::ffmpeg::{detect_ffmpeg, remux_lossless};
use crate::engine::media::m3u8::{
    decrypt_aes128_cbc, is_hls_url_or_mime, is_master_playlist, parse_master_playlist,
    parse_media_playlist, sequence_to_iv, HlsKeyInfo, HlsSegment,
};
use crate::engine::media::mpd::{is_dash_url_or_mime, parse_mpd};
use crate::error::{VeloceError, VeloceResult};
use crate::naming::{resolve_conflict_path, sanitize_filename};
use crate::network::proxy::ProxyClient;
use crate::types::{
    MediaProbeResult, MediaTaskOptions, MediaTrack, TaskProtocol, TaskRecord, TaskStatus,
};
use crate::verify::compute_file_hash;
use crate::types::HashAlgorithm;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use url::Url;

const LIVE_STALE_TIMEOUT_SECS: u64 = 300; // 5 minutes without new segments

pub struct MediaDownloadContext {
    pub client: ProxyClient,
    pub db: Arc<Database>,
    pub data_dir: PathBuf,
    pub metrics: Arc<LiveTaskMetrics>,
    pub global_limiter: Arc<RateLimiter>,
    pub user_agent: String,
    pub cancel: CancellationToken,
    pub finish_token: CancellationToken,
}

pub async fn probe_media(
    client: &reqwest::Client,
    url: &str,
    headers: Option<&HashMap<String, String>>,
    referer: Option<&str>,
    user_agent: &str,
    data_dir: &Path,
) -> VeloceResult<Option<MediaProbeResult>> {
    let hint_hls = is_hls_url_or_mime(url, None);
    let hint_dash = is_dash_url_or_mime(url, None);
    if !hint_hls && !hint_dash {
        return Ok(None);
    }

    let empty = HashMap::new();
    let req_headers = build_headers(headers.unwrap_or(&empty), referer, user_agent);
    let resp = client.get(url).headers(req_headers).send().await?;
    if !resp.status().is_success() {
        return Err(VeloceError::Network(format!(
            "拉取流媒体清单失败: HTTP {}",
            resp.status()
        )));
    }
    let final_url = resp.url().to_string();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(ToString::to_string);
    let body = resp.text().await?;
    let ffmpeg_available = detect_ffmpeg(data_dir).available;

    let base_stem = Url::parse(&final_url)
        .ok()
        .and_then(|u| u.path_segments()?.next_back().map(ToString::to_string))
        .and_then(|s| sanitize_filename(&s))
        .unwrap_or_else(|| "media_stream".to_string());
    let title = base_stem
        .trim_end_matches(".m3u8")
        .trim_end_matches(".m3u")
        .trim_end_matches(".mpd")
        .to_string();

    if is_dash_url_or_mime(&final_url, content_type.as_deref()) || body.contains("<MPD") {
        let mpd = parse_mpd(&body, &final_url)?;
        let ext = "mp4";
        let tracks = mpd.representations.into_iter().map(|r| r.track).collect();
        return Ok(Some(MediaProbeResult {
            original_url: url.to_string(),
            final_url,
            protocol: TaskProtocol::Dash,
            title: title.clone(),
            suggested_filename: format!("{title}.{ext}"),
            is_live: mpd.is_live,
            duration_seconds: mpd.duration_seconds,
            segment_count: None,
            encrypted: false,
            tracks,
            ffmpeg_available,
        }));
    }

    if is_hls_url_or_mime(&final_url, content_type.as_deref()) || body.contains("#EXTM3U") {
        let ext = if ffmpeg_available { "mp4" } else { "ts" };
        if is_master_playlist(&body) {
            let master = parse_master_playlist(&body, &final_url)?;
            return Ok(Some(MediaProbeResult {
                original_url: url.to_string(),
                final_url,
                protocol: TaskProtocol::Hls,
                title: title.clone(),
                suggested_filename: format!("{title}.{ext}"),
                is_live: false,
                duration_seconds: None,
                segment_count: None,
                encrypted: false,
                tracks: master.tracks,
                ffmpeg_available,
            }));
        }

        let media = parse_media_playlist(&body, &final_url)?;
        let track = MediaTrack {
            id: "default".to_string(),
            kind: "combined".to_string(),
            url: final_url.clone(),
            label: if media.is_live {
                "直播流 (HLS)".to_string()
            } else {
                format!("默认流 ({} 分片)", media.segments.len())
            },
            bandwidth: None,
            width: None,
            height: None,
            codecs: None,
            language: None,
            frame_rate: None,
            mime_type: Some("application/vnd.apple.mpegurl".to_string()),
        };
        return Ok(Some(MediaProbeResult {
            original_url: url.to_string(),
            final_url,
            protocol: TaskProtocol::Hls,
            title: title.clone(),
            suggested_filename: format!("{title}.{ext}"),
            is_live: media.is_live,
            duration_seconds: if media.is_live {
                None
            } else {
                Some(media.total_duration)
            },
            segment_count: if media.is_live {
                None
            } else {
                Some(media.segments.len())
            },
            encrypted: media.encrypted,
            tracks: vec![track],
            ffmpeg_available,
        }));
    }

    Ok(None)
}

pub async fn run_media_task(
    mut task: TaskRecord,
    ctx: MediaDownloadContext,
) -> VeloceResult<TaskRecord> {
    let options: MediaTaskOptions = task
        .metadata_json
        .as_deref()
        .and_then(|s| serde_json::from_str(s).ok())
        .unwrap_or_default();

    task.status = TaskStatus::Running;
    task.error_code = None;
    task.error_message = None;
    task.updated_at = chrono::Utc::now().timestamp_millis();
    ctx.db.update_task(&task)?;

    let res = match task.protocol {
        TaskProtocol::Dash => run_dash_task(&mut task, &options, &ctx).await,
        _ => run_hls_task(&mut task, &options, &ctx).await,
    };

    match res {
        Ok(final_path) => {
            let final_size = std::fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
            let final_name = final_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(&task.filename)
                .to_string();
            let sha = compute_file_hash(final_path.clone(), HashAlgorithm::Sha256, None)
                .await
                .ok()
                .map(|r| r.digest);
            let now = chrono::Utc::now().timestamp_millis();
            task.filename = final_name;
            task.status = TaskStatus::Completed;
            task.downloaded_bytes = final_size;
            task.total_bytes = Some(final_size);
            task.temp_path = None;
            task.checksum_sha256 = sha;
            task.updated_at = now;
            task.completed_at = Some(now);
            ctx.metrics
                .downloaded_bytes
                .store(final_size, Ordering::Relaxed);
            ctx.metrics.total_bytes.store(final_size, Ordering::Relaxed);
            ctx.metrics.active_connections.store(0, Ordering::Relaxed);
            ctx.db.update_task(&task)?;

            let work_dir = media_work_dir(&task.save_dir, &task.id);
            let _ = std::fs::remove_dir_all(&work_dir);
            Ok(task)
        }
        Err(VeloceError::Cancelled) => {
            task.status = TaskStatus::Paused;
            task.downloaded_bytes = ctx.metrics.downloaded_bytes.load(Ordering::Relaxed);
            task.updated_at = chrono::Utc::now().timestamp_millis();
            ctx.metrics.active_connections.store(0, Ordering::Relaxed);
            ctx.db.update_task(&task)?;
            Ok(task)
        }
        Err(e) => {
            task.status = TaskStatus::Failed;
            task.error_code = Some("media_error".to_string());
            task.error_message = Some(e.to_string());
            task.downloaded_bytes = ctx.metrics.downloaded_bytes.load(Ordering::Relaxed);
            task.updated_at = chrono::Utc::now().timestamp_millis();
            ctx.metrics.active_connections.store(0, Ordering::Relaxed);
            ctx.db.update_task(&task)?;
            Err(e)
        }
    }
}

fn media_work_dir(save_dir: &str, task_id: &str) -> PathBuf {
    Path::new(save_dir).join(format!(".veloce-media-{task_id}"))
}

async fn fetch_text(
    client: &ProxyClient,
    url: &str,
    headers: &reqwest::header::HeaderMap,
) -> VeloceResult<(String, String)> {
    let resp = client.get(url).headers(headers.clone()).send().await?;
    if !resp.status().is_success() {
        return Err(VeloceError::Network(format!(
            "拉取清单失败: HTTP {} ({url})",
            resp.status()
        )));
    }
    let final_url = resp.url().to_string();
    let text = resp.text().await?;
    Ok((final_url, text))
}

async fn fetch_bytes_with_retry(
    client: &ProxyClient,
    url: &str,
    headers: &reqwest::header::HeaderMap,
    cancel: &CancellationToken,
) -> VeloceResult<Vec<u8>> {
    let mut last_err = String::new();
    for attempt in 0..4u32 {
        if cancel.is_cancelled() {
            return Err(VeloceError::Cancelled);
        }
        let resp = tokio::select! {
            _ = cancel.cancelled() => return Err(VeloceError::Cancelled),
            res = client.get(url).headers(headers.clone()).send() => res,
        };
        match resp {
            Ok(r) if r.status().is_success() => {
                let bytes = tokio::select! {
                    _ = cancel.cancelled() => return Err(VeloceError::Cancelled),
                    res = r.bytes() => res,
                };
                match bytes {
                    Ok(b) => return Ok(b.to_vec()),
                    Err(e) => last_err = e.to_string(),
                }
            }
            Ok(r) => {
                last_err = format!("HTTP {}", r.status());
            }
            Err(e) => last_err = e.to_string(),
        }
        if attempt < 3 {
            tokio::time::sleep(Duration::from_millis(300 * (attempt + 1) as u64)).await;
        }
    }
    Err(VeloceError::Network(format!(
        "分片下载失败 ({url}): {last_err}"
    )))
}

async fn run_hls_task(
    task: &mut TaskRecord,
    options: &MediaTaskOptions,
    ctx: &MediaDownloadContext,
) -> VeloceResult<PathBuf> {
    let req_headers = build_headers(&task.headers, task.referer.as_deref(), &ctx.user_agent);
    let target_url = options
        .video_track_url
        .as_deref()
        .unwrap_or(&task.url)
        .to_string();

    let (mut playlist_url, mut playlist_text) =
        fetch_text(&ctx.client, &target_url, &req_headers).await?;
    if is_master_playlist(&playlist_text) {
        let master = parse_master_playlist(&playlist_text, &playlist_url)?;
        let best = master
            .tracks
            .iter()
            .find(|t| t.kind != "audio")
            .ok_or_else(|| VeloceError::InvalidInput("HLS 主清单中无可用视频流".into()))?;
        let (u, t) = fetch_text(&ctx.client, &best.url, &req_headers).await?;
        playlist_url = u;
        playlist_text = t;
    }

    let playlist = parse_media_playlist(&playlist_text, &playlist_url)?;
    let work_dir = media_work_dir(&task.save_dir, &task.id);
    std::fs::create_dir_all(&work_dir)?;
    task.temp_path = Some(work_dir.to_string_lossy().to_string());
    ctx.db.update_task(task)?;

    let key_cache: Arc<tokio::sync::Mutex<HashMap<String, [u8; 16]>>> =
        Arc::new(tokio::sync::Mutex::new(HashMap::new()));

    if playlist.is_live || options.is_live {
        return run_hls_live(
            task,
            options,
            ctx,
            &req_headers,
            &playlist_url,
            &work_dir,
            &key_cache,
        )
        .await;
    }

    let video_merged = download_hls_vod_track(
        &playlist.segments,
        "video",
        &work_dir,
        task.max_connections.clamp(1, 8) as usize,
        &req_headers,
        &key_cache,
        ctx,
    )
    .await?;

    let audio_merged = if let Some(audio_url) = options.audio_track_url.as_deref() {
        let (au, at) = fetch_text(&ctx.client, audio_url, &req_headers).await?;
        let a_pl = parse_media_playlist(&at, &au)?;
        Some(
            download_hls_vod_track(
                &a_pl.segments,
                "audio",
                &work_dir,
                task.max_connections.clamp(1, 6) as usize,
                &req_headers,
                &key_cache,
                ctx,
            )
            .await?,
        )
    } else {
        None
    };

    finalize_media_output(
        task,
        options,
        ctx,
        &video_merged,
        audio_merged.as_deref(),
        "ts",
    )
    .await
}

async fn run_hls_live(
    task: &mut TaskRecord,
    options: &MediaTaskOptions,
    ctx: &MediaDownloadContext,
    req_headers: &reqwest::header::HeaderMap,
    playlist_url: &str,
    work_dir: &Path,
    key_cache: &Arc<tokio::sync::Mutex<HashMap<String, [u8; 16]>>>,
) -> VeloceResult<PathBuf> {
    let live_ts = work_dir.join("live.ts");
    let mut seen: HashSet<String> = HashSet::new();
    let mut last_new_at = Instant::now();
    let mut total_bytes = std::fs::metadata(&live_ts).map(|m| m.len()).unwrap_or(0);
    let mut total_duration_ms = ctx.metrics.live_duration_ms.load(Ordering::Relaxed);
    ctx.metrics.active_connections.store(1, Ordering::Relaxed);

    info!(task_id = %task.id, url = %playlist_url, "Started HLS live recording");

    loop {
        if ctx.cancel.is_cancelled() {
            return Err(VeloceError::Cancelled);
        }
        if ctx.finish_token.is_cancelled() {
            info!(task_id = %task.id, "Live recording stopped by user for clean save");
            break;
        }

        let (_, text) = fetch_text(&ctx.client, playlist_url, req_headers).await?;
        let pl = parse_media_playlist(&text, playlist_url)?;

        let mut appended = false;
        let mut out_file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&live_ts)?;

        for seg in &pl.segments {
            if ctx.cancel.is_cancelled() {
                return Err(VeloceError::Cancelled);
            }
            if ctx.finish_token.is_cancelled() {
                break;
            }
            let dedup_key = format!("{}:{}", seg.sequence, seg.url);
            if seen.contains(&dedup_key) {
                continue;
            }
        let raw = fetch_bytes_with_retry(&ctx.client, &seg.url, req_headers, &ctx.cancel).await?;
        if !ctx.global_limiter.acquire(raw.len() as u64, &ctx.cancel).await {
            return Err(VeloceError::Cancelled);
        }
        if !ctx.metrics.task_limiter.acquire(raw.len() as u64, &ctx.cancel).await {
            return Err(VeloceError::Cancelled);
        }
        let data = maybe_decrypt_segment(&raw, seg, &ctx.client, req_headers, key_cache, &ctx.cancel).await?;
            out_file.write_all(&data)?;
            total_bytes += data.len() as u64;
            total_duration_ms += (seg.duration * 1000.0) as u64;
            ctx.metrics
                .downloaded_bytes
                .store(total_bytes, Ordering::Relaxed);
            ctx.metrics
                .live_duration_ms
                .store(total_duration_ms, Ordering::Relaxed);
            seen.insert(dedup_key);
            appended = true;
            last_new_at = Instant::now();
        }
        out_file.flush()?;

        if !pl.is_live {
            info!(task_id = %task.id, "Live stream emitted EXT-X-ENDLIST, finishing");
            break;
        }
        if ctx.finish_token.is_cancelled() {
            break;
        }
        if !appended && last_new_at.elapsed().as_secs() >= LIVE_STALE_TIMEOUT_SECS {
            warn!(task_id = %task.id, "Live stream stale for 5 minutes, auto-finishing");
            break;
        }

        let wait_secs = (pl.target_duration / 2.0).clamp(1.0, 5.0);
        tokio::select! {
            _ = ctx.cancel.cancelled() => return Err(VeloceError::Cancelled),
            _ = ctx.finish_token.cancelled() => break,
            _ = tokio::time::sleep(Duration::from_secs_f64(wait_secs)) => {}
        }
    }

    finalize_media_output(task, options, ctx, &live_ts, None, "ts").await
}

async fn download_hls_vod_track(
    segments: &[HlsSegment],
    label: &str,
    work_dir: &Path,
    concurrency: usize,
    req_headers: &reqwest::header::HeaderMap,
    key_cache: &Arc<tokio::sync::Mutex<HashMap<String, [u8; 16]>>>,
    ctx: &MediaDownloadContext,
) -> VeloceResult<PathBuf> {
    let seg_dir = work_dir.join(label);
    std::fs::create_dir_all(&seg_dir)?;

    let init_path = if let Some(init_url) = segments.first().and_then(|s| s.init_url.as_deref()) {
        let p = seg_dir.join("init.seg");
        if !p.exists() {
            let bytes = fetch_bytes_with_retry(&ctx.client, init_url, req_headers, &ctx.cancel).await?;
            std::fs::write(&p, &bytes)?;
        }
        Some(p)
    } else {
        None
    };

    let sem = Arc::new(Semaphore::new(concurrency.max(1)));
    let mut handles = Vec::with_capacity(segments.len());

    for (idx, seg) in segments.iter().cloned().enumerate() {
        let seg_file = seg_dir.join(format!("{idx:06}.seg"));
        if seg_file.exists() {
            let sz = std::fs::metadata(&seg_file).map(|m| m.len()).unwrap_or(0);
            if sz > 0 {
                ctx.metrics
                    .downloaded_bytes
                    .fetch_add(sz, Ordering::Relaxed);
                continue;
            }
        }
        let sem_c = Arc::clone(&sem);
        let client_c = ctx.client.clone();
        let headers_c = req_headers.clone();
        let kc_c = Arc::clone(key_cache);
        let cancel_c = ctx.cancel.clone();
        let metrics_c = Arc::clone(&ctx.metrics);
        let global_lim_c = Arc::clone(&ctx.global_limiter);

        handles.push(tokio::spawn(async move {
            let _permit = sem_c
                .acquire_owned()
                .await
                .map_err(|_| VeloceError::Cancelled)?;
            if cancel_c.is_cancelled() {
                return Err(VeloceError::Cancelled);
            }
            metrics_c.active_connections.fetch_add(1, Ordering::Relaxed);
            let res = async {
                let raw = fetch_bytes_with_retry(&client_c, &seg.url, &headers_c, &cancel_c).await?;
                if !global_lim_c.acquire(raw.len() as u64, &cancel_c).await {
                    return Err(VeloceError::Cancelled);
                }
                if !metrics_c.task_limiter.acquire(raw.len() as u64, &cancel_c).await {
                    return Err(VeloceError::Cancelled);
                }
                let plain =
                    maybe_decrypt_segment(&raw, &seg, &client_c, &headers_c, &kc_c, &cancel_c)
                        .await?;
                let tmp = seg_file.with_extension("seg.tmp");
                std::fs::write(&tmp, &plain)?;
                std::fs::rename(&tmp, &seg_file)?;
                metrics_c
                    .downloaded_bytes
                    .fetch_add(plain.len() as u64, Ordering::Relaxed);
                Ok::<(), VeloceError>(())
            }
            .await;
            metrics_c.active_connections.fetch_sub(1, Ordering::Relaxed);
            res
        }));
    }

    for h in handles {
        match h.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                ctx.cancel.cancel();
                return Err(e);
            }
            Err(e) => {
                return Err(VeloceError::Internal(format!("分片任务异常: {e}")));
            }
        }
    }

    let merged = work_dir.join(format!("{label}.merged"));
    let mut out = std::fs::File::create(&merged)?;
    if let Some(ip) = init_path {
        let mut f = std::fs::File::open(ip)?;
        std::io::copy(&mut f, &mut out)?;
    }
    for idx in 0..segments.len() {
        let p = seg_dir.join(format!("{idx:06}.seg"));
        let mut f = std::fs::File::open(p)?;
        std::io::copy(&mut f, &mut out)?;
    }
    out.flush()?;
    Ok(merged)
}

async fn maybe_decrypt_segment(
    raw: &[u8],
    seg: &HlsSegment,
    client: &ProxyClient,
    headers: &reqwest::header::HeaderMap,
    key_cache: &Arc<tokio::sync::Mutex<HashMap<String, [u8; 16]>>>,
    cancel: &CancellationToken,
) -> VeloceResult<Vec<u8>> {
    let Some(key_info) = seg.key.as_ref() else {
        return Ok(raw.to_vec());
    };
    let key = fetch_hls_key(key_info, client, headers, key_cache, cancel).await?;
    let iv = key_info
        .iv
        .unwrap_or_else(|| sequence_to_iv(seg.sequence));
    decrypt_aes128_cbc(raw, &key, &iv)
}

async fn fetch_hls_key(
    key_info: &HlsKeyInfo,
    client: &ProxyClient,
    headers: &reqwest::header::HeaderMap,
    key_cache: &Arc<tokio::sync::Mutex<HashMap<String, [u8; 16]>>>,
    cancel: &CancellationToken,
) -> VeloceResult<[u8; 16]> {
    {
        let cache = key_cache.lock().await;
        if let Some(k) = cache.get(&key_info.uri) {
            return Ok(*k);
        }
    }
    let bytes = fetch_bytes_with_retry(client, &key_info.uri, headers, cancel).await?;
    if bytes.len() != 16 {
        return Err(VeloceError::Internal("HLS AES-128 密钥长度无效（需 16 字节）".into()));
    }
    let mut key = [0u8; 16];
    key.copy_from_slice(&bytes);
    let mut cache = key_cache.lock().await;
    cache.insert(key_info.uri.clone(), key);
    Ok(key)
}

async fn run_dash_task(
    task: &mut TaskRecord,
    options: &MediaTaskOptions,
    ctx: &MediaDownloadContext,
) -> VeloceResult<PathBuf> {
    let req_headers = build_headers(&task.headers, task.referer.as_deref(), &ctx.user_agent);
    let (final_url, xml) = fetch_text(&ctx.client, &task.url, &req_headers).await?;
    let mpd = parse_mpd(&xml, &final_url)?;

    let work_dir = media_work_dir(&task.save_dir, &task.id);
    std::fs::create_dir_all(&work_dir)?;
    task.temp_path = Some(work_dir.to_string_lossy().to_string());
    ctx.db.update_task(task)?;

    let selected_video_id = options
        .video_track_url
        .as_deref()
        .and_then(|u| u.split("#veloce_rep=").nth(1));
    let video_rep = mpd
        .representations
        .iter()
        .find(|r| {
            selected_video_id
                .map(|id| r.track.id == id)
                .unwrap_or(r.track.kind != "audio")
        })
        .ok_or_else(|| VeloceError::InvalidInput("DASH 清单中无可用视频轨道".into()))?;

    let video_merged = download_dash_rep(
        video_rep.init_url.as_deref(),
        &video_rep.segment_urls,
        "video",
        &work_dir,
        task.max_connections.clamp(1, 8) as usize,
        &req_headers,
        ctx,
    )
    .await?;

    let audio_merged = if let Some(audio_id) = options
        .audio_track_url
        .as_deref()
        .and_then(|u| u.split("#veloce_rep=").nth(1))
    {
        if let Some(audio_rep) = mpd.representations.iter().find(|r| r.track.id == audio_id) {
            Some(
                download_dash_rep(
                    audio_rep.init_url.as_deref(),
                    &audio_rep.segment_urls,
                    "audio",
                    &work_dir,
                    task.max_connections.clamp(1, 6) as usize,
                    &req_headers,
                    ctx,
                )
                .await?,
            )
        } else {
            None
        }
    } else {
        None
    };

    finalize_media_output(
        task,
        options,
        ctx,
        &video_merged,
        audio_merged.as_deref(),
        "mp4",
    )
    .await
}

async fn download_dash_rep(
    init_url: Option<&str>,
    segment_urls: &[String],
    label: &str,
    work_dir: &Path,
    concurrency: usize,
    req_headers: &reqwest::header::HeaderMap,
    ctx: &MediaDownloadContext,
) -> VeloceResult<PathBuf> {
    let seg_dir = work_dir.join(label);
    std::fs::create_dir_all(&seg_dir)?;

    let init_path = if let Some(iu) = init_url {
        let p = seg_dir.join("init.seg");
        if !p.exists() {
            let bytes = fetch_bytes_with_retry(&ctx.client, iu, req_headers, &ctx.cancel).await?;
            std::fs::write(&p, &bytes)?;
        }
        Some(p)
    } else {
        None
    };

    let sem = Arc::new(Semaphore::new(concurrency.max(1)));
    let mut handles = Vec::with_capacity(segment_urls.len());
    for (idx, url) in segment_urls.iter().cloned().enumerate() {
        let seg_file = seg_dir.join(format!("{idx:06}.seg"));
        if seg_file.exists() && std::fs::metadata(&seg_file).map(|m| m.len()).unwrap_or(0) > 0 {
            continue;
        }
        let sem_c = Arc::clone(&sem);
        let client_c = ctx.client.clone();
        let headers_c = req_headers.clone();
        let cancel_c = ctx.cancel.clone();
        let metrics_c = Arc::clone(&ctx.metrics);
        let global_lim_c = Arc::clone(&ctx.global_limiter);
        handles.push(tokio::spawn(async move {
            let _permit = sem_c
                .acquire_owned()
                .await
                .map_err(|_| VeloceError::Cancelled)?;
            metrics_c.active_connections.fetch_add(1, Ordering::Relaxed);
            let res = async {
                let bytes = fetch_bytes_with_retry(&client_c, &url, &headers_c, &cancel_c).await?;
                if !global_lim_c.acquire(bytes.len() as u64, &cancel_c).await {
                    return Err(VeloceError::Cancelled);
                }
                if !metrics_c.task_limiter.acquire(bytes.len() as u64, &cancel_c).await {
                    return Err(VeloceError::Cancelled);
                }
                let tmp = seg_file.with_extension("seg.tmp");
                std::fs::write(&tmp, &bytes)?;
                std::fs::rename(&tmp, &seg_file)?;
                metrics_c
                    .downloaded_bytes
                    .fetch_add(bytes.len() as u64, Ordering::Relaxed);
                Ok::<(), VeloceError>(())
            }
            .await;
            metrics_c.active_connections.fetch_sub(1, Ordering::Relaxed);
            res
        }));
    }

    for h in handles {
        match h.await {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                ctx.cancel.cancel();
                return Err(e);
            }
            Err(e) => return Err(VeloceError::Internal(format!("DASH 分片异常: {e}"))),
        }
    }

    let merged = work_dir.join(format!("{label}.merged"));
    let mut out = std::fs::File::create(&merged)?;
    if let Some(ip) = init_path {
        let mut f = std::fs::File::open(ip)?;
        std::io::copy(&mut f, &mut out)?;
    }
    for idx in 0..segment_urls.len() {
        let p = seg_dir.join(format!("{idx:06}.seg"));
        let mut f = std::fs::File::open(p)?;
        std::io::copy(&mut f, &mut out)?;
    }
    out.flush()?;
    Ok(merged)
}

async fn finalize_media_output(
    task: &mut TaskRecord,
    options: &MediaTaskOptions,
    ctx: &MediaDownloadContext,
    video_merged: &Path,
    audio_merged: Option<&Path>,
    raw_fallback_ext: &str,
) -> VeloceResult<PathBuf> {
    task.status = TaskStatus::Merging;
    task.updated_at = chrono::Utc::now().timestamp_millis();
    ctx.db.update_task(task)?;

    let ffmpeg = detect_ffmpeg(&ctx.data_dir);
    let desired_ext = options
        .container
        .as_deref()
        .map(|s| s.trim_start_matches('.').to_ascii_lowercase())
        .filter(|s| matches!(s.as_str(), "mp4" | "mkv" | "ts"));

    let stem = Path::new(&task.filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("media_output");

    if ffmpeg.available {
        if let Some(ff_path) = ffmpeg.path.as_deref() {
            let ext = desired_ext.as_deref().unwrap_or("mp4");
            let candidate_name = format!("{stem}.{ext}");
            let final_path = resolve_conflict_path(Path::new(&task.save_dir), &candidate_name);
            remux_lossless(
                Path::new(ff_path),
                video_merged,
                audio_merged,
                &final_path,
                ext == "mp4",
            )
            .await?;
            return Ok(final_path);
        }
    }

    if audio_merged.is_some() {
        return Err(VeloceError::InvalidInput(
            "该媒体包含独立音视频双轨，请先在「设置 → JS 扩展与流媒体」中安装 FFmpeg 以完成无损混流".into(),
        ));
    }

    let fallback_name = format!("{stem}.{raw_fallback_ext}");
    let final_path = resolve_conflict_path(Path::new(&task.save_dir), &fallback_name);
    if std::fs::rename(video_merged, &final_path).is_err() {
        std::fs::copy(video_merged, &final_path)?;
        let _ = std::fs::remove_file(video_merged);
    }
    Ok(final_path)
}
