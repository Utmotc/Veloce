use crate::db::Database;
use crate::engine::http::probe::{build_headers, probe_http_raw};
use crate::engine::http::rate_limit::RateLimiter;
use crate::error::{VeloceError, VeloceResult};
use crate::naming::{part_path_for, resolve_conflict_path, resolve_filename};
use crate::network::proxy::ProxyClient;
use crate::types::{SegmentProgressView, SegmentRecord, SegmentState, TaskRecord, TaskStatus};
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, RANGE, RETRY_AFTER};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

/// Minimum segment size for initial splitting and dynamic work-stealing (1 MiB).
const MIN_SPLIT_BYTES: u64 = 1024 * 1024;
const MAX_RETRIES_PER_SEGMENT: u32 = 5;
const STREAM_WRITE_FLUSH_THRESHOLD: usize = 64 * 1024;

/// Shared live runtime metrics exposed to the scheduler's 250ms snapshot aggregator.
pub struct LiveTaskMetrics {
    pub downloaded_bytes: AtomicU64,
    pub total_bytes: AtomicU64,
    pub active_connections: AtomicU32,
    pub task_limiter: Arc<RateLimiter>,
    pub segments: Mutex<Vec<SegmentProgressView>>,
    pub last_sample_bytes: AtomicU64,
    pub smoothed_speed_bps: AtomicU64,
    pub live_duration_ms: AtomicU64,
    pub bt_stats: Mutex<Option<crate::types::BtLiveStats>>,
}

impl LiveTaskMetrics {
    pub fn new(initial_downloaded: u64, total: Option<u64>, speed_limit_bps: u64) -> Self {
        Self {
            downloaded_bytes: AtomicU64::new(initial_downloaded),
            total_bytes: AtomicU64::new(total.unwrap_or(0)),
            active_connections: AtomicU32::new(0),
            task_limiter: Arc::new(RateLimiter::new(speed_limit_bps)),
            segments: Mutex::new(Vec::new()),
            last_sample_bytes: AtomicU64::new(initial_downloaded),
            smoothed_speed_bps: AtomicU64::new(0),
            live_duration_ms: AtomicU64::new(0),
            bt_stats: Mutex::new(None),
        }
    }

    pub fn snapshot_segments(&self) -> Vec<SegmentProgressView> {
        self.segments
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }
}

struct WorkSegment {
    idx: u32,
    start: u64,
    /// Highest byte offset already claimed/buffered from the HTTP stream (prevents work-stealing overlap).
    claimed: u64,
    /// Highest byte offset durably written to `.vpart` on disk (used for SQLite checkpoints).
    current: u64,
    end: u64,
    state: SegmentState,
    chunk_sha256: Option<String>,
    /// Tracks active speed for endgame racing decisions
    last_progress_at: Instant,
    bytes_since_check: u64,
    est_speed_bps: u64,
    raced: bool,
    worker_cancel: Option<CancellationToken>,
}

struct SegmentPool {
    segments: Vec<WorkSegment>,
    next_idx: u32,
    min_split_bytes: u64,
}

impl SegmentPool {
    fn from_records(records: Vec<SegmentRecord>, min_split_bytes: u64) -> Self {
        let next_idx = records.iter().map(|r| r.segment_idx + 1).max().unwrap_or(0);
        let now = Instant::now();
        let segments = records
            .into_iter()
            .map(|r| WorkSegment {
                idx: r.segment_idx,
                start: r.start_byte,
                claimed: r.current_byte,
                current: r.current_byte,
                end: r.end_byte,
                state: if r.state == SegmentState::Done {
                    SegmentState::Done
                } else {
                    SegmentState::Pending
                },
                chunk_sha256: r.chunk_sha256,
                last_progress_at: now,
                bytes_since_check: 0,
                est_speed_bps: 0,
                raced: false,
                worker_cancel: None,
            })
            .collect();
        Self {
            segments,
            next_idx,
            min_split_bytes,
        }
    }

    fn initial_split(total_bytes: u64, max_connections: u32, min_split_bytes: u64) -> Self {
        let effective_conns = (total_bytes / min_split_bytes.max(1))
            .clamp(1, max_connections.max(1) as u64) as u32;
        let chunk = total_bytes / effective_conns as u64;
        let now = Instant::now();
        let mut segments = Vec::with_capacity(effective_conns as usize);
        let mut cursor = 0u64;
        for i in 0..effective_conns {
            let end = if i == effective_conns - 1 {
                total_bytes - 1
            } else {
                cursor + chunk - 1
            };
            segments.push(WorkSegment {
                idx: i,
                start: cursor,
                claimed: cursor,
                current: cursor,
                end,
                state: SegmentState::Pending,
                chunk_sha256: None,
                last_progress_at: now,
                bytes_since_check: 0,
                est_speed_bps: 0,
                raced: false,
                worker_cancel: None,
            });
            cursor = end + 1;
        }
        Self {
            segments,
            next_idx: effective_conns,
            min_split_bytes,
        }
    }

