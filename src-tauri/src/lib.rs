mod clipboard;
mod floating_orb;
mod lifecycle;
mod login_window;
mod notify;
mod power;
mod protocol;
mod tray;

use clipboard::{spawn_clipboard_monitor, ClipboardDetectedPayload};
use lifecycle::{handle_close_requested, AppLifecycleState};
use notify::NotificationTracker;
use power::{PowerManager, PowerState};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::{Emitter, Manager, State};
use tokio_util::sync::CancellationToken;
use tracing::{error, info};
use veloce_core::server::{start_local_server_with_open, HandoffNotifier, LocalApiServer, OpenNotifier};
use veloce_core::{
    generate_api_token, AppInfo, AppPaths, BatchCreateRequest, BatchPreviewItem, BtProbeResult,
    CategoryRule, CreateTaskRequest, DbIntegrityReport, DiagnosticExportResult, DiskSpaceInfo,
    ExtractResult, FfmpegStatus, GlobalSnapshot, HandoffResolution, HashAlgorithm, HashVerifyResult,
    InstalledExtension, MirrorBenchmarkResult, PendingHandoffPayload, Preferences, ProbeResult,
    ProtocolAssociationStatus, ResolvedResource, SaveVaultAccountRequest, SpeedSchedule,
    TaskRecord, TaskView, UpdateCheckResult, VaultAccountSummary, VaultSecret, VeloceEngine,
};

pub(crate) struct AppState {
    pub engine: Arc<VeloceEngine>,
    pub power: Arc<PowerManager>,
    pub bg_cancel: CancellationToken,
    pub pending_clipboard_url: Mutex<Option<ClipboardDetectedPayload>>,
    pub pending_external_open: Mutex<Option<String>>,
    pub pending_handoffs: Mutex<Vec<PendingHandoffPayload>>,
    pub api_server: Mutex<Option<Arc<LocalApiServer>>>,
}

