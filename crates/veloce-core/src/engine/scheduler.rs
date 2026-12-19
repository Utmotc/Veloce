use crate::automation::trigger_task_event;
use crate::config::{normalize_display_path, AppPaths};
use crate::db::Database;
use crate::diagnostics::export_diagnostics_zip as export_diag_zip;
use crate::engine::bt::{is_magnet_uri, is_torrent_path, parse_torrent_bytes, BtEngine};
use crate::engine::http::downloader::{run_http_task, HttpDownloadContext, LiveTaskMetrics};
use crate::engine::http::probe::{build_headers, probe_url as http_probe_url};
use crate::engine::http::rate_limit::RateLimiter;
use crate::engine::media::{
    detect_ffmpeg, download_managed_ffmpeg, probe_media, run_media_task, uninstall_managed_ffmpeg,
    MediaDownloadContext,
};
use crate::engine::schedule::evaluate_active_schedule;
use crate::error::{VeloceError, VeloceResult};
use crate::extensions::{extract_first_url, ExtensionManager};
use crate::extract::{extract_archive, is_supported_archive};
use crate::naming::{
    apply_batch_template, classify_directory, filename_from_url, resolve_filename,
    validate_explicit_basename,
};
use crate::network::mirror::{
    benchmark_mirrors, candidate_urls_for_download, DEFAULT_GITHUB_TEST_URL,
};
use crate::network::proxy::{
    build_http_client, detect_system_proxy as os_detect_system_proxy, ProxyClient, ProxyScope,
};
use crate::types::{
    AppInfo, BatchCreateRequest, BatchPreviewItem, BtProbeResult, CategoryRule, CreateTaskRequest,
    DbIntegrityReport, DiagnosticExportResult, ExtractResult, FfmpegStatus, GlobalSnapshot,
    HashAlgorithm, HashVerifyResult, InstalledExtension, MirrorBenchmarkResult, Preferences,
    ProbeResult, ResolvedItem, ResolvedResource, SaveVaultAccountRequest, SegmentProgressView,
    SpeedSchedule, TaskProtocol, TaskRecord, TaskStatus, TaskView, UpdateCheckResult,
    UpdateProgressEvent, VaultAccountSummary, VaultSecret,
};
use crate::updater::{
    check_for_updates_with_options, download_and_verify_update_with_progress,
};
use crate::vault::CredentialVault;
use crate::verify::{atomic_exclusive_rename, compute_file_hash};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use uuid::Uuid;

const SPEED_HISTORY_LEN: usize = 60;
const TICK_INTERVAL_MS: u64 = 250;
const SCHEDULE_EVAL_EVERY_TICKS: u64 = 20; // every ~5 seconds

struct LiveTaskHandle {
    cancel: CancellationToken,
    finish_token: CancellationToken,
    metrics: Arc<LiveTaskMetrics>,
}

pub struct VeloceEngine {
    _writer_lock: std::fs::File,
    runtime: tokio::runtime::Handle,
    paths: AppPaths,
    db: Arc<Database>,
    vault: Arc<CredentialVault>,
    extensions: Arc<ExtensionManager>,
    bt: Arc<BtEngine>,
    download_client: ProxyClient,
    update_client: ProxyClient,
    global_limiter: Arc<RateLimiter>,
    prefs: RwLock<Preferences>,
    mirror_benchmarks: RwLock<Vec<MirrorBenchmarkResult>>,
    active_schedule_name: RwLock<Option<String>>,
    live_tasks: RwLock<HashMap<String, LiveTaskHandle>>,
    speed_history: RwLock<VecDeque<u64>>,
    snapshot_tx: broadcast::Sender<GlobalSnapshot>,
    shutdown_token: CancellationToken,
    min_split_bytes: Option<u64>,
    api_bound_port: RwLock<Option<u16>>,
    last_extension_seen_at: AtomicI64,
}