    /// Acquire work for an idle worker:
    /// 1. First pick any Pending segment.
    /// 2. Otherwise dynamically steal the second half of the largest Active segment (Work-Stealing).
    /// 3. Otherwise if overall progress > 95% and a tail segment stalled, return an Endgame race target.
    fn acquire_work(
        &mut self,
        total_bytes: u64,
        task_avg_speed_bps: u64,
    ) -> Option<(u32, u64, u64, CancellationToken, bool)> {
        // 1. Pending segment
        for seg in &mut self.segments {
            if seg.state == SegmentState::Pending && seg.current <= seg.end {
                let token = CancellationToken::new();
                seg.state = SegmentState::Active;
                seg.claimed = seg.current;
                seg.last_progress_at = Instant::now();
                seg.worker_cancel = Some(token.clone());
                return Some((seg.idx, seg.current, seg.end, token, false));
            }
        }

        // 2. Work-Stealing: find active segment with largest unclaimed remaining bytes >= 2 * min_split_bytes
        let steal_threshold = self.min_split_bytes.saturating_mul(2);
        let best_steal = self
            .segments
            .iter()
            .enumerate()
            .filter(|(_, s)| s.state == SegmentState::Active && s.claimed <= s.end)
            .map(|(pos, s)| (pos, s.end - s.claimed + 1))
            .filter(|(_, rem)| *rem >= steal_threshold)
            .max_by_key(|(_, rem)| *rem);

        if let Some((pos, rem)) = best_steal {
            let new_idx = self.next_idx;
            self.next_idx += 1;

            let (new_start, new_end) = {
                let target = &mut self.segments[pos];
                let mid = target.claimed + rem / 2;
                let old_end = target.end;
                target.end = mid - 1;
                (mid, old_end)
            };

            let token = CancellationToken::new();
            self.segments.push(WorkSegment {
                idx: new_idx,
                start: new_start,
                claimed: new_start,
                current: new_start,
                end: new_end,
                state: SegmentState::Active,
                chunk_sha256: None,
                last_progress_at: Instant::now(),
                bytes_since_check: 0,
                est_speed_bps: 0,
                raced: false,
                worker_cancel: Some(token.clone()),
            });
            debug!(
                new_idx,
                new_start,
                new_end,
                "Work-stealing split active segment"
            );
            return Some((new_idx, new_start, new_end, token, false));
        }

        // 3. Endgame Racing: when > 95% complete and a tail segment is crawling
        let done_bytes: u64 = self
            .segments
            .iter()
            .map(|s| s.current.saturating_sub(s.start))
            .sum();
        if total_bytes > 0 && done_bytes * 100 / total_bytes >= 95 && task_avg_speed_bps > 0 {
            let stall_speed = (task_avg_speed_bps / 7).max(4096);
            for seg in &mut self.segments {
                if seg.state == SegmentState::Active
                    && !seg.raced
                    && seg.current <= seg.end
                    && (seg.end - seg.current + 1) <= 4 * 1024 * 1024
                    && seg.last_progress_at.elapsed() >= Duration::from_secs(4)
                    && seg.est_speed_bps < stall_speed
                {
                    seg.raced = true;
                    let race_token = CancellationToken::new();
                    debug!(idx = seg.idx, "Triggering endgame racing on stalled tail segment");
                    return Some((seg.idx, seg.current, seg.end, race_token, true));
                }
            }
        }

        None
    }

    fn current_end_for(&self, idx: u32) -> Option<u64> {
        self.segments
            .iter()
            .find(|s| s.idx == idx)
            .map(|s| s.end)
    }

    /// Atomically claim up to `want` bytes starting at `cursor`, respecting any live work-stealing `end`.
    fn claim_bytes(&mut self, idx: u32, cursor: u64, want: usize) -> (usize, u64) {
        if let Some(seg) = self.segments.iter_mut().find(|s| s.idx == idx) {
            if cursor > seg.end {
                return (0, seg.end);
            }
            let allowed = (seg.end - cursor + 1) as usize;
            let take = want.min(allowed);
            let next_claimed = cursor + take as u64;
            if next_claimed > seg.claimed {
                seg.claimed = next_claimed;
            }
            return (take, seg.end);
        }
        (0, 0)
    }

    fn advance_segment(&mut self, idx: u32, written_up_to: u64, delta: u64) {
        if let Some(seg) = self.segments.iter_mut().find(|s| s.idx == idx) {
            if written_up_to > seg.current {
                seg.current = written_up_to.min(seg.end + 1);
            }
            seg.bytes_since_check += delta;
            let elapsed = seg.last_progress_at.elapsed().as_secs_f64();
            if elapsed >= 1.0 {
                seg.est_speed_bps = (seg.bytes_since_check as f64 / elapsed) as u64;
                seg.bytes_since_check = 0;
                seg.last_progress_at = Instant::now();
            }
        }
    }

    fn mark_done(&mut self, idx: u32, chunk_sha256: Option<String>, cancel_peer: bool) -> bool {
        if let Some(seg) = self.segments.iter_mut().find(|s| s.idx == idx) {
            if seg.state == SegmentState::Done {
                return false;
            }
            seg.current = seg.end + 1;
            seg.state = SegmentState::Done;
            seg.chunk_sha256 = chunk_sha256;
            if cancel_peer {
                if let Some(tok) = seg.worker_cancel.take() {
                    tok.cancel();
                }
            } else {
                seg.worker_cancel = None;
            }
            return true;
        }
        false
    }

