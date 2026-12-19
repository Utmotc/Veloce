use crate::db::Database;
use crate::engine::http::downloader::LiveTaskMetrics;
use crate::error::{VeloceError, VeloceResult};
use crate::types::{
    BtConfig, BtFileEntry, BtLiveStats, BtProbeResult, BtTaskOptions, TaskRecord, TaskStatus,
};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use librqbit::{
    torrent_from_bytes, AddTorrent, AddTorrentOptions, AddTorrentResponse, DhtSessionConfig,
    ListenerOptions, Session, SessionOptions,
};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};

const MAGNET_PROBE_TIMEOUT_SECS: u64 = 25;

pub fn is_magnet_uri(input: &str) -> bool {
    input.trim().to_ascii_lowercase().starts_with("magnet:?")
}

pub fn is_torrent_path(input: &str) -> bool {
    let trimmed = input.trim().trim_matches('"');
    trimmed.to_ascii_lowercase().ends_with(".torrent") && Path::new(trimmed).is_file()
}

/// Offline bencode `.torrent` metadata parser (zero network required).
pub fn parse_torrent_bytes(bytes: &[u8]) -> VeloceResult<BtProbeResult> {
    let meta = torrent_from_bytes(bytes)
        .map_err(|e| VeloceError::InvalidInput(format!("解析 .torrent 种子失败: {e}")))?;
    let info_hash = meta.info_hash.as_string();

    let mut trackers = Vec::new();
    for tr in meta.iter_announce() {
        let s = String::from_utf8_lossy(tr.as_ref()).trim().to_string();
        if !s.is_empty() && !trackers.contains(&s) {
            trackers.push(s);
        }
    }

    let info = meta
        .info
        .data
        .validate()
        .map_err(|e| VeloceError::InvalidInput(format!("校验 .torrent 元数据失败: {e}")))?;
    let name = info
        .name()
        .map(std::borrow::Cow::into_owned)
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| info_hash.clone());

    let mut files = Vec::new();
    let mut total_bytes = 0u64;
    for (idx, fd) in info.iter_file_details().enumerate() {
        let path_str = fd.filename.to_string();
        let len = fd.len;
        total_bytes = total_bytes.saturating_add(len);
        files.push(BtFileEntry {
            index: idx,
            path: path_str,
            size: len,
            selected: true,
        });
    }

    Ok(BtProbeResult {
        source_kind: "torrent".to_string(),
        info_hash,
        name,
        total_bytes,
        files,
        trackers,
    })
}

pub struct BtEngine {
    default_download_dir: PathBuf,
    session: OnceCell<Arc<Session>>,
}

impl BtEngine {
    pub fn new(default_download_dir: PathBuf) -> Self {
        Self {
            default_download_dir,
            session: OnceCell::new(),
        }
    }

    /// Lazily initialize the `librqbit` Session only when a BT task or magnet probe is requested,
    /// keeping idle RAM low when BitTorrent is not used.
    async fn ensure_session(&self, cfg: &BtConfig) -> VeloceResult<Arc<Session>> {
        let session = self
            .session
            .get_or_try_init(|| async {
                let mut tracker_set = HashSet::new();
                for t in &cfg.trackers {
                    if let Ok(u) = url::Url::parse(t.trim()) {
                        tracker_set.insert(u);
                    }
                }
                let listen_port = cfg.listen_port;
                let opts = SessionOptions {
                    dht: if cfg.enable_dht {
                        Some(DhtSessionConfig {
                            bootstrap_addrs: None,
                            port: None,
                            persistence: None,
                        })
                    } else {
                        None
                    },
                    listen: Some(ListenerOptions {
                        listen_addr: SocketAddr::from(([0, 0, 0, 0], listen_port)),
                        ..Default::default()
                    }),
                    persistence: None,
                    trackers: tracker_set,
                    client_name_and_version: Some(format!("Veloce {}", env!("CARGO_PKG_VERSION"))),
                    ..Default::default()
                };

                info!(port = listen_port, dht = cfg.enable_dht, "Initializing lazy librqbit BT session");
                Session::new_with_opts(self.default_download_dir.clone(), opts)
                    .await
                    .map_err(|e| VeloceError::Internal(format!("初始化 BitTorrent 引擎失败: {e}")))
            })
            .await?;
        Ok(Arc::clone(session))
    }