#[tauri::command]
fn probe_bt_file(state: State<'_, AppState>, path: String) -> Result<BtProbeResult, String> {
    state
        .engine
        .probe_bt_file(std::path::Path::new(&path))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn extract_task_archive(state: State<'_, AppState>, task_id: String) -> Result<ExtractResult, String> {
    state
        .engine
        .extract_task_archive(&task_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn toggle_floating_orb(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    show: bool,
) -> Result<(), String> {
    floating_orb::toggle_floating_orb(&app, show)?;
    let mut prefs = state.engine.preferences();
    if prefs.floating_orb_enabled != show {
        prefs.floating_orb_enabled = show;
        let _ = state.engine.update_preferences(prefs);
    }
    Ok(())
}

#[tauri::command]
fn show_main_window(app: tauri::AppHandle) -> Result<(), String> {
    lifecycle::show_or_recreate_main_window(&app).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_protocol_association_status() -> ProtocolAssociationStatus {
    protocol::get_protocol_association_status()
}

#[tauri::command]
fn register_protocol_associations() -> Result<ProtocolAssociationStatus, String> {
    protocol::register_protocol_associations()
}

#[tauri::command]
fn unregister_protocol_associations() -> Result<ProtocolAssociationStatus, String> {
    protocol::unregister_protocol_associations()
}

#[tauri::command]
async fn check_for_updates(state: State<'_, AppState>) -> Result<UpdateCheckResult, String> {
    state
        .engine
        .check_for_updates()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn download_verified_update(
    state: State<'_, AppState>,
    check: UpdateCheckResult,
) -> Result<String, String> {
    state
        .engine
        .download_verified_update(&check)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn take_pending_external_open(state: State<'_, AppState>) -> Option<String> {
    state
        .pending_external_open
        .lock()
        .ok()
        .and_then(|mut g| g.take())
}

#[tauri::command]
fn get_disk_space(state: State<'_, AppState>, path: Option<String>) -> Result<DiskSpaceInfo, String> {
    let raw = path
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| state.engine.preferences().default_download_dir);
    let mut target = PathBuf::from(&raw);
    while !target.exists() {
        if let Some(parent) = target.parent() {
            if parent == target {
                break;
            }
            target = parent.to_path_buf();
        } else {
            break;
        }
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

        let wide: Vec<u16> = target
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let mut free_available = 0u64;
        let mut total_bytes = 0u64;
        let mut total_free = 0u64;
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                wide.as_ptr(),
                &mut free_available,
                &mut total_bytes,
                &mut total_free,
            )
        };
        if ok != 0 {
            let used_bytes = total_bytes.saturating_sub(free_available);
            return Ok(DiskSpaceInfo {
                path: target.to_string_lossy().to_string(),
                total_bytes,
                free_bytes: free_available,
                used_bytes,
            });
        }
        Err("获取磁盘剩余空间失败".to_string())
    }

    #[cfg(not(target_os = "windows"))]
    {
        Ok(DiskSpaceInfo {
            path: target.to_string_lossy().to_string(),
            total_bytes: 0,
            free_bytes: 0,
            used_bytes: 0,
        })
    }
}

#[tauri::command]
fn get_app_info(state: State<'_, AppState>) -> AppInfo {
    state.engine.app_info()
}

#[tauri::command]
fn get_snapshot(state: State<'_, AppState>) -> Result<GlobalSnapshot, String> {
    state.engine.get_snapshot().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_task_detail(state: State<'_, AppState>, task_id: String) -> Result<TaskView, String> {
    state.engine.get_task_view(&task_id).map_err(|e| e.to_string())
}

#[tauri::command]
async fn resolve_input(
    state: State<'_, AppState>,
    input: String,
    headers: Option<HashMap<String, String>>,
    referer: Option<String>,
) -> Result<ResolvedResource, String> {
    state
        .engine
        .resolve_input(&input, headers.as_ref(), referer.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn finish_live_recording(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    state
        .engine
        .finish_live_recording(&task_id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_ffmpeg_status(state: State<'_, AppState>) -> FfmpegStatus {
    state.engine.get_ffmpeg_status()
}

#[tauri::command]
async fn install_managed_ffmpeg(state: State<'_, AppState>) -> Result<FfmpegStatus, String> {
    state
        .engine
        .install_managed_ffmpeg()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_vault_accounts(state: State<'_, AppState>) -> Result<Vec<VaultAccountSummary>, String> {
    state
        .engine
        .list_vault_accounts()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_vault_account(
    state: State<'_, AppState>,
    req: SaveVaultAccountRequest,
) -> Result<VaultAccountSummary, String> {
    state
        .engine
        .save_vault_account(req)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_vault_secret(state: State<'_, AppState>, id: String) -> Result<Option<VaultSecret>, String> {
    state
        .engine
        .get_vault_secret(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_vault_account(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .engine
        .delete_vault_account(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn export_vault_backup(
    state: State<'_, AppState>,
    password: String,
    out_path: String,
) -> Result<String, String> {
    state
        .engine
        .export_vault_backup(&password, std::path::Path::new(&out_path))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn import_vault_backup(
    state: State<'_, AppState>,
    password: String,
    backup_path: String,
) -> Result<usize, String> {
    state
        .engine
        .import_vault_backup(&password, std::path::Path::new(&backup_path))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn open_login_window(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    url: String,
    title: Option<String>,
) -> Result<(), String> {
    login_window::open_login_window(&app, &state.engine, &url, title.as_deref())
}

#[tauri::command]
fn capture_login_cookies(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    site_key: String,
    display_name: String,
    url: String,
    is_primary: bool,
) -> Result<VaultAccountSummary, String> {
    login_window::capture_login_cookies(
        &app,
        &state.engine,
        &site_key,
        &display_name,
        &url,
        is_primary,
    )
}

#[tauri::command]
fn close_login_window(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    login_window::close_login_window(&app, &state.engine)
}

#[tauri::command]
fn list_extensions(state: State<'_, AppState>) -> Result<Vec<InstalledExtension>, String> {
    state.engine.list_extensions().map_err(|e| e.to_string())
}

#[tauri::command]
fn install_extension_from_dir(
    state: State<'_, AppState>,
    dir_path: String,
) -> Result<InstalledExtension, String> {
    state
        .engine
        .install_extension_from_dir(std::path::Path::new(&dir_path))
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn set_extension_enabled(
    state: State<'_, AppState>,
    id: String,
    enabled: bool,
) -> Result<(), String> {
    state
        .engine
        .set_extension_enabled(&id, enabled)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn uninstall_extension(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .engine
        .uninstall_extension(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn install_builtin_extensions(
    state: State<'_, AppState>,
) -> Result<Vec<InstalledExtension>, String> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("extensions").join("resolvers"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("extensions").join("resolvers"));
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../extensions/resolvers"));

    let root = candidates
        .into_iter()
        .find(|p| p.is_dir())
        .ok_or_else(|| "未找到内置示例扩展目录 extensions/resolvers".to_string())?;

    let mut installed = Vec::new();
    let entries = std::fs::read_dir(&root).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() && p.join("manifest.json").is_file() {
            let ext = state
                .engine
                .install_extension_from_dir(&p)
                .map_err(|e| e.to_string())?;
            installed.push(ext);
        }
    }
    Ok(installed)
}

#[tauri::command]
async fn probe_url(
    state: State<'_, AppState>,
    url: String,
    headers: Option<HashMap<String, String>>,
    referer: Option<String>,
) -> Result<ProbeResult, String> {
    state
        .engine
        .probe_url(&url, headers.as_ref(), referer.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn preview_batch_names(
    state: State<'_, AppState>,
    urls: Vec<String>,
    rename_template: Option<String>,
    save_dir: Option<String>,
    auto_categorize: Option<bool>,
) -> Result<Vec<BatchPreviewItem>, String> {
    state
        .engine
        .preview_batch_names(
            &urls,
            rename_template.as_deref(),
            save_dir.as_deref(),
            auto_categorize,
        )
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn create_task(state: State<'_, AppState>, req: CreateTaskRequest) -> Result<TaskRecord, String> {
    state.engine.create_task(req).map_err(|e| e.to_string())
}

#[tauri::command]
fn create_batch_tasks(
    state: State<'_, AppState>,
    req: BatchCreateRequest,
) -> Result<Vec<TaskRecord>, String> {
    state
        .engine
        .create_batch_tasks(req)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn pause_task(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    state.engine.pause_task(&task_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn resume_task(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    state.engine.resume_task(&task_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn retry_task(state: State<'_, AppState>, task_id: String) -> Result<(), String> {
    state.engine.retry_task(&task_id).map_err(|e| e.to_string())
}

#[tauri::command]
fn pause_all(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.pause_all().map_err(|e| e.to_string())
}

#[tauri::command]
fn resume_all(state: State<'_, AppState>) -> Result<(), String> {
    state.engine.resume_all().map_err(|e| e.to_string())
}

#[tauri::command]
fn update_task_speed_limit(
    state: State<'_, AppState>,
    task_id: String,
    speed_limit_bps: u64,
) -> Result<(), String> {
    state
        .engine
        .update_task_speed_limit(&task_id, speed_limit_bps)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_task(
    state: State<'_, AppState>,
    task_id: String,
    delete_files: bool,
) -> Result<(), String> {
    state
        .engine
        .delete_task(&task_id, delete_files)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn rename_completed_task(
    state: State<'_, AppState>,
    task_id: String,
    new_filename: String,
) -> Result<TaskRecord, String> {
    state
        .engine
        .rename_completed_task(&task_id, &new_filename)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn verify_task_hash(
    state: State<'_, AppState>,
    task_id: String,
    algorithm: HashAlgorithm,
    expected: Option<String>,
) -> Result<HashVerifyResult, String> {
    state
        .engine
        .verify_task_hash(&task_id, algorithm, expected)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_preferences(state: State<'_, AppState>) -> Preferences {
    state.engine.preferences()
}

#[tauri::command]
fn update_preferences(
    state: State<'_, AppState>,
    prefs: Preferences,
) -> Result<Preferences, String> {
    state
        .engine
        .update_preferences(prefs)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_category_rules(state: State<'_, AppState>) -> Result<Vec<CategoryRule>, String> {
    state
        .engine
        .list_category_rules()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_category_rule(
    state: State<'_, AppState>,
    rule: CategoryRule,
) -> Result<CategoryRule, String> {
    state
        .engine
        .save_category_rule(rule)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_category_rule(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .engine
        .delete_category_rule(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_speed_schedules(state: State<'_, AppState>) -> Result<Vec<SpeedSchedule>, String> {
    state
        .engine
        .list_speed_schedules()
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_speed_schedule(
    state: State<'_, AppState>,
    schedule: SpeedSchedule,
) -> Result<SpeedSchedule, String> {
    state
        .engine
        .save_speed_schedule(schedule)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn delete_speed_schedule(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state
        .engine
        .delete_speed_schedule(&id)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_mirror_benchmarks(state: State<'_, AppState>) -> Vec<MirrorBenchmarkResult> {
    state.engine.get_mirror_benchmarks()
}

#[tauri::command]
async fn benchmark_github_mirrors(
    state: State<'_, AppState>,
    test_url: Option<String>,
) -> Result<Vec<MirrorBenchmarkResult>, String> {
    state
        .engine
        .benchmark_github_mirrors(test_url)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn detect_system_proxy(state: State<'_, AppState>) -> Option<String> {
    state.engine.detect_system_proxy()
}

#[tauri::command]
fn check_db_integrity(state: State<'_, AppState>) -> Result<DbIntegrityReport, String> {
    state.engine.check_db_integrity().map_err(|e| e.to_string())
}

#[tauri::command]
fn export_diagnostics_zip(
    state: State<'_, AppState>,
    target_dir: Option<String>,
) -> Result<DiagnosticExportResult, String> {
    let dir = target_dir
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    state
        .engine
        .export_diagnostics_zip(dir)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_power_state(state: State<'_, AppState>) -> PowerState {
    state.power.state()
}

#[tauri::command]
fn set_shutdown_after_complete(state: State<'_, AppState>, armed: bool) -> PowerState {
    let has_pending = state
        .engine
        .get_snapshot()
        .map(|s| s.active_count + s.queued_count > 0)
        .unwrap_or(false);
    state.power.set_shutdown_armed(armed, has_pending);
    state.power.state()
}

#[tauri::command]
fn cancel_shutdown(app: tauri::AppHandle, state: State<'_, AppState>) -> PowerState {
    state.power.cancel_shutdown(&app);
    state.power.state()
}

#[tauri::command]
fn take_pending_clipboard_url(state: State<'_, AppState>) -> Option<ClipboardDetectedPayload> {
    state
        .pending_clipboard_url
        .lock()
        .ok()
        .and_then(|mut g| g.take())
}

#[tauri::command]
fn regenerate_api_token(state: State<'_, AppState>) -> Result<Preferences, String> {
    let mut prefs = state.engine.preferences();
    prefs.api.token = generate_api_token();
    state
        .engine
        .update_preferences(prefs)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_pending_handoffs(state: State<'_, AppState>) -> Vec<PendingHandoffPayload> {
    state
        .pending_handoffs
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn resolve_extension_handoff(
    state: State<'_, AppState>,
    resolution: HandoffResolution,
) -> Result<(), String> {
    let hid = resolution.handoff_id.clone();
    if let Ok(mut pending) = state.pending_handoffs.lock() {
        pending.retain(|p| p.handoff_id != hid);
    }
    let server_opt = state
        .api_server
        .lock()
        .ok()
        .and_then(|g| g.clone());
    if let Some(server) = server_opt {
        server.resolve_handoff(resolution).map_err(|e| e.to_string())
    } else {
        Err("Local API server is not running".to_string())
    }
}

#[tauri::command]
fn quit_app(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    lifecycle: State<'_, AppLifecycleState>,
) {
    lifecycle.set_exiting(true);
    state.bg_cancel.cancel();
    if let Ok(mut srv) = state.api_server.lock() {
        if let Some(s) = srv.take() {
            s.shutdown();
        }
    }
    state.engine.shutdown();
    power::set_keep_awake(false);
    app.exit(0);
}

#[tauri::command]
fn reveal_in_folder(save_dir: String, filename: Option<String>) -> Result<(), String> {
    let dir = PathBuf::from(&save_dir);
    let target = filename
        .as_deref()
        .map(|f| dir.join(f))
        .filter(|p| p.exists())
        .unwrap_or(dir);

    #[cfg(target_os = "windows")]
    {
        if target.is_file() {
            std::process::Command::new("explorer")
                .arg(format!("/select,{}", target.display()))
                .spawn()
                .map_err(|e| e.to_string())?;
        } else {
            std::process::Command::new("explorer")
                .arg(target)
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        let mut cmd = std::process::Command::new("open");
        if target.is_file() {
            cmd.arg("-R");
        }
        cmd.arg(target).spawn().map_err(|e| e.to_string())?;
        Ok(())
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let open_dir = if target.is_file() {
            target.parent().unwrap_or(&target).to_path_buf()
        } else {
            target
        };
        std::process::Command::new("xdg-open")
            .arg(open_dir)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[tauri::command]
fn open_task_file(save_dir: String, filename: String) -> Result<(), String> {
    let path = PathBuf::from(&save_dir).join(&filename);
    if !path.exists() {
        return Err(format!("File does not exist: {}", path.display()));
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

pub fn run() {
    let initial_open_arg = protocol::extract_open_arg_from_env();
    if let Some(ref target) = initial_open_arg {
        if protocol::try_forward_open_to_running_instance(target) {
            return;
        }
    }

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(AppLifecycleState::new())
        .setup(|app| {
            let paths = AppPaths::discover().map_err(|e| std::io::Error::other(e.to_string()))?;
            info!(
                data_dir = %paths.data_dir.display(),
                portable = paths.portable_mode,
                "Starting Veloce core engine"
            );

            let engine = tauri::async_runtime::block_on(async { VeloceEngine::start(paths) })
                .map_err(|e| std::io::Error::other(e.to_string()))?;
            let power_mgr = Arc::new(PowerManager::new());
            let bg_cancel = CancellationToken::new();

            if let Err(err) = tray::setup_tray(app.handle()) {
                error!(error = %err, "Failed to initialize system tray icon");
            }

            // Snapshot fan-out: UI (only when main WebView exists), tray speed, keep-awake, shutdown & toast progress
            let mut rx = engine.subscribe();
            let app_handle = app.handle().clone();
            let engine_c = Arc::clone(&engine);
            let power_c = Arc::clone(&power_mgr);
            let snap_cancel = bg_cancel.clone();

            tauri::async_runtime::spawn(async move {
                let mut notifier = NotificationTracker::new();
                loop {
                    tokio::select! {
                        _ = snap_cancel.cancelled() => break,
                        msg = rx.recv() => match msg {
                            Ok(snapshot) => {
                                let prefs = engine_c.preferences();
                                let main_exists = app_handle.get_webview_window("main").is_some();
                                let orb_exists = app_handle
                                    .get_webview_window(floating_orb::FLOATING_ORB_LABEL)
                                    .is_some();

                                if main_exists || orb_exists {
                                    let _ = app_handle.emit("veloce://snapshot", &snapshot);
                                }

                                tray::update_tray_tooltip(
                                    &app_handle,
                                    &snapshot,
                                    prefs.show_tray_speed,
                                    !main_exists && prefs.lightweight_mode,
                                );

                                let should_keep_awake = prefs.keep_awake && snapshot.active_count > 0;
                                power_c.sync_keep_awake(should_keep_awake);
                                power_c.observe_snapshot(&app_handle, &snapshot);

                                notifier.process_snapshot(&snapshot, prefs.toast_progress_enabled);
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }
            });

            spawn_clipboard_monitor(app.handle().clone(), bg_cancel.clone());

            let initial_api_enabled = engine.preferences().api.enabled;
            let notifier_handle = app.handle().clone();
            let handoff_notifier: HandoffNotifier = Arc::new(move |payload| {
                if let Some(state) = notifier_handle.try_state::<AppState>() {
                    if let Ok(mut list) = state.pending_handoffs.lock() {
                        list.push(payload.clone());
                    }
                }
                if let Err(err) = lifecycle::show_or_recreate_main_window(&notifier_handle) {
                    error!(error = %err, "Failed to restore window for browser handoff");
                }
                let _ = notifier_handle.emit("veloce://extension-handoff", &payload);
            });

            let open_handle = app.handle().clone();
            let open_notifier: OpenNotifier = Arc::new(move |target| {
                if let Some(state) = open_handle.try_state::<AppState>() {
                    if let Ok(mut slot) = state.pending_external_open.lock() {
                        *slot = Some(target.clone());
                    }
                }
                if let Err(err) = lifecycle::show_or_recreate_main_window(&open_handle) {
                    error!(error = %err, "Failed to restore window for external open");
                }
                let _ = open_handle.emit("veloce://external-open", target);
            });

            let api_server = if initial_api_enabled {
                match tauri::async_runtime::block_on(start_local_server_with_open(
                    Arc::clone(&engine),
                    Some(handoff_notifier),
                    Some(open_notifier),
                )) {
                    Ok(srv) => Some(srv),
                    Err(err) => {
                        error!(error = %err, "Failed to start local REST API & MCP server");
                        None
                    }
                }
            } else {
                None
            };

            if engine.preferences().floating_orb_enabled {
                let _ = floating_orb::toggle_floating_orb(app.handle(), true);
            }

            app.manage(AppState {
                engine,
                power: power_mgr,
                bg_cancel,
                pending_clipboard_url: Mutex::new(None),
                pending_external_open: Mutex::new(initial_open_arg),
                pending_handoffs: Mutex::new(Vec::new()),
                api_server: Mutex::new(api_server),
            });
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if let Some(state) = window.try_state::<AppState>() {
                    let prefs = state.engine.preferences();
                    handle_close_requested(window, api, prefs.close_behavior, prefs.lightweight_mode);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_disk_space,
            get_snapshot,
            get_task_detail,
            resolve_input,
            finish_live_recording,
            get_ffmpeg_status,
            install_managed_ffmpeg,
            list_vault_accounts,
            save_vault_account,
            get_vault_secret,
            delete_vault_account,
            export_vault_backup,
            import_vault_backup,
            open_login_window,
            capture_login_cookies,
            close_login_window,
            list_extensions,
            install_extension_from_dir,
            set_extension_enabled,
            uninstall_extension,
            install_builtin_extensions,
            probe_bt_file,
            extract_task_archive,
            toggle_floating_orb,
            show_main_window,
            get_protocol_association_status,
            register_protocol_associations,
            unregister_protocol_associations,
            check_for_updates,
            download_verified_update,
            take_pending_external_open,
            probe_url,
            preview_batch_names,
            create_task,
            create_batch_tasks,
            pause_task,
            resume_task,
            retry_task,
            pause_all,
            resume_all,
            update_task_speed_limit,
            delete_task,
            rename_completed_task,
            verify_task_hash,
            get_preferences,
            update_preferences,
            list_category_rules,
            save_category_rule,
            delete_category_rule,
            list_speed_schedules,
            save_speed_schedule,
            delete_speed_schedule,
            get_mirror_benchmarks,
            benchmark_github_mirrors,
            detect_system_proxy,
            check_db_integrity,
            export_diagnostics_zip,
            get_power_state,
            set_shutdown_after_complete,
            cancel_shutdown,
            take_pending_clipboard_url,
            regenerate_api_token,
            list_pending_handoffs,
            resolve_extension_handoff,
            quit_app,
            reveal_in_folder,
            open_task_file,
        ]);

    let app = match builder.build(tauri::generate_context!()) {
        Ok(a) => a,
        Err(err) => {
            error!(error = %err, "Fatal error building Veloce Tauri application");
            return;
        }
    };

    app.run(|app_handle, event| {
        match event {
            tauri::RunEvent::ExitRequested { api, .. } => {
                // Keep Rust core, tray, clipboard monitor, and downloads alive when WebView is destroyed in Lightweight Mode
                let exiting = app_handle
                    .try_state::<AppLifecycleState>()
                    .map(|l| l.is_exiting())
                    .unwrap_or(false);
                if !exiting {
                    api.prevent_exit();
                }
            }
            tauri::RunEvent::Exit => {
                if let Some(state) = app_handle.try_state::<AppState>() {
                    state.bg_cancel.cancel();
                    if let Ok(mut srv) = state.api_server.lock() {
                        if let Some(s) = srv.take() {
                            s.shutdown();
                        }
                    }
                    state.engine.shutdown();
                }
                power::set_keep_awake(false);
            }
            _ => {}
        }
    });
}