    fn mark_pending(&mut self, idx: u32) {
        if let Some(seg) = self.segments.iter_mut().find(|s| s.idx == idx) {
            if seg.state != SegmentState::Done {
                seg.state = SegmentState::Pending;
                seg.worker_cancel = None;
            }
        }
    }

    fn all_done(&self) -> bool {
        !self.segments.is_empty() && self.segments.iter().all(|s| s.state == SegmentState::Done)
    }

    fn total_downloaded(&self) -> u64 {
        self.segments
            .iter()
            .map(|s| s.current.saturating_sub(s.start))
            .sum()
    }

    fn to_records(&self, task_id: &str) -> Vec<SegmentRecord> {
        let mut sorted: Vec<&WorkSegment> = self.segments.iter().collect();
        sorted.sort_by_key(|s| s.start);
        sorted
            .into_iter()
            .map(|s| SegmentRecord {
                task_id: task_id.to_string(),
                segment_idx: s.idx,
                start_byte: s.start,
                current_byte: s.current,
                end_byte: s.end,
                state: s.state,
                chunk_sha256: s.chunk_sha256.clone(),
            })
            .collect()
    }

    fn to_views(&self) -> Vec<SegmentProgressView> {
        let mut sorted: Vec<&WorkSegment> = self.segments.iter().collect();
        sorted.sort_by_key(|s| s.start);
        sorted
            .into_iter()
            .map(|s| SegmentProgressView {
                idx: s.idx,
                start: s.start,
                current: s.current,
                end: s.end,
                state: s.state,
            })
            .collect()
    }
}

pub struct HttpDownloadContext {
    pub client: ProxyClient,
    pub db: Arc<Database>,
    pub global_limiter: Arc<RateLimiter>,
    pub metrics: Arc<LiveTaskMetrics>,
    pub candidate_urls: Vec<String>,
    pub user_agent: String,
    pub verify_chunk_sha256: bool,
    pub min_split_bytes: Option<u64>,
    pub cancel: CancellationToken,
}