    pub async fn probe_bt(
        &self,
        source: &str,
        cfg: &BtConfig,
    ) -> VeloceResult<BtProbeResult> {
        let trimmed = source.trim().trim_matches('"');
        if is_torrent_path(trimmed) {
            let bytes = std::fs::read(trimmed)?;
            return parse_torrent_bytes(&bytes);
        }

        if !is_magnet_uri(trimmed) {
            return Err(VeloceError::InvalidUrl(format!(
                "无效的磁力链接或 .torrent 路径: {trimmed}"
            )));
        }

        let session = self.ensure_session(cfg).await?;
        let add_opts = AddTorrentOptions {
            list_only: true,
            trackers: if cfg.trackers.is_empty() {
                None
            } else {
                Some(cfg.trackers.clone())
            },
            ..Default::default()
        };

        let resp = tokio::time::timeout(
            Duration::from_secs(MAGNET_PROBE_TIMEOUT_SECS),
            session.add_torrent(AddTorrent::from_url(trimmed), Some(add_opts)),
        )
        .await
        .map_err(|_| VeloceError::Network("获取磁力元数据超时（DHT/Tracker 暂无响应）".into()))?
        .map_err(|e| VeloceError::Network(format!("解析磁力链接失败: {e}")))?;

        match resp {
            AddTorrentResponse::ListOnly(list) => {
                let info_hash = list.info_hash.as_string();
                let name = list
                    .info
                    .name()
                    .map(std::borrow::Cow::into_owned)
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| info_hash.clone());
                let mut files = Vec::new();
                let mut total_bytes = 0u64;
                for (idx, fd) in list.info.iter_file_details().enumerate() {
                    let len = fd.len;
                    total_bytes = total_bytes.saturating_add(len);
                    files.push(BtFileEntry {
                        index: idx,
                        path: fd.filename.to_string(),
                        size: len,
                        selected: true,
                    });
                }
                Ok(BtProbeResult {
                    source_kind: "magnet".to_string(),
                    info_hash,
                    name,
                    total_bytes,
                    files,
                    trackers: cfg.trackers.clone(),
                })
            }
            _ => Err(VeloceError::Internal("意外的 BitTorrent 预解析响应".into())),
        }
    }

    pub async fn run_bt_task(
        &self,
        mut task: TaskRecord,
        cfg: BtConfig,
        db: Arc<Database>,
        metrics: Arc<LiveTaskMetrics>,
        cancel: CancellationToken,
    ) -> VeloceResult<TaskRecord> {
        let bt_opts: BtTaskOptions = task
            .metadata_json
            .as_deref()
            .and_then(|s| serde_json::from_str(s).ok())
            .unwrap_or_else(|| BtTaskOptions {
                stop_seeding_on_complete: cfg.stop_seeding_on_complete,
                max_seed_ratio: cfg.max_seed_ratio,
                trackers: cfg.trackers.clone(),
                ..Default::default()
            });

        task.status = TaskStatus::Running;
        task.error_code = None;
        task.error_message = None;
        task.updated_at = chrono::Utc::now().timestamp_millis();
        db.update_task(&task)?;

        let session = match self.ensure_session(&cfg).await {
            Ok(s) => s,
            Err(e) => {
                return mark_bt_failed(&db, task, &metrics, e);
            }
        };

        let add_source = if let Some(b64) = bt_opts
            .torrent_bytes_b64
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            match BASE64.decode(b64.trim()) {
                Ok(bytes) => AddTorrent::from_bytes(bytes),
                Err(e) => {
                    return mark_bt_failed(
                        &db,
                        task,
                        &metrics,
                        VeloceError::InvalidInput(format!("种子数据解码失败: {e}")),
                    );
                }
            }
        } else if is_torrent_path(&task.url) {
            match std::fs::read(task.url.trim().trim_matches('"')) {
                Ok(bytes) => AddTorrent::from_bytes(bytes),
                Err(e) => return mark_bt_failed(&db, task, &metrics, VeloceError::Io(e)),
            }
        } else {
            AddTorrent::from_url(task.url.trim())
        };

        let mut merged_trackers = cfg.trackers.clone();
        for tr in &bt_opts.trackers {
            let t = tr.trim();
            if !t.is_empty() && !merged_trackers.iter().any(|x| x == t) {
                merged_trackers.push(t.to_string());
            }
        }

        let only_files = if bt_opts.selected_files.is_empty() {
            None
        } else {
            Some(bt_opts.selected_files.clone())
        };

        std::fs::create_dir_all(&task.save_dir)?;
        let add_opts = AddTorrentOptions {
            paused: false,
            overwrite: true,
            only_files,
            output_folder: Some(task.save_dir.clone()),
            trackers: if merged_trackers.is_empty() {
                None
            } else {
                Some(merged_trackers)
            },
            ..Default::default()
        };

        let added = match session.add_torrent(add_source, Some(add_opts)).await {
            Ok(resp) => resp,
            Err(e) => {
                return mark_bt_failed(
                    &db,
                    task,
                    &metrics,
                    VeloceError::Network(format!("启动 BT 任务失败: {e}")),
                );
            }
        };

        let Some(handle) = added.into_handle() else {
            return mark_bt_failed(
                &db,
                task,
                &metrics,
                VeloceError::Internal("未能获取 BitTorrent 任务句柄".into()),
            );
        };

        if let Some(name) = handle.name().filter(|s| !s.trim().is_empty()) {
            task.filename = name;
            let _ = db.update_task(&task);
        }

        let mut last_db_sync = std::time::Instant::now();
        loop {
            if cancel.is_cancelled() {
                if let Err(e) = session.pause(&handle).await {
                    warn!(task_id = %task.id, error = %e, "Failed to pause BT handle");
                }
                task.status = TaskStatus::Paused;
                task.downloaded_bytes = metrics.downloaded_bytes.load(Ordering::Relaxed);
                task.updated_at = chrono::Utc::now().timestamp_millis();
                metrics.active_connections.store(0, Ordering::Relaxed);
                let _ = db.update_task(&task);
                return Ok(task);
            }

            let stats = handle.stats();
            if let Some(err_msg) = stats.error {
                return mark_bt_failed(&db, task, &metrics, VeloceError::Network(err_msg));
            }

            metrics
                .downloaded_bytes
                .store(stats.progress_bytes, Ordering::Relaxed);
            if stats.total_bytes > 0 {
                metrics
                    .total_bytes
                    .store(stats.total_bytes, Ordering::Relaxed);
                task.total_bytes = Some(stats.total_bytes);
            }
            task.downloaded_bytes = stats.progress_bytes;

            let (peers_connected, peers_seen, down_bps, up_bps) = match stats.live {
                Some(ref live) => (
                    live.snapshot.peer_stats.live,
                    live.snapshot.peer_stats.seen,
                    (live.download_speed.mbps * 1024.0 * 1024.0).max(0.0) as u64,
                    (live.upload_speed.mbps * 1024.0 * 1024.0).max(0.0) as u64,
                ),
                None => (0, 0, 0, 0),
            };

            let seed_ratio = if stats.progress_bytes > 0 {
                stats.uploaded_bytes as f32 / stats.progress_bytes as f32
            } else {
                0.0
            };

            metrics
                .active_connections
                .store(peers_connected, Ordering::Relaxed);
            metrics
                .smoothed_speed_bps
                .store(down_bps, Ordering::Relaxed);
            if let Ok(mut guard) = metrics.bt_stats.lock() {
                *guard = Some(BtLiveStats {
                    peers_connected,
                    peers_seen,
                    upload_bps: up_bps,
                    uploaded_bytes: stats.uploaded_bytes,
                    seed_ratio,
                });
            }

            if stats.finished {
                let reached_ratio = bt_opts.max_seed_ratio > 0.0
                    && seed_ratio >= bt_opts.max_seed_ratio;
                if bt_opts.stop_seeding_on_complete || reached_ratio {
                    let _ = session.pause(&handle).await;
                    let now = chrono::Utc::now().timestamp_millis();
                    task.status = TaskStatus::Completed;
                    task.updated_at = now;
                    task.completed_at = Some(now);
                    metrics.active_connections.store(0, Ordering::Relaxed);
                    metrics.smoothed_speed_bps.store(0, Ordering::Relaxed);
                    db.update_task(&task)?;
                    return Ok(task);
                }
            }

            if last_db_sync.elapsed() >= Duration::from_secs(2) {
                task.updated_at = chrono::Utc::now().timestamp_millis();
                let _ = db.update_task(&task);
                last_db_sync = std::time::Instant::now();
            }

            tokio::select! {
                _ = cancel.cancelled() => continue,
                _ = tokio::time::sleep(Duration::from_millis(500)) => {}
            }
        }
    }

    pub async fn shutdown(&self) {
        if let Some(session) = self.session.get() {
            session.stop().await;
        }
    }
}

fn mark_bt_failed(
    db: &Arc<Database>,
    mut task: TaskRecord,
    metrics: &Arc<LiveTaskMetrics>,
    err: VeloceError,
) -> VeloceResult<TaskRecord> {
    task.status = TaskStatus::Failed;
    task.error_code = Some("bt_error".to_string());
    task.error_message = Some(err.to_string());
    task.downloaded_bytes = metrics.downloaded_bytes.load(Ordering::Relaxed);
    task.updated_at = chrono::Utc::now().timestamp_millis();
    metrics.active_connections.store(0, Ordering::Relaxed);
    let _ = db.update_task(&task);
    Err(err)
}