fn trash_with_retry(path: &Path) -> Result<(), String> {
    let mut last_err = String::new();
    for attempt in 0..8 {
        match trash::delete(path) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = e.to_string();
                if !path.exists() {
                    return Ok(());
                }
                if attempt < 7 {
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
    }
    Err(last_err)
}

impl VeloceEngine {
    pub fn start(paths: AppPaths) -> VeloceResult<Arc<Self>> {
        Self::start_with_options(paths, None)
    }

    pub fn start_with_options(
        paths: AppPaths,
        min_split_bytes: Option<u64>,
    ) -> VeloceResult<Arc<Self>> {
        let runtime = tokio::runtime::Handle::try_current().map_err(|e| {
            VeloceError::Internal(format!("Tokio runtime is required to start VeloceEngine: {e}"))
        })?;
        // Only one scheduler may recover and dispatch tasks in this data directory.
        let writer = std::fs::OpenOptions::new().read(true).write(true).create(true)
            .truncate(false).open(paths.data_dir.join("engine.lock"))?;
        writer.try_lock().map_err(|e| VeloceError::InvalidState(format!(
            "此数据目录已有下载引擎运行或无法加锁，请使用正在运行的本地服务 ({e})"
        )))?;
        let db = Arc::new(Database::open(&paths.db_path)?);
        let vault = Arc::new(CredentialVault::open(Arc::clone(&db), &paths.data_dir)?);
        let extensions = Arc::new(ExtensionManager::new(
            Arc::clone(&db),
            Arc::clone(&vault),
            &paths.data_dir,
        )?);
        let recovered = db.recover_interrupted_tasks()?;
        if recovered > 0 {
            info!(recovered, "Recovered interrupted tasks to paused state");
        }

        let prefs = db.load_preferences()?;
        let bt = Arc::new(BtEngine::new(PathBuf::from(&prefs.default_download_dir)));
        let global_limiter = Arc::new(RateLimiter::new(prefs.global_speed_limit_bps));
        let download_client = ProxyClient::new(prefs.proxy.clone(), ProxyScope::Download)?;
        let update_client = ProxyClient::new(prefs.proxy.clone(), ProxyScope::Update)?;

        let (snapshot_tx, _) = broadcast::channel(32);
        let mut history = VecDeque::with_capacity(SPEED_HISTORY_LEN);
        for _ in 0..SPEED_HISTORY_LEN {
            history.push_back(0);
        }

        let engine = Arc::new(Self {
            _writer_lock: writer,
            runtime,
            paths,
            db,
            vault,
            extensions,
            bt,
            download_client,
            update_client,
            global_limiter,
            prefs: RwLock::new(prefs),
            mirror_benchmarks: RwLock::new(Vec::new()),
            active_schedule_name: RwLock::new(None),
            live_tasks: RwLock::new(HashMap::new()),
            speed_history: RwLock::new(history),
            snapshot_tx,
            shutdown_token: CancellationToken::new(),
            min_split_bytes,
            api_bound_port: RwLock::new(None),
            last_extension_seen_at: AtomicI64::new(0),
        });

        engine.apply_speed_schedule();
        engine.spawn_ticker();
        engine.dispatch_queued();
        Ok(engine)
    }

    pub fn set_api_bound_port(&self, port: Option<u16>) {
        if let Ok(mut g) = self.api_bound_port.write() {
            *g = port;
        }
    }

    pub fn mark_extension_seen(&self) {
        let now_sec = chrono::Utc::now().timestamp();
        self.last_extension_seen_at.store(now_sec, Ordering::Relaxed);
    }

    pub fn is_extension_connected(&self) -> bool {
        let last = self.last_extension_seen_at.load(Ordering::Relaxed);
        if last <= 0 {
            return false;
        }
        chrono::Utc::now().timestamp().saturating_sub(last) <= 90
    }

    pub fn app_info(&self) -> AppInfo {
        let api_bound_port = self.api_bound_port.read().ok().and_then(|g| *g);
        AppInfo {
            version: env!("CARGO_PKG_VERSION").to_string(),
            portable_mode: self.paths.portable_mode,
            data_dir: normalize_display_path(&self.paths.data_dir),
            db_path: normalize_display_path(&self.paths.db_path),
            api_bound_port,
            extension_connected: self.is_extension_connected(),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<GlobalSnapshot> {
        self.snapshot_tx.subscribe()
    }

    pub fn preferences(&self) -> Preferences {
        self.prefs
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| crate::config::default_preferences())
    }

    pub fn update_preferences(self: &Arc<Self>, mut next: Preferences) -> VeloceResult<Preferences> {
        next.max_concurrent_tasks = next.max_concurrent_tasks.clamp(1, 16);
        next.default_connections = next.default_connections.clamp(1, 64);
        if next.default_download_dir.trim().is_empty() {
            next.default_download_dir = normalize_display_path(&crate::config::default_download_dir());
        }
        self.db.save_preferences(&next)?;
        self.download_client.update_config(next.proxy.clone());
        self.update_client.update_config(next.proxy.clone());
        if let Ok(mut g) = self.prefs.write() {
            *g = next.clone();
        }
        self.apply_speed_schedule();
        self.dispatch_queued();
        self.emit_snapshot();
        Ok(next)
    }

    fn current_download_client(&self) -> reqwest::Client {
        self.download_client.current()
    }

    fn current_update_client(&self) -> reqwest::Client {
        self.update_client.current()
    }

    pub fn apply_speed_schedule(&self) {
        let prefs = self.preferences();
        let schedules = self.db.list_speed_schedules().unwrap_or_default();
        let now = chrono::Local::now();
        if let Some(active) = evaluate_active_schedule(&schedules, now) {
            self.global_limiter.set_limit(active.download_bps);
            if let Ok(mut g) = self.active_schedule_name.write() {
                *g = Some(active.name.clone());
            }
        } else {
            self.global_limiter.set_limit(prefs.global_speed_limit_bps);
            if let Ok(mut g) = self.active_schedule_name.write() {
                *g = None;
            }
        }
    }

    pub fn list_speed_schedules(&self) -> VeloceResult<Vec<SpeedSchedule>> {
        self.db.list_speed_schedules()
    }

    pub fn save_speed_schedule(&self, mut schedule: SpeedSchedule) -> VeloceResult<SpeedSchedule> {
        if schedule.id.trim().is_empty() {
            schedule.id = format!("sch-{}", Uuid::now_v7());
        }
        self.db.upsert_speed_schedule(&schedule)?;
        self.apply_speed_schedule();
        self.emit_snapshot();
        Ok(schedule)
    }

    pub fn delete_speed_schedule(&self, id: &str) -> VeloceResult<()> {
        self.db.delete_speed_schedule(id)?;
        self.apply_speed_schedule();
        self.emit_snapshot();
        Ok(())
    }

    pub fn detect_system_proxy(&self) -> Option<String> {
        os_detect_system_proxy()
    }

    pub fn get_mirror_benchmarks(&self) -> Vec<MirrorBenchmarkResult> {
        self.mirror_benchmarks
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub async fn benchmark_github_mirrors(
        &self,
        test_url: Option<String>,
    ) -> VeloceResult<Vec<MirrorBenchmarkResult>> {
        let prefs = self.preferences();
        let probe_client = build_http_client(&prefs.proxy, ProxyScope::MirrorProbe)?;
        let url = test_url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| DEFAULT_GITHUB_TEST_URL.to_string());
        let results = benchmark_mirrors(&probe_client, &prefs.github_mirror.mirrors, &url).await;
        if let Ok(mut g) = self.mirror_benchmarks.write() {
            *g = results.clone();
        }
        Ok(results)
    }

    pub fn check_db_integrity(&self) -> VeloceResult<DbIntegrityReport> {
        self.db.check_integrity(&self.paths.db_path)
    }

    pub fn export_diagnostics_zip(
        &self,
        target_dir: Option<PathBuf>,
    ) -> VeloceResult<DiagnosticExportResult> {
        let dir = target_dir.unwrap_or_else(|| self.paths.data_dir.clone());
        let prefs = self.preferences();
        export_diag_zip(&self.paths, &self.db, &prefs, &dir)
    }

    pub fn paths(&self) -> &AppPaths {
        &self.paths
    }

    pub fn list_category_rules(&self) -> VeloceResult<Vec<CategoryRule>> {
        self.db.list_category_rules()
    }

    pub fn save_category_rule(&self, mut rule: CategoryRule) -> VeloceResult<CategoryRule> {
        if rule.id.trim().is_empty() {
            rule.id = format!("cat-{}", Uuid::now_v7());
        }
        self.db.upsert_category_rule(&rule)?;
        Ok(rule)
    }

    pub fn delete_category_rule(&self, id: &str) -> VeloceResult<()> {
        self.db.delete_category_rule(id)
    }

    pub async fn resolve_input(
        &self,
        raw_input: &str,
        custom_headers: Option<&HashMap<String, String>>,
        referer: Option<&str>,
    ) -> VeloceResult<ResolvedResource> {
        let trimmed = raw_input.trim();
        if trimmed.is_empty() {
            return Err(VeloceError::InvalidInput("输入内容不能为空".into()));
        }

        // 1. Check BitTorrent magnet URI or local .torrent file path
        if is_magnet_uri(trimmed) || is_torrent_path(trimmed) {
            let prefs = self.preferences();
            let bt_probe = self.bt.probe_bt(trimmed, &prefs.bt).await?;
            return Ok(ResolvedResource {
                source: "bt".to_string(),
                extension_id: None,
                title: bt_probe.name.clone(),
                items: vec![ResolvedItem {
                    name: bt_probe.name.clone(),
                    url: trimmed.trim_matches('"').to_string(),
                    size: Some(bt_probe.total_bytes),
                    headers: HashMap::new(),
                    referer: None,
                    mime_type: Some("application/x-bittorrent".to_string()),
                    protocol: Some(TaskProtocol::Bt),
                    selected_by_default: Some(true),
                }],
                media: None,
                bt: Some(bt_probe),
                note: None,
            });
        }

        // 2. Check enabled JS extensions first (skip github-release resolver for direct asset/archive URLs)
        let direct_gh = is_direct_github_download_url(trimmed);
        if let Some((ext, payload)) = self.extensions.match_input(trimmed)? {
            let skip_for_direct = direct_gh && ext.manifest.id == "veloce.github-release";
            if !skip_for_direct {
                let client = self.current_download_client();
                match self
                    .extensions
                    .resolve_with_extension(&ext, payload, client)
                    .await
                {
                    Ok(res) => return Ok(res),
                    Err(err) => {
                        if let Some(fallback_url) = extract_first_url(trimmed) {
                            if fallback_url.starts_with("http://") || fallback_url.starts_with("https://") {
                                warn!(
                                    extension = %ext.manifest.id,
                                    error = %err,
                                    "Extension resolve failed, falling back to direct HTTP probe"
                                );
                            } else {
                                return Err(err);
                            }
                        } else {
                            return Err(err);
                        }
                    }
                }
            }
        }

        // 2. Extract URL if user pasted descriptive text containing a link
        let target_url = extract_first_url(trimmed).unwrap_or_else(|| trimmed.to_string());
        let prefs = self.preferences();
        let client = self.current_download_client();

        // 3. Detect HLS / DASH stream manifests natively
        if let Some(media) = probe_media(
            &client,
            &target_url,
            custom_headers,
            referer,
            &prefs.user_agent,
            &self.paths.data_dir,
        )
        .await?
        {
            let mut headers = HashMap::new();
            if let Some(h) = custom_headers {
                headers = h.clone();
            }
            return Ok(ResolvedResource {
                source: "media".to_string(),
                extension_id: None,
                title: media.title.clone(),
                items: vec![ResolvedItem {
                    name: media.suggested_filename.clone(),
                    url: media.final_url.clone(),
                    size: None,
                    headers,
                    referer: referer.map(ToString::to_string),
                    mime_type: Some(
                        if media.protocol == TaskProtocol::Dash {
                            "application/dash+xml"
                        } else {
                            "application/vnd.apple.mpegurl"
                        }
                        .to_string(),
                    ),
                    protocol: Some(media.protocol),
                    selected_by_default: Some(true),
                }],
                media: Some(media),
                bt: None,
                note: None,
            });
        }

        // 4. Fallback to HTTP Range probe
        let probe = self.probe_url(&target_url, custom_headers, referer).await?;
        Ok(ResolvedResource {
            source: "http".to_string(),
            extension_id: None,
            title: probe.filename.clone(),
            items: vec![ResolvedItem {
                name: probe.filename,
                url: probe.final_url,
                size: probe.total_bytes,
                headers: custom_headers.cloned().unwrap_or_default(),
                referer: referer.map(ToString::to_string),
                mime_type: probe.content_type,
                protocol: Some(TaskProtocol::Http),
                selected_by_default: Some(true),
            }],
            media: None,
            bt: None,
            note: None,
        })
    }

    pub fn probe_bt_file(&self, path: &Path) -> VeloceResult<BtProbeResult> {
        let bytes = std::fs::read(path)?;
        parse_torrent_bytes(&bytes)
    }

    pub fn extract_task_archive(&self, task_id: &str) -> VeloceResult<ExtractResult> {
        let task = self
            .db
            .get_task(task_id)?
            .ok_or_else(|| VeloceError::TaskNotFound(task_id.to_string()))?;
        if task.status != TaskStatus::Completed {
            return Err(VeloceError::InvalidState("只有已完成的任务支持解压".into()));
        }
        let archive_path = PathBuf::from(&task.save_dir).join(&task.filename);
        let prefs = self.preferences();
        extract_archive(
            &archive_path,
            Path::new(&task.save_dir),
            prefs.auto_extract.create_subfolder,
            prefs.auto_extract.delete_archive_to_trash,
        )
    }

    pub async fn check_for_updates(&self) -> VeloceResult<UpdateCheckResult> {
        let prefs = self.preferences();
        let benches = self.get_mirror_benchmarks();
        let client = self.current_update_client();
        check_for_updates_with_options(
            &client,
            env!("CARGO_PKG_VERSION"),
            &prefs.updater,
            self.paths.portable_mode,
            &prefs.github_mirror,
            &benches,
        )
        .await
    }

    pub async fn download_verified_update(
        &self,
        check: &UpdateCheckResult,
    ) -> VeloceResult<String> {
        self.download_verified_update_with_progress(check, |_| {}).await
    }

    pub async fn download_verified_update_with_progress<F>(
        &self,
        check: &UpdateCheckResult,
        on_progress: F,
    ) -> VeloceResult<String>
    where
        F: FnMut(UpdateProgressEvent),
    {
        let prefs = self.preferences();
        let client = self.current_update_client();
        let benches = self.get_mirror_benchmarks();
        download_and_verify_update_with_progress(
            &client,
            &self.paths.data_dir,
            check,
            &prefs.updater,
            &prefs.github_mirror,
            &benches,
            on_progress,
        )
        .await
    }

    pub fn finish_live_recording(&self, task_id: &str) -> VeloceResult<()> {
        if let Ok(live) = self.live_tasks.read() {
            if let Some(handle) = live.get(task_id) {
                handle.finish_token.cancel();
                return Ok(());
            }
        }
        Err(VeloceError::InvalidState("该任务当前不在直播录制中".into()))
    }

    // -----------------------------------------------------------------------
    // Phase 4 Facades: FFmpeg, Credential Vault, JS Extensions
    // -----------------------------------------------------------------------

    pub fn get_ffmpeg_status(&self) -> FfmpegStatus {
        detect_ffmpeg(&self.paths.data_dir)
    }

    pub async fn install_managed_ffmpeg(&self) -> VeloceResult<FfmpegStatus> {
        let prefs = self.preferences();
        let benches = self.get_mirror_benchmarks();
        let client = self.current_download_client();
        download_managed_ffmpeg(&client, &self.paths.data_dir, &prefs.github_mirror, &benches).await
    }

    pub fn uninstall_managed_ffmpeg(&self) -> VeloceResult<FfmpegStatus> {
        uninstall_managed_ffmpeg(&self.paths.data_dir)
    }

    pub fn list_vault_accounts(&self) -> VeloceResult<Vec<VaultAccountSummary>> {
        self.vault.list_accounts()
    }

    pub fn save_vault_account(
        &self,
        req: SaveVaultAccountRequest,
    ) -> VeloceResult<VaultAccountSummary> {
        self.vault.save_account(req)
    }

    pub fn get_vault_secret(&self, id: &str) -> VeloceResult<Option<VaultSecret>> {
        self.vault.get_account_secret(id)
    }

    pub fn delete_vault_account(&self, id: &str) -> VeloceResult<()> {
        self.vault.delete_account(id)
    }

    pub fn export_vault_backup(&self, password: &str, out_path: &Path) -> VeloceResult<String> {
        self.vault.export_encrypted_backup(password, out_path)
    }

    pub fn import_vault_backup(&self, password: &str, backup_path: &Path) -> VeloceResult<usize> {
        self.vault.import_encrypted_backup(password, backup_path)
    }

    pub fn list_extensions(&self) -> VeloceResult<Vec<InstalledExtension>> {
        self.extensions.list_extensions()
    }

    pub fn install_extension_from_dir(&self, source_dir: &Path) -> VeloceResult<InstalledExtension> {
        self.extensions.install_from_dir(source_dir)
    }

    pub fn set_extension_enabled(&self, id: &str, enabled: bool) -> VeloceResult<()> {
        self.extensions.set_enabled(id, enabled)
    }

    pub fn uninstall_extension(&self, id: &str) -> VeloceResult<()> {
        self.extensions.uninstall(id)
    }

    pub async fn probe_url(
        &self,
        raw_url: &str,
        custom_headers: Option<&HashMap<String, String>>,
        referer: Option<&str>,
    ) -> VeloceResult<ProbeResult> {
        let prefs = self.preferences();
        let rules = self.db.list_category_rules()?;
        let empty = HashMap::new();
        let headers = build_headers(
            custom_headers.unwrap_or(&empty),
            referer,
            &prefs.user_agent,
        );
        let default_dir = PathBuf::from(&prefs.default_download_dir);
        let client = self.current_download_client();
        http_probe_url(
            &client,
            raw_url,
            &headers,
            &default_dir,
            &rules,
            prefs.auto_categorize,
        )
        .await
    }

    pub fn preview_batch_names(
        &self,
        urls: &[String],
        rename_template: Option<&str>,
        save_dir: Option<&str>,
        auto_categorize: Option<bool>,
    ) -> VeloceResult<Vec<BatchPreviewItem>> {
        let prefs = self.preferences();
        let rules = self.db.list_category_rules()?;
        let use_auto_cat = auto_categorize.unwrap_or(prefs.auto_categorize);
        let explicit_dir = save_dir
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let default_dir = PathBuf::from(&prefs.default_download_dir);
        let date_str = chrono::Local::now().format("%Y-%m-%d").to_string();

        let mut items = Vec::new();
        for (idx, raw) in urls.iter().enumerate() {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            let original_name =
                filename_from_url(trimmed).unwrap_or_else(|| format!("download_{}", idx + 1));
            let resolved_name = match rename_template.map(str::trim).filter(|s| !s.is_empty()) {
                Some(tpl) => apply_batch_template(tpl, idx, &original_name, &date_str),
                None => original_name.clone(),
            };
            let target_dir = if let Some(ref dir) = explicit_dir {
                dir.clone()
            } else if use_auto_cat {
                classify_directory(&resolved_name, &default_dir, &rules).0
            } else {
                default_dir.clone()
            };

            items.push(BatchPreviewItem {
                url: trimmed.to_string(),
                original_name,
                resolved_name,
                target_dir: normalize_display_path(&target_dir),
            });
        }
        Ok(items)
    }

    pub fn create_task(self: &Arc<Self>, req: CreateTaskRequest) -> VeloceResult<TaskRecord> {
        let url_trimmed = req.url.trim().trim_matches('"').to_string();
        let is_bt = req.protocol == Some(TaskProtocol::Bt)
            || is_magnet_uri(&url_trimmed)
            || is_torrent_path(&url_trimmed);
        if !is_bt {
            let parsed = url::Url::parse(&url_trimmed)
                .map_err(|e| VeloceError::InvalidUrl(format!("{url_trimmed}: {e}")))?;
            if parsed.scheme() != "http" && parsed.scheme() != "https" {
                return Err(VeloceError::InvalidUrl(format!(
                    "Unsupported protocol '{}'",
                    parsed.scheme()
                )));
            }
        }

        let prefs = self.preferences();
        let rules = self.db.list_category_rules()?;

        let explicit_name = match req.filename.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(name) => Some(validate_explicit_basename(name)?),
            None => None,
        };

        let resolved_name = resolve_filename(
            explicit_name.as_deref(),
            req.browser_filename_hint.as_deref(),
            None,
            &url_trimmed,
            None,
        );

        let use_auto_cat = req.auto_categorize.unwrap_or(prefs.auto_categorize);
        let save_dir = if let Some(explicit_dir) =
            req.save_dir.as_deref().map(str::trim).filter(|s| !s.is_empty())
        {
            PathBuf::from(explicit_dir)
        } else if use_auto_cat {
            classify_directory(&resolved_name, Path::new(&prefs.default_download_dir), &rules).0
        } else {
            PathBuf::from(&prefs.default_download_dir)
        };

        let now = chrono::Utc::now().timestamp_millis();
        let start_now = req.start_immediately.unwrap_or(true);
        let protocol = req.protocol.unwrap_or_else(|| {
            if is_bt {
                TaskProtocol::Bt
            } else if crate::engine::media::is_hls_url_or_mime(&url_trimmed, None) {
                TaskProtocol::Hls
            } else if crate::engine::media::is_dash_url_or_mime(&url_trimmed, None) {
                TaskProtocol::Dash
            } else {
                TaskProtocol::Http
            }
        });
        let metadata_json = if protocol == TaskProtocol::Bt {
            req.bt_options
                .as_ref()
                .and_then(|opt| serde_json::to_string(opt).ok())
        } else {
            req.media_options
                .as_ref()
                .and_then(|opt| serde_json::to_string(opt).ok())
        };
        let task = TaskRecord {
            id: Uuid::now_v7().to_string(),
            protocol,
            status: if start_now {
                TaskStatus::Queued
            } else {
                TaskStatus::Paused
            },
            url: url_trimmed,
            resolved_url: None,
            filename: resolved_name,
            save_dir: normalize_display_path(&save_dir),
            temp_path: None,
            total_bytes: None,
            downloaded_bytes: 0,
            max_connections: req
                .max_connections
                .unwrap_or(prefs.default_connections)
                .clamp(1, 64),
            speed_limit_bps: req.speed_limit_bps.unwrap_or(0),
            etag: None,
            last_modified: None,
            headers: req.headers.unwrap_or_default(),
            referer: req.referer,
            resumable: false,
            checksum_sha256: None,
            error_code: None,
            error_message: None,
            priority: 0,
            metadata_json,
            created_at: now,
            updated_at: now,
            completed_at: None,
        };

        self.db.insert_task(&task)?;
        self.dispatch_queued();
        self.emit_snapshot();
        Ok(task)
    }

    pub fn create_batch_tasks(
        self: &Arc<Self>,
        req: BatchCreateRequest,
    ) -> VeloceResult<Vec<TaskRecord>> {
        let previews = self.preview_batch_names(
            &req.urls,
            req.rename_template.as_deref(),
            req.save_dir.as_deref(),
            req.auto_categorize,
        )?;

        let mut created = Vec::with_capacity(previews.len());
        for item in previews {
            let task = self.create_task(CreateTaskRequest {
                url: item.url,
                filename: Some(item.resolved_name),
                browser_filename_hint: None,
                save_dir: Some(item.target_dir),
                max_connections: req.max_connections,
                speed_limit_bps: req.speed_limit_bps,
                headers: req.headers.clone(),
                referer: req.referer.clone(),
                auto_categorize: Some(false),
                start_immediately: Some(true),
                protocol: None,
                media_options: None,
                bt_options: None,
            })?;
            created.push(task);
        }
        Ok(created)
    }

    pub fn pause_task(&self, task_id: &str) -> VeloceResult<()> {
        let mut task = self
            .db
            .get_task(task_id)?
            .ok_or_else(|| VeloceError::TaskNotFound(task_id.to_string()))?;

        if let Ok(live) = self.live_tasks.read() {
            if let Some(handle) = live.get(task_id) {
                handle.cancel.cancel();
                task.downloaded_bytes = handle.metrics.downloaded_bytes.load(Ordering::Relaxed);
            }
        }

        if task.status.is_active() {
            task.status = TaskStatus::Paused;
            task.updated_at = chrono::Utc::now().timestamp_millis();
            self.db.update_task(&task)?;
        }
        self.emit_snapshot();
        Ok(())
    }

    pub fn resume_task(self: &Arc<Self>, task_id: &str) -> VeloceResult<()> {
        let mut task = self
            .db
            .get_task(task_id)?
            .ok_or_else(|| VeloceError::TaskNotFound(task_id.to_string()))?;

        if matches!(task.status, TaskStatus::Paused | TaskStatus::Failed) {
            task.status = TaskStatus::Queued;
            task.error_code = None;
            task.error_message = None;
            task.updated_at = chrono::Utc::now().timestamp_millis();
            self.db.update_task(&task)?;
            self.dispatch_queued();
            self.emit_snapshot();
        }
        Ok(())
    }

    pub fn retry_task(self: &Arc<Self>, task_id: &str) -> VeloceResult<()> {
        self.resume_task(task_id)
    }

    pub fn pause_all(&self) -> VeloceResult<()> {
        let tasks = self.db.list_tasks()?;
        for t in tasks {
            if t.status.is_active() {
                let _ = self.pause_task(&t.id);
            }
        }
        Ok(())
    }

    pub fn resume_all(self: &Arc<Self>) -> VeloceResult<()> {
        let tasks = self.db.list_tasks()?;
        for mut t in tasks {
            if t.status == TaskStatus::Paused {
                t.status = TaskStatus::Queued;
                t.updated_at = chrono::Utc::now().timestamp_millis();
                let _ = self.db.update_task(&t);
            }
        }
        self.dispatch_queued();
        self.emit_snapshot();
        Ok(())
    }

    pub fn update_task_speed_limit(&self, task_id: &str, speed_limit_bps: u64) -> VeloceResult<()> {
        let mut task = self
            .db
            .get_task(task_id)?
            .ok_or_else(|| VeloceError::TaskNotFound(task_id.to_string()))?;
        task.speed_limit_bps = speed_limit_bps;
        task.updated_at = chrono::Utc::now().timestamp_millis();
        self.db.update_task(&task)?;
        if let Ok(live) = self.live_tasks.read() {
            if let Some(handle) = live.get(task_id) {
                handle.metrics.task_limiter.set_limit(speed_limit_bps);
            }
        }
        self.emit_snapshot();
        Ok(())
    }

    pub fn delete_task(&self, task_id: &str, delete_files: bool) -> VeloceResult<()> {
        let task = self
            .db
            .get_task(task_id)?
            .ok_or_else(|| VeloceError::TaskNotFound(task_id.to_string()))?;

        if let Ok(mut live) = self.live_tasks.write() {
            if let Some(handle) = live.remove(task_id) {
                handle.cancel.cancel();
            }
        }

        let dir = Path::new(&task.save_dir);
        let final_path = dir.join(&task.filename);
        let safe_name = validate_explicit_basename(&task.filename).is_ok_and(|s| s == task.filename);
        let verified_temp = task.temp_path.as_deref().and_then(|temp| {
            let path = Path::new(temp);
            let media_cache = dir.join(format!(".veloce-media-{}", task.id));
            let is_media_temp = matches!(task.protocol, TaskProtocol::Hls | TaskProtocol::Dash)
                && path == media_cache
                && path.is_dir()
                && !path.is_symlink();
            let is_http_temp = task.protocol == TaskProtocol::Http
                && safe_name
                && path == crate::naming::part_path_for(&final_path)
                && path.is_file()
                && !path.is_symlink();
            if is_media_temp || is_http_temp {
                Some(path.to_path_buf())
            } else {
                None
            }
        });

        // An unfinished task has only a proposed output name, never ownership of `final_path`.
        if delete_files {
            if task.status == TaskStatus::Completed {
                if !safe_name || task.protocol == TaskProtocol::Bt || task.completed_at.is_none() {
                    return Err(VeloceError::InvalidState("无法确认文件归属，请仅移除记录".into()));
                }
                let meta = std::fs::symlink_metadata(&final_path)?;
                let changed = meta.modified().ok()
                    .and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok())
                    .zip(task.completed_at)
                    .is_some_and(|(m, done)| m.as_millis() as i64 > done + 2000);
                if !meta.is_file() || task.total_bytes != Some(meta.len()) || changed {
                    return Err(VeloceError::InvalidState("文件已变化，请核对后手动处理".into()));
                }
                trash_with_retry(&final_path).map_err(|e| {
                    VeloceError::InvalidState(format!("无法移入回收站，已保留任务记录：{e}"))
                })?;
            } else if let Some(ref temp_path) = verified_temp {
                trash_with_retry(temp_path).map_err(|e| {
                    VeloceError::InvalidState(format!("无法将临时文件移入回收站，已保留任务记录：{e}"))
                })?;
            }
        }

        self.db.delete_task(task_id)?;
        self.emit_snapshot();
        Ok(())
    }

    pub fn rename_completed_task(
        &self,
        task_id: &str,
        new_filename: &str,
    ) -> VeloceResult<TaskRecord> {
        let _ = atomic_exclusive_rename(&self.db, task_id, new_filename)?;
        self.emit_snapshot();
        self.db
            .get_task(task_id)?
            .ok_or_else(|| VeloceError::TaskNotFound(task_id.to_string()))
    }

    pub async fn verify_task_hash(
        &self,
        task_id: &str,
        algorithm: HashAlgorithm,
        expected: Option<String>,
    ) -> VeloceResult<HashVerifyResult> {
        let task = self
            .db
            .get_task(task_id)?
            .ok_or_else(|| VeloceError::TaskNotFound(task_id.to_string()))?;
        if task.status != TaskStatus::Completed {
            return Err(VeloceError::InvalidState(
                "Only completed tasks can be hash-verified".into(),
            ));
        }
        let path = PathBuf::from(&task.save_dir).join(&task.filename);
        let result = compute_file_hash(path, algorithm, expected).await?;
        if algorithm == HashAlgorithm::Sha256 {
            let _ = self.db.update_task_checksum(task_id, &result.digest);
            self.emit_snapshot();
        }
        Ok(result)
    }

    pub fn get_task_view(&self, task_id: &str) -> VeloceResult<TaskView> {
        let task = self
            .db
            .get_task(task_id)?
            .ok_or_else(|| VeloceError::TaskNotFound(task_id.to_string()))?;
        Ok(self.hydrate_task_view(task))
    }

    pub fn get_snapshot(&self) -> VeloceResult<GlobalSnapshot> {
        let records = self.db.list_tasks()?;
        let mut tasks = Vec::with_capacity(records.len());
        let mut total_download_bps = 0u64;
        let mut active_count = 0usize;
        let mut queued_count = 0usize;
        let mut completed_count = 0usize;
        let mut failed_count = 0usize;
        let mut paused_count = 0usize;

        for rec in records {
            match rec.status {
                TaskStatus::Running | TaskStatus::Probing | TaskStatus::Merging => active_count += 1,
                TaskStatus::Queued => queued_count += 1,
                TaskStatus::Completed => completed_count += 1,
                TaskStatus::Failed => failed_count += 1,
                TaskStatus::Paused => paused_count += 1,
            }
            let view = self.hydrate_task_view(rec);
            total_download_bps = total_download_bps.saturating_add(view.speed_bps);
            tasks.push(view);
        }

        let speed_history_bps = self
            .speed_history
            .read()
            .map(|h| h.iter().copied().collect())
            .unwrap_or_default();
        let active_schedule_name = self
            .active_schedule_name
            .read()
            .ok()
            .and_then(|g| g.clone());

        Ok(GlobalSnapshot {
            tasks,
            total_download_bps,
            speed_history_bps,
            active_count,
            queued_count,
            completed_count,
            failed_count,
            paused_count,
            effective_global_limit_bps: self.global_limiter.limit(),
            active_schedule_name,
        })
    }

    fn hydrate_task_view(&self, mut record: TaskRecord) -> TaskView {
        if let Ok(live) = self.live_tasks.read() {
            if let Some(handle) = live.get(&record.id) {
                let dl = handle.metrics.downloaded_bytes.load(Ordering::Relaxed);
                let total = handle.metrics.total_bytes.load(Ordering::Relaxed);
                record.downloaded_bytes = dl;
                if total > 0 {
                    record.total_bytes = Some(total);
                }
                let speed = handle.metrics.smoothed_speed_bps.load(Ordering::Relaxed);
                let active_conns = handle.metrics.active_connections.load(Ordering::Relaxed);
                let eta = if speed > 0 {
                    record
                        .total_bytes
                        .map(|t| t.saturating_sub(dl) / speed)
                } else {
                    None
                };
                let live_ms = handle.metrics.live_duration_ms.load(Ordering::Relaxed);
                let bt_stats = handle.metrics.bt_stats.lock().ok().and_then(|g| g.clone());
                return TaskView {
                    record,
                    speed_bps: speed,
                    eta_seconds: eta,
                    active_connections: active_conns,
                    live_duration_seconds: if live_ms > 0 {
                        Some(live_ms as f64 / 1000.0)
                    } else {
                        None
                    },
                    bt_stats,
                    segments: handle.metrics.snapshot_segments(),
                };
            }
        }

        // Load persisted segments for paused/failed tasks so UI can still show segment map
        let segments: Vec<SegmentProgressView> =
            if matches!(record.status, TaskStatus::Paused | TaskStatus::Failed) {
                self.db
                    .list_segments(&record.id)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|s| SegmentProgressView {
                        idx: s.segment_idx,
                        start: s.start_byte,
                        current: s.current_byte,
                        end: s.end_byte,
                        state: s.state,
                    })
                    .collect()
            } else {
                Vec::new()
            };

        TaskView {
            record,
            speed_bps: 0,
            eta_seconds: None,
            active_connections: 0,
            live_duration_seconds: None,
            bt_stats: None,
            segments,
        }
    }

    pub fn dispatch_queued(self: &Arc<Self>) {
        let max_concurrent = self.preferences().max_concurrent_tasks as usize;
        let running_count = self
            .live_tasks
            .read()
            .map(|m| m.len())
            .unwrap_or(0);
        if running_count >= max_concurrent {
            return;
        }

        let slots = max_concurrent - running_count;
        let tasks = match self.db.list_tasks() {
            Ok(t) => t,
            Err(err) => {
                error!(error = %err, "Failed to read queued tasks");
                return;
            }
        };

        let mut queued: Vec<TaskRecord> = tasks
            .into_iter()
            .filter(|t| t.status == TaskStatus::Queued)
            .collect();
        queued.sort_by_key(|t| (-t.priority, t.created_at));

        for task in queued.into_iter().take(slots) {
            self.spawn_task(task);
        }
    }

    fn spawn_task(self: &Arc<Self>, task: TaskRecord) {
        let task_id = task.id.clone();
        let cancel = self.shutdown_token.child_token();
        let finish_token = CancellationToken::new();
        let metrics = Arc::new(LiveTaskMetrics::new(
            task.downloaded_bytes,
            task.total_bytes,
            task.speed_limit_bps,
        ));

        {
            let Ok(mut live) = self.live_tasks.write() else {
                return;
            };
            if live.contains_key(&task_id) {
                return;
            }
            live.insert(
                task_id.clone(),
                LiveTaskHandle {
                    cancel: cancel.clone(),
                    finish_token: finish_token.clone(),
                    metrics: Arc::clone(&metrics),
                },
            );
        }

        let engine_c = Arc::clone(self);
        let prefs = self.preferences();
        let cached_benches = self.get_mirror_benchmarks();
        let client = self.download_client.clone();
        let auto_cfg = prefs.automation.clone();
        let hook_client = self.current_download_client();

        self.runtime.spawn(async move {
            let res = match task.protocol {
                TaskProtocol::Bt => {
                    engine_c
                        .bt
                        .run_bt_task(
                            task.clone(),
                            prefs.bt.clone(),
                            Arc::clone(&engine_c.db),
                            metrics,
                            cancel.clone(),
                        )
                        .await
                }
                TaskProtocol::Hls | TaskProtocol::Dash => {
                    let media_ctx = MediaDownloadContext {
                        client,
                        db: Arc::clone(&engine_c.db),
                        data_dir: engine_c.paths.data_dir.clone(),
                        metrics,
                        global_limiter: Arc::clone(&engine_c.global_limiter),
                        user_agent: prefs.user_agent,
                        cancel: cancel.clone(),
                        finish_token,
                    };
                    run_media_task(task.clone(), media_ctx).await
                }
                _ => {
                    let candidate_urls = candidate_urls_for_download(
                        &task.url,
                        &prefs.github_mirror,
                        &cached_benches,
                    );
                    let ctx = HttpDownloadContext {
                        client,
                        db: Arc::clone(&engine_c.db),
                        global_limiter: Arc::clone(&engine_c.global_limiter),
                        metrics,
                        candidate_urls,
                        user_agent: prefs.user_agent,
                        verify_chunk_sha256: prefs.verify_chunk_sha256,
                        min_split_bytes: engine_c.min_split_bytes,
                        cancel: cancel.clone(),
                    };
                    run_http_task(task.clone(), ctx).await
                }
            };
            match res {
                Ok(finished) => {
                    if finished.status == TaskStatus::Completed {
                        if prefs.auto_extract.enabled
                            && finished.protocol != TaskProtocol::Bt
                            && is_supported_archive(&finished.filename)
                        {
                            let arch_path = PathBuf::from(&finished.save_dir).join(&finished.filename);
                            let dest_dir = PathBuf::from(&finished.save_dir);
                            let sub = prefs.auto_extract.create_subfolder;
                            let del = prefs.auto_extract.delete_archive_to_trash;
                            let tid = finished.id.clone();
                            drop(tokio::task::spawn_blocking(move || {
                                if let Err(err) = extract_archive(&arch_path, &dest_dir, sub, del) {
                                    warn!(task_id = %tid, error = %err, "Auto-extract failed");
                                }
                            }));
                        }
                        trigger_task_event(hook_client, auto_cfg, "task.completed", finished);
                    }
                }
                Err(err) => {
                    if !cancel.is_cancelled() {
                        error!(task_id = %task_id, error = %err, "Download task failed");
                        if let Ok(Some(mut failed_task)) = engine_c.db.get_task(&task_id) {
                            failed_task.status = TaskStatus::Failed;
                            failed_task.error_code = Some("DOWNLOAD_ERROR".to_string());
                            failed_task.error_message = Some(err.to_string());
                            failed_task.updated_at = chrono::Utc::now().timestamp_millis();
                            let _ = engine_c.db.update_task(&failed_task);
                            trigger_task_event(hook_client, auto_cfg, "task.failed", failed_task);
                        }
                    }
                }
            }

            if let Ok(mut live) = engine_c.live_tasks.write() {
                live.remove(&task_id);
            }
            engine_c.dispatch_queued();
            engine_c.emit_snapshot();
        });
    }

    fn spawn_ticker(self: &Arc<Self>) {
        let engine_c = Arc::clone(self);
        let cancel = self.shutdown_token.clone();
        self.runtime.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(TICK_INTERVAL_MS));
            let factor = 1000 / TICK_INTERVAL_MS;
            let mut tick_count = 0u64;
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = interval.tick() => {
                        tick_count = tick_count.wrapping_add(1);
                        if tick_count.is_multiple_of(SCHEDULE_EVAL_EVERY_TICKS) {
                            engine_c.apply_speed_schedule();
                        }

                        let mut total_bps = 0u64;
                        let mut any_live = false;
                        if let Ok(live) = engine_c.live_tasks.read() {
                            any_live = !live.is_empty();
                            for handle in live.values() {
                                let cur = handle.metrics.downloaded_bytes.load(Ordering::Relaxed);
                                let prev = handle.metrics.last_sample_bytes.swap(cur, Ordering::Relaxed);
                                let inst = cur.saturating_sub(prev).saturating_mul(factor);
                                let old_smooth = handle.metrics.smoothed_speed_bps.load(Ordering::Relaxed);
                                // Exponential moving average (40% new sample, 60% previous)
                                let smooth = if old_smooth == 0 {
                                    inst
                                } else {
                                    (old_smooth * 6 + inst * 4) / 10
                                };
                                handle.metrics.smoothed_speed_bps.store(smooth, Ordering::Relaxed);
                                total_bps = total_bps.saturating_add(smooth);
                            }
                        }

                        if let Ok(mut hist) = engine_c.speed_history.write() {
                            if hist.len() >= SPEED_HISTORY_LEN {
                                hist.pop_front();
                            }
                            hist.push_back(total_bps);
                        }

                        if any_live || engine_c.snapshot_tx.receiver_count() > 0 {
                            engine_c.emit_snapshot();
                        }
                    }
                }
            }
        });
    }

    fn emit_snapshot(&self) {
        if self.snapshot_tx.receiver_count() == 0 {
            return;
        }
        if let Ok(snap) = self.get_snapshot() {
            let _ = self.snapshot_tx.send(snap);
        }
    }

    pub fn shutdown(&self) {
        info!("Shutting down Veloce engine gracefully");
        self.shutdown_token.cancel();
        let _ = self.pause_all();
    }
}