/// Execute an HTTP/HTTPS download task end-to-end with candidate URL fallback (e.g. GitHub mirrors),
/// dynamic work-stealing, endgame racing, resume validation, rate limiting, and atomic finalization.
pub async fn run_http_task(task: TaskRecord, ctx: HttpDownloadContext) -> VeloceResult<TaskRecord> {
    let candidates = if ctx.candidate_urls.is_empty() {
        vec![task.url.clone()]
    } else {
        ctx.candidate_urls.clone()
    };

    let mut last_err: Option<VeloceError> = None;
    for (idx, candidate_url) in candidates.iter().enumerate() {
        if ctx.cancel.is_cancelled() {
            return pause_and_return(task, &ctx.db);
        }
        let is_last = idx + 1 == candidates.len();
        if idx > 0 {
            info!(
                task_id = %task.id,
                candidate = %candidate_url,
                attempt = idx + 1,
                total_candidates = candidates.len(),
                "Trying fallback download URL"
            );
        }

        match run_http_candidate(task.clone(), candidate_url, &ctx).await {
            Ok(updated) => return Ok(updated),
            Err(err) => {
                if ctx.cancel.is_cancelled() {
                    return pause_and_return(task, &ctx.db);
                }
                if is_last {
                    return Err(err);
                }
                warn!(
                    task_id = %task.id,
                    candidate = %candidate_url,
                    error = %err,
                    "Candidate URL failed; automatically falling back to next candidate"
                );
                last_err = Some(err);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| VeloceError::Internal("No download URLs available".into())))
}

async fn run_http_candidate(
    mut task: TaskRecord,
    target_url: &str,
    ctx: &HttpDownloadContext,
) -> VeloceResult<TaskRecord> {
    let headers = build_headers(&task.headers, task.referer.as_deref(), &ctx.user_agent);

    // 1. Transition to Probing
    task.status = TaskStatus::Probing;
    task.error_code = None;
    task.error_message = None;
    task.updated_at = chrono::Utc::now().timestamp_millis();
    ctx.db.update_task(&task)?;

    // Resolve the proxy again right before probing so a system proxy toggle made
    // after the task was queued takes effect immediately.
    let probe_client = ctx.client.current();
    let probe = tokio::select! {
        _ = ctx.cancel.cancelled() => return pause_and_return(task, &ctx.db),
        res = probe_http_raw(&probe_client, target_url, &headers) => res?,
    };

    // Detect if remote resource changed since previous checkpoint
    let existing_segments = ctx.db.list_segments(&task.id)?;
    let has_existing_part = task
        .temp_path
        .as_deref()
        .map(|p| Path::new(p).exists())
        .unwrap_or(false);

    let mut can_resume_checkpoint = !existing_segments.is_empty() && has_existing_part && probe.resumable;
    if can_resume_checkpoint {
        if let (Some(old_etag), Some(new_etag)) = (&task.etag, &probe.etag) {
            if old_etag != new_etag {
                warn!(task_id = %task.id, "Remote ETag changed; resetting download checkpoint");
                can_resume_checkpoint = false;
            }
        } else if let (Some(old_lm), Some(new_lm)) = (&task.last_modified, &probe.last_modified) {
            if old_lm != new_lm {
                warn!(task_id = %task.id, "Remote Last-Modified changed; resetting download checkpoint");
                can_resume_checkpoint = false;
            }
        }
        if task.total_bytes != probe.total_bytes {
            warn!(task_id = %task.id, "Remote total size changed; resetting download checkpoint");
            can_resume_checkpoint = false;
        }
    }

    // Resolve output filename and target paths if this is a fresh download
    let save_dir = PathBuf::from(&task.save_dir);
    std::fs::create_dir_all(&save_dir)?;

    if !can_resume_checkpoint {
        if task.filename.is_empty() || task.filename == "download" {
            let resolved = resolve_filename(
                None,
                None,
                probe.content_disposition.as_deref(),
                &probe.final_url,
                probe.content_type.as_deref(),
            );
            task.filename = resolved;
        }

        // Remove stale temp file if any
        if let Some(old_part) = &task.temp_path {
            let _ = std::fs::remove_file(old_part);
        }

        // Reserve the partial file before publishing its name to other download workers.
        let target_path = loop {
            let target = resolve_conflict_path(&save_dir, &task.filename);
            match OpenOptions::new().write(true).create_new(true).open(part_path_for(&target)) {
                Ok(_) => break target,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            }
        };
        if let Some(name) = target_path.file_name().and_then(|s| s.to_str()) {
            task.filename = name.to_string();
        }
        let part_path = part_path_for(&target_path);
        task.temp_path = Some(part_path.to_string_lossy().to_string());
        task.downloaded_bytes = 0;
        ctx.db.replace_segments(&task.id, &[])?;
    }

    task.resolved_url = Some(probe.final_url.clone());
    task.total_bytes = probe.total_bytes;
    task.resumable = probe.resumable;
    task.etag = probe.etag;
    task.last_modified = probe.last_modified;
    task.status = TaskStatus::Running;
    task.updated_at = chrono::Utc::now().timestamp_millis();
    ctx.metrics
        .total_bytes
        .store(probe.total_bytes.unwrap_or(0), Ordering::Relaxed);
    ctx.metrics
        .downloaded_bytes
        .store(task.downloaded_bytes, Ordering::Relaxed);
    ctx.db.update_task(&task)?;

    let part_path = PathBuf::from(
        task.temp_path
            .clone()
            .ok_or_else(|| VeloceError::Internal("Missing temp_path".into()))?,
    );
    let final_path = save_dir.join(&task.filename);

    // 2. Dispatch either Multi-Segment Work-Stealing or Single-Stream download
    let min_split = ctx.min_split_bytes.unwrap_or(MIN_SPLIT_BYTES).max(16 * 1024);
    let downloaded_sha256 = if probe.resumable {
        if let Some(total_bytes) = probe.total_bytes.filter(|&b| b > 0) {
            run_segmented_download(
                &task,
                &probe.final_url,
                &headers,
                &part_path,
                total_bytes,
                if can_resume_checkpoint {
                    Some(existing_segments)
                } else {
                    None
                },
                min_split,
                ctx,
            )
            .await?
        } else {
            run_single_stream_download(&task, &probe.final_url, &headers, &part_path, ctx).await?
        }
    } else {
        run_single_stream_download(&task, &probe.final_url, &headers, &part_path, ctx).await?
    };

    if ctx.cancel.is_cancelled() {
        task.downloaded_bytes = ctx.metrics.downloaded_bytes.load(Ordering::Relaxed);
        return pause_and_return(task, &ctx.db);
    }

    // 3. Finalize: optional full-file SHA-256 verification pass & atomic rename `.vpart` -> final
    task.status = TaskStatus::Merging;
    task.updated_at = chrono::Utc::now().timestamp_millis();
    ctx.db.update_task(&task)?;

    let final_sha256 = if let Some(sha) = downloaded_sha256 {
        Some(sha)
    } else if ctx.verify_chunk_sha256 {
        let part_clone = part_path.clone();
        let segs_to_verify = ctx.db.list_segments(&task.id)?;
        let computed = tokio::task::spawn_blocking(move || verify_and_hash_part(&part_clone, &segs_to_verify))
            .await
            .map_err(|e| VeloceError::Internal(format!("Verify join error: {e}")))??;
        Some(computed)
    } else {
        None
    };

    // Ensure non-overwriting final destination
    let actual_final = if final_path.exists() {
        resolve_conflict_path(&save_dir, &task.filename)
    } else {
        final_path
    };
    if let Some(name) = actual_final.file_name().and_then(|s| s.to_str()) {
        task.filename = name.to_string();
    }

    std::fs::rename(&part_path, &actual_final)?;

    let final_size = std::fs::metadata(&actual_final)?.len();
    task.total_bytes = Some(final_size);
    task.downloaded_bytes = final_size;
    task.checksum_sha256 = final_sha256;
    task.temp_path = None;
    task.status = TaskStatus::Completed;
    let now = chrono::Utc::now().timestamp_millis();
    task.updated_at = now;
    task.completed_at = Some(now);
    ctx.metrics.downloaded_bytes.store(final_size, Ordering::Relaxed);
    ctx.metrics.total_bytes.store(final_size, Ordering::Relaxed);
    ctx.metrics.active_connections.store(0, Ordering::Relaxed);
    ctx.db.update_task(&task)?;
    ctx.db.replace_segments(&task.id, &[])?;

    info!(task_id = %task.id, file = %actual_final.display(), bytes = final_size, "Download completed");
    Ok(task)
}

fn pause_and_return(mut task: TaskRecord, db: &Database) -> VeloceResult<TaskRecord> {
    task.status = TaskStatus::Paused;
    task.updated_at = chrono::Utc::now().timestamp_millis();
    db.update_task(&task)?;
    Ok(task)
}

#[allow(clippy::too_many_arguments)]
async fn run_segmented_download(
    task: &TaskRecord,
    final_url: &str,
    headers: &HeaderMap,
    part_path: &Path,
    total_bytes: u64,
    existing_segments: Option<Vec<SegmentRecord>>,
    min_split_bytes: u64,
    ctx: &HttpDownloadContext,
) -> VeloceResult<Option<String>> {
    // Open & pre-size `.vpart` file for random-access pwrite
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(existing_segments.is_none())
        .open(part_path)?;
    if existing_segments.is_none() || file.metadata()?.len() != total_bytes {
        file.set_len(total_bytes)?;
    }
    let shared_file = Arc::new(file);

    let pool = match existing_segments {
        Some(recs) if !recs.is_empty() => SegmentPool::from_records(recs, min_split_bytes),
        _ => SegmentPool::initial_split(total_bytes, task.max_connections, min_split_bytes),
    };

    let initial_done = pool.total_downloaded();
    ctx.metrics
        .downloaded_bytes
        .store(initial_done, Ordering::Relaxed);
    if let Ok(mut seg_guard) = ctx.metrics.segments.lock() {
        *seg_guard = pool.to_views();
    }
    ctx.db.replace_segments(&task.id, &pool.to_records(&task.id))?;

    let pool = Arc::new(Mutex::new(pool));
    let worker_count = task.max_connections.clamp(1, 64) as usize;
    let first_error: Arc<Mutex<Option<VeloceError>>> = Arc::new(Mutex::new(None));
    let internal_cancel = ctx.cancel.child_token();

    // Background checkpoint flusher (every 1.5s) to persist segment progress to SQLite
    let checkpoint_pool = Arc::clone(&pool);
    let checkpoint_db = Arc::clone(&ctx.db);
    let checkpoint_metrics = Arc::clone(&ctx.metrics);
    let checkpoint_task_id = task.id.clone();
    let checkpoint_cancel = internal_cancel.clone();
    let checkpoint_handle = tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_millis(1500));
        loop {
            tokio::select! {
                _ = checkpoint_cancel.cancelled() => break,
                _ = interval.tick() => {
                    let (records, views, done) = match checkpoint_pool.lock() {
                        Ok(g) => (g.to_records(&checkpoint_task_id), g.to_views(), g.total_downloaded()),
                        Err(_) => break,
                    };
                    checkpoint_metrics.downloaded_bytes.store(done, Ordering::Relaxed);
                    if let Ok(mut sg) = checkpoint_metrics.segments.lock() {
                        *sg = views;
                    }
                    let _ = checkpoint_db.replace_segments(&checkpoint_task_id, &records);
                }
            }
        }
    });

    let mut handles = Vec::with_capacity(worker_count);
    for _ in 0..worker_count {
        let pool_c = Arc::clone(&pool);
        let file_c = Arc::clone(&shared_file);
        let client_c = ctx.client.clone();
        let url_c = final_url.to_string();
        let headers_c = headers.clone();
        let global_lim = Arc::clone(&ctx.global_limiter);
        let metrics_c = Arc::clone(&ctx.metrics);
        let err_slot = Arc::clone(&first_error);
        let task_cancel = internal_cancel.clone();

        handles.push(tokio::spawn(async move {
            loop {
                if task_cancel.is_cancelled() {
                    break;
                }

                let work = {
                    let avg_spd = metrics_c.smoothed_speed_bps.load(Ordering::Relaxed);
                    match pool_c.lock() {
                        Ok(mut guard) => {
                            if guard.all_done() {
                                break;
                            }
                            guard.acquire_work(total_bytes, avg_spd)
                        }
                        Err(_) => break,
                    }
                };

                let Some((seg_idx, start_pos, initial_end, seg_cancel, is_race)) = work else {
                    // Wait briefly in case a peer worker fails or becomes stealable/raceable
                    tokio::select! {
                        _ = task_cancel.cancelled() => break,
                        _ = tokio::time::sleep(Duration::from_millis(200)) => {
                            let done = pool_c.lock().map(|g| g.all_done()).unwrap_or(true);
                            if done {
                                break;
                            }
                            continue;
                        }
                    }
                };

                metrics_c.active_connections.fetch_add(1, Ordering::Relaxed);
                let res = download_segment_with_retries(
                    &client_c,
                    &url_c,
                    &headers_c,
                    &file_c,
                    &pool_c,
                    seg_idx,
                    start_pos,
                    initial_end,
                    is_race,
                    &global_lim,
                    &metrics_c,
                    &task_cancel,
                    &seg_cancel,
                )
                .await;
                metrics_c.active_connections.fetch_sub(1, Ordering::Relaxed);

                match res {
                    Ok(()) => {}
                    Err(err) => {
                        if task_cancel.is_cancelled() || seg_cancel.is_cancelled() {
                            if !is_race {
                                if let Ok(mut g) = pool_c.lock() {
                                    g.mark_pending(seg_idx);
                                }
                            }
                            continue;
                        }
                        if is_race {
                            // Endgame race failure is non-fatal; original worker still owns the segment
                            continue;
                        }
                        if let Ok(mut g) = pool_c.lock() {
                            g.mark_pending(seg_idx);
                        }
                        if let Ok(mut slot) = err_slot.lock() {
                            if slot.is_none() {
                                *slot = Some(err);
                            }
                        }
                        task_cancel.cancel();
                        break;
                    }
                }
            }
        }));
    }

    for h in handles {
        let _ = h.await;
    }

    internal_cancel.cancel();
    let _ = checkpoint_handle.await;

    // Persist final segment snapshot
    if let Ok(guard) = pool.lock() {
        let done = guard.total_downloaded();
        ctx.metrics.downloaded_bytes.store(done, Ordering::Relaxed);
        if let Ok(mut sg) = ctx.metrics.segments.lock() {
            *sg = guard.to_views();
        }
        let _ = ctx.db.replace_segments(&task.id, &guard.to_records(&task.id));
    }

    if let Ok(mut slot) = first_error.lock() {
        if let Some(err) = slot.take() {
            return Err(err);
        }
    }

    if !ctx.cancel.is_cancelled() {
        let complete = pool.lock().map(|g| g.all_done()).unwrap_or(false);
        if !complete {
            return Err(VeloceError::Internal(
                "Segmented download exited before all segments completed".into(),
            ));
        }
    }

    // Flush file buffers to OS
    shared_file.sync_data()?;
    Ok(None)
}

#[allow(clippy::too_many_arguments)]
async fn download_segment_with_retries(
    client: &ProxyClient,
    url: &str,
    base_headers: &HeaderMap,
    file: &Arc<File>,
    pool: &Arc<Mutex<SegmentPool>>,
    seg_idx: u32,
    mut cursor: u64,
    mut current_end: u64,
    is_race: bool,
    global_limiter: &Arc<RateLimiter>,
    metrics: &Arc<LiveTaskMetrics>,
    task_cancel: &CancellationToken,
    seg_cancel: &CancellationToken,
) -> VeloceResult<()> {
    let mut attempt = 0u32;
    let initial_start = cursor;
    let mut is_full_contiguous = !is_race;
    let mut bytes_hashed = 0u64;
    let mut seg_hasher = Sha256::new();

    loop {
        if task_cancel.is_cancelled() || seg_cancel.is_cancelled() {
            return Ok(());
        }

        // Refresh dynamic end (may have been shrunk by work-stealing)
        if let Ok(g) = pool.lock() {
            if let Some(latest_end) = g.current_end_for(seg_idx) {
                current_end = latest_end;
            }
        }
        if cursor > current_end {
            let digest = if is_full_contiguous && cursor == initial_start {
                None
            } else if is_full_contiguous {
                Some(hex::encode(seg_hasher.finalize()))
            } else {
                None
            };
            if let Ok(mut g) = pool.lock() {
                g.mark_done(seg_idx, digest, is_race);
            }
            return Ok(());
        }

        let mut req_headers = base_headers.clone();
        let range_val = format!("bytes={cursor}-{current_end}");
        if let Ok(hv) = HeaderValue::from_str(&range_val) {
            req_headers.insert(RANGE, hv);
        }

        let resp_res = tokio::select! {
            _ = task_cancel.cancelled() => return Ok(()),
            _ = seg_cancel.cancelled() => return Ok(()),
            r = client.get(url).headers(req_headers).send() => r,
        };

        let resp = match resp_res {
            Ok(r) => r,
            Err(err) => {
                attempt += 1;
                if attempt > MAX_RETRIES_PER_SEGMENT {
                    return Err(VeloceError::Http(err));
                }
                is_full_contiguous = false;
                sleep_backoff(attempt, None, task_cancel, seg_cancel).await;
                continue;
            }
        };

        let status = resp.status();
        if status.as_u16() == 429 || status.is_server_error() {
            attempt += 1;
            if attempt > MAX_RETRIES_PER_SEGMENT {
                return Err(VeloceError::HttpStatus {
                    status: status.as_u16(),
                    message: status.canonical_reason().unwrap_or("Server error").into(),
                });
            }
            let retry_after = resp
                .headers()
                .get(RETRY_AFTER)
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .map(|secs| Duration::from_secs(secs.min(30)));
            is_full_contiguous = false;
            sleep_backoff(attempt, retry_after, task_cancel, seg_cancel).await;
            continue;
        }

        if status.as_u16() != 206 && !(cursor == 0 && status.as_u16() == 200) {
            return Err(VeloceError::HttpStatus {
                status: status.as_u16(),
                message: format!("Expected 206 Partial Content for range {range_val}"),
            });
        }

        let mut stream = resp.bytes_stream();
        let mut pending_buf: Vec<u8> = Vec::with_capacity(STREAM_WRITE_FLUSH_THRESHOLD + 16384);
        let mut pending_offset = cursor;
        let mut stream_err: Option<VeloceError> = None;

        while let Some(chunk_res) = tokio::select! {
            _ = task_cancel.cancelled() => None,
            _ = seg_cancel.cancelled() => None,
            item = stream.next() => item,
        } {
            let chunk = match chunk_res {
                Ok(c) => c,
                Err(e) => {
                    stream_err = Some(VeloceError::Http(e));
                    break;
                }
            };

            // Atomically claim slice within current work-stealing boundary so no peer steals our bytes
            let slice_len = match pool.lock() {
                Ok(mut g) => {
                    let (take, latest_end) = g.claim_bytes(seg_idx, cursor, chunk.len());
                    current_end = latest_end;
                    take
                }
                Err(_) => 0,
            };
            if slice_len == 0 {
                break;
            }
            let data = &chunk[..slice_len];

            // Enforce hierarchical token-bucket rate limits (global + task)
            if !global_limiter.acquire(slice_len as u64, task_cancel).await {
                break;
            }
            if !metrics.task_limiter.acquire(slice_len as u64, task_cancel).await {
                break;
            }

            if is_full_contiguous {
                seg_hasher.update(data);
                bytes_hashed += slice_len as u64;
            }
            pending_buf.extend_from_slice(data);
            cursor += slice_len as u64;

            if pending_buf.len() >= STREAM_WRITE_FLUSH_THRESHOLD || cursor > current_end {
                let write_bytes = std::mem::take(&mut pending_buf);
                let write_len = write_bytes.len() as u64;
                let write_off = pending_offset;
                let file_clone = Arc::clone(file);
                tokio::task::spawn_blocking(move || write_all_at(&file_clone, &write_bytes, write_off))
                    .await
                    .map_err(|e| VeloceError::Internal(format!("Write join error: {e}")))??;

                pending_offset = cursor;
                if let Ok(mut g) = pool.lock() {
                    g.advance_segment(seg_idx, cursor, write_len);
                    let total_done = g.total_downloaded();
                    metrics.downloaded_bytes.store(total_done, Ordering::Relaxed);
                }
            }

            if cursor > current_end {
                break;
            }
        }

        // Flush remaining buffered bytes
        if !pending_buf.is_empty() {
            let write_len = pending_buf.len() as u64;
            let write_off = pending_offset;
            let file_clone = Arc::clone(file);
            tokio::task::spawn_blocking(move || write_all_at(&file_clone, &pending_buf, write_off))
                .await
                .map_err(|e| VeloceError::Internal(format!("Write join error: {e}")))??;
            if let Ok(mut g) = pool.lock() {
                g.advance_segment(seg_idx, cursor, write_len);
                let total_done = g.total_downloaded();
                metrics.downloaded_bytes.store(total_done, Ordering::Relaxed);
            }
        }

        if task_cancel.is_cancelled() || seg_cancel.is_cancelled() {
            return Ok(());
        }

        if let Some(err) = stream_err {
            attempt += 1;
            if attempt > MAX_RETRIES_PER_SEGMENT {
                return Err(err);
            }
            is_full_contiguous = false;
            sleep_backoff(attempt, None, task_cancel, seg_cancel).await;
            continue;
        }

        if cursor > current_end {
            // Only store chunk_sha256 if this worker streamed the exact full [start..=end] of the segment
            let digest = if is_full_contiguous {
                let exact_match = pool
                    .lock()
                    .ok()
                    .and_then(|g| {
                        g.segments
                            .iter()
                            .find(|s| s.idx == seg_idx)
                            .map(|s| s.start == initial_start && bytes_hashed == (s.end - s.start + 1))
                    })
                    .unwrap_or(false);
                if exact_match {
                    Some(hex::encode(seg_hasher.finalize()))
                } else {
                    None
                }
            } else {
                None
            };
            if let Ok(mut g) = pool.lock() {
                g.mark_done(seg_idx, digest, is_race);
                let total_done = g.total_downloaded();
                metrics.downloaded_bytes.store(total_done, Ordering::Relaxed);
            }
            return Ok(());
        }

        // Server closed connection early; retry from `cursor`
        attempt += 1;
        if attempt > MAX_RETRIES_PER_SEGMENT {
            return Err(VeloceError::Internal(format!(
                "Segment {seg_idx} truncated early at byte {cursor}/{current_end}"
            )));
        }
        is_full_contiguous = false;
        sleep_backoff(attempt, None, task_cancel, seg_cancel).await;
    }
}