pub(crate) fn is_direct_github_download_url(input: &str) -> bool {
    let raw = extract_first_url(input).unwrap_or_else(|| input.trim().to_string());
    let Ok(parsed) = url::Url::parse(&raw) else {
        return false;
    };
    let host = parsed.host_str().unwrap_or("").to_ascii_lowercase();
    let path = parsed.path().to_ascii_lowercase();
    if matches!(
        host.as_str(),
        "raw.githubusercontent.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
    ) {
        return true;
    }
    if host == "github.com" {
        return path.contains("/releases/download/")
            || path.contains("/archive/")
            || path.contains("/raw/");
    }
    false
}

#[cfg(test)]
mod tests {
    use super::is_direct_github_download_url;

    #[test]
    fn github_direct_download_url_detection() {
        assert!(is_direct_github_download_url(
            "https://github.com/owner/repo/releases/download/v1.0.0/app.exe"
        ));
        assert!(is_direct_github_download_url(
            "https://github.com/owner/repo/archive/refs/tags/v1.0.0.zip"
        ));
        assert!(is_direct_github_download_url(
            "https://release-assets.githubusercontent.com/github-production-release-asset/123"
        ));
        assert!(!is_direct_github_download_url(
            "https://github.com/owner/repo/releases"
        ));
        assert!(!is_direct_github_download_url(
            "https://github.com/owner/repo"
        ));
    }
}