/// Single-connection fallback for non-resumable or unknown-length streams.
/// Computes SHA-256 incrementally in a single pass with zero extra disk read.
async fn run_single_stream_download(
    _task: &TaskRecord,
    final_url: &str,
    headers: &HeaderMap,
    part_path: &Path,
    ctx: &HttpDownloadContext,
) -> VeloceResult<Option<String>> {
    ctx.metrics.active_connections.store(1, Ordering::Relaxed);
    let resp = tokio::select! {
        _ = ctx.cancel.cancelled() => {
            ctx.metrics.active_connections.store(0, Ordering::Relaxed);
            return Ok(None);
        }
        r = ctx.client.get(final_url).headers(headers.clone()).send() => r?,
    };
    if !resp.status().is_success() {
        ctx.metrics.active_connections.store(0, Ordering::Relaxed);
        return Err(VeloceError::HttpStatus {
            status: resp.status().as_u16(),
            message: resp.status().canonical_reason().unwrap_or("HTTP error").into(),
        });
    }

    let file = Arc::new(
        OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(part_path)?,
    );

    let mut stream = resp.bytes_stream();
    let mut offset = 0u64;
    let mut hasher = Sha256::new();

    while let Some(chunk_res) = tokio::select! {
        _ = ctx.cancel.cancelled() => None,
        item = stream.next() => item,
    } {
        let chunk = chunk_res?;
        let len = chunk.len() as u64;
        if !ctx.global_limiter.acquire(len, &ctx.cancel).await {
            break;
        }
        if !ctx.metrics.task_limiter.acquire(len, &ctx.cancel).await {
            break;
        }
        hasher.update(&chunk);
        let bytes = chunk.to_vec();
        let write_off = offset;
        let file_clone = Arc::clone(&file);
        tokio::task::spawn_blocking(move || write_all_at(&file_clone, &bytes, write_off))
            .await
            .map_err(|e| VeloceError::Internal(format!("Stream write join error: {e}")))??;
        offset += len;
        ctx.metrics.downloaded_bytes.store(offset, Ordering::Relaxed);
    }

    ctx.metrics.active_connections.store(0, Ordering::Relaxed);
    file.sync_data()?;
    if ctx.cancel.is_cancelled() {
        Ok(None)
    } else {
        Ok(Some(hex::encode(hasher.finalize())))
    }
}

/// Verify segment-level SHA-256 hashes (for segments with recorded incremental digests)
/// while simultaneously computing the full-file SHA-256 in a single sequential read pass.
fn verify_and_hash_part(part_path: &Path, segments: &[SegmentRecord]) -> VeloceResult<String> {
    let mut file = File::open(part_path)?;
    let mut full_hasher = Sha256::new();

    // Sort segments by start_byte to verify in one streaming pass
    let mut sorted = segments.to_vec();
    sorted.sort_by_key(|s| s.start_byte);

    let mut expected_map: HashMap<u64, (u64, String)> = HashMap::new();
    for seg in &sorted {
        if let Some(ref digest) = seg.chunk_sha256 {
            expected_map.insert(seg.start_byte, (seg.end_byte, digest.clone()));
        }
    }

    let mut buf = vec![0u8; 128 * 1024];
    let mut offset = 0u64;
    let mut active_seg: Option<(u64, String, Sha256)> = None;

    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        let slice = &buf[..n];
        full_hasher.update(slice);

        let mut pos = 0usize;
        while pos < n {
            let cur_off = offset + pos as u64;
            if active_seg.is_none() {
                if let Some((end_byte, exp_digest)) = expected_map.get(&cur_off) {
                    active_seg = Some((*end_byte, exp_digest.clone(), Sha256::new()));
                }
            }

            if let Some((end_byte, ref exp_digest, ref mut seg_hasher)) = active_seg {
                let remaining_in_seg = (end_byte - cur_off + 1) as usize;
                let take = remaining_in_seg.min(n - pos);
                seg_hasher.update(&slice[pos..pos + take]);
                pos += take;

                if cur_off + take as u64 > end_byte {
                    let actual = hex::encode(seg_hasher.clone().finalize());
                    if actual != *exp_digest {
                        return Err(VeloceError::IntegrityFailed(format!(
                            "Segment ending at byte {end_byte} hash mismatch (expected {exp_digest}, got {actual})"
                        )));
                    }
                    active_seg = None;
                }
            } else {
                // Skip ahead to next segment boundary inside this buffer or consume buffer
                let next_boundary = expected_map
                    .keys()
                    .filter(|&&k| k > cur_off && k < offset + n as u64)
                    .min()
                    .copied();
                if let Some(nb) = next_boundary {
                    pos = (nb - offset) as usize;
                } else {
                    break;
                }
            }
        }

        offset += n as u64;
    }

    Ok(hex::encode(full_hasher.finalize()))
}

async fn sleep_backoff(
    attempt: u32,
    explicit: Option<Duration>,
    task_cancel: &CancellationToken,
    seg_cancel: &CancellationToken,
) {
    let dur = explicit.unwrap_or_else(|| {
        let ms = 400u64.saturating_mul(1u64 << attempt.min(5));
        Duration::from_millis(ms.min(8000))
    });
    tokio::select! {
        _ = task_cancel.cancelled() => {}
        _ = seg_cancel.cancelled() => {}
        _ = tokio::time::sleep(dur) => {}
    }
}

#[cfg(windows)]
fn write_all_at(file: &File, mut buf: &[u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::windows::fs::FileExt;
    while !buf.is_empty() {
        let n = file.seek_write(buf, offset)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "Failed to write full buffer to .vpart file",
            ));
        }
        buf = &buf[n..];
        offset += n as u64;
    }
    Ok(())
}

#[cfg(unix)]
fn write_all_at(file: &File, mut buf: &[u8], mut offset: u64) -> std::io::Result<()> {
    use std::os::unix::fs::FileExt;
    while !buf.is_empty() {
        let n = file.write_at(buf, offset)?;
        if n == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::WriteZero,
                "Failed to write full buffer to .vpart file",
            ));
        }
        buf = &buf[n..];
        offset += n as u64;
    }
    Ok(())
}
