mod clipboard;
mod context_menu;
mod floating_orb;
mod handoff_window;
mod lifecycle;
mod login_window;
mod notify;
mod power;
mod protocol;
mod single_instance;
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
    TaskRecord, TaskView, UpdateCheckResult, UpdateProgressEvent, VaultAccountSummary,
    VaultSecret, VeloceEngine,
};

pub(crate) struct AppState {
    pub engine: Arc<VeloceEngine>,
    pub power: Arc<PowerManager>,
    pub bg_cancel: CancellationToken,
    pub pending_clipboard_url: Mutex<Option<ClipboardDetectedPayload>>,
    pub ignored_clipboard_url: Mutex<Option<String>>,
    pub pending_external_open: Mutex<Option<String>>,
    pub pending_handoffs: Mutex<Vec<PendingHandoffPayload>>,
    pub api_server: Mutex<Option<Arc<LocalApiServer>>>,
    pub instance_guard: Mutex<Option<single_instance::DesktopInstanceGuard>>,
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
async fn toggle_floating_orb(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    show: bool,
) -> Result<(), String> {
    floating_orb::toggle_floating_orb(&app, show)?;
    let mut prefs = state.engine.preferences();
    if prefs.floating_orb_enabled != show {
        prefs.floating_orb_enabled = show;
        let updated = state.engine.update_preferences(prefs).map_err(|e| e.to_string())?;
        let _ = app.emit("veloce://preferences-updated", &updated);
    }
    Ok(())
}

#[tauri::command]
async fn show_floating_orb_context_menu(app: tauri::AppHandle) -> Result<(), String> {
    floating_orb::show_floating_orb_context_menu(&app)
}

#[tauri::command]
fn get_context_menu_payload(app: tauri::AppHandle) -> Option<context_menu::ContextMenuPayload> {
    context_menu::get_context_menu_payload(&app)
}

#[tauri::command]
async fn execute_context_menu_action(app: tauri::AppHandle, action: String) -> Result<(), String> {
    context_menu::execute_context_menu_action(&app, &action)
}

#[tauri::command]
async fn hide_context_menu(app: tauri::AppHandle) {
    context_menu::hide_context_menu(&app);
}

#[tauri::command]
async fn hide_handoff_window(app: tauri::AppHandle) {
    handoff_window::hide_handoff_window(&app);
}

#[tauri::command]
fn sync_theme_icons(app: tauri::AppHandle, is_dark: bool) {
    tray::sync_theme_icons(&app, is_dark);
}

#[tauri::command]
async fn confirm_window_close(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    action: String,
    remember: bool,
) -> Result<(), String> {
    let choice = if action == "exit" {
        veloce_core::CloseBehavior::Exit
    } else {
        veloce_core::CloseBehavior::MinimizeToTray
    };
    let mut prefs = state.engine.preferences();
    if remember {
        prefs.close_behavior = choice;
        let updated = state
            .engine
            .update_preferences(prefs.clone())
            .map_err(|e| e.to_string())?;
        let _ = app.emit("veloce://preferences-updated", &updated);
    }
    match choice {
        veloce_core::CloseBehavior::Exit => {
            lifecycle::request_app_exit(&app);
        }
        _ => {
            lifecycle::minimize_main_to_tray_or_exit(&app, prefs.lightweight_mode);
        }
    }
    Ok(())
}

#[tauri::command]
fn open_browser_extension_dir(app: tauri::AppHandle) -> Result<String, String> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(res) = app.path().resource_dir() {
        candidates.push(res.join("extensions").join("browser"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("extensions").join("browser"));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("extensions").join("browser"));
    }
    let found = candidates
        .into_iter()
        .find(|p| p.is_dir())
        .ok_or_else(|| "未找到 extensions/browser 扩展目录，请确保软件完整解压/安装".to_string())?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(&found)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&found)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&found)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    Ok(found.to_string_lossy().to_string())
}

#[tauri::command]
fn detect_installed_browsers() -> Vec<String> {
    let mut found = Vec::new();
    #[cfg(target_os = "windows")]
    {
        let pf = std::env::var("ProgramFiles").unwrap_or_default();
        let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_default();
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let checks: Vec<(&str, Vec<String>)> = vec![
            (
                "chrome",
                vec![
                    format!(r"{pf}\Google\Chrome\Application\chrome.exe"),
                    format!(r"{pf86}\Google\Chrome\Application\chrome.exe"),
                    format!(r"{local}\Google\Chrome\Application\chrome.exe"),
                ],
            ),
            (
                "edge",
                vec![
                    format!(r"{pf86}\Microsoft\Edge\Application\msedge.exe"),
                    format!(r"{pf}\Microsoft\Edge\Application\msedge.exe"),
                ],
            ),
            (
                "firefox",
                vec![
                    format!(r"{pf}\Mozilla Firefox\firefox.exe"),
                    format!(r"{pf86}\Mozilla Firefox\firefox.exe"),
                ],
            ),
            (
                "brave",
                vec![
                    format!(r"{pf}\BraveSoftware\Brave-Browser\Application\brave.exe"),
                    format!(r"{local}\BraveSoftware\Brave-Browser\Application\brave.exe"),
                ],
            ),
            ("arc", vec![format!(r"{local}\Arc\Arc.exe")]),
            (
                "opera",
                vec![
                    format!(r"{local}\Programs\Opera\opera.exe"),
                    format!(r"{local}\Programs\Opera GX\opera.exe"),
                ],
            ),
            (
                "vivaldi",
                vec![
                    format!(r"{local}\Vivaldi\Application\vivaldi.exe"),
                    format!(r"{pf}\Vivaldi\Application\vivaldi.exe"),
                ],
            ),
        ];
        for (id, paths) in checks {
            if paths.iter().any(|p| !p.is_empty() && PathBuf::from(p).is_file()) {
                found.push(id.to_string());
            }
        }
    }
    found
}

#[tauri::command]
fn read_clipboard_text() -> Option<String> {
    clipboard::read_clipboard_unicode_text()
}

#[tauri::command]
fn ignore_clipboard_url(state: State<'_, AppState>, url: String) {
    if let Ok(mut slot) = state.ignored_clipboard_url.lock() {
        *slot = Some(url.trim().to_string());
    }
}

#[tauri::command]
fn open_local_path(path: String) -> Result<(), String> {
    let target = PathBuf::from(&path);
    if !target.exists() {
        return Err(format!("文件不存在: {}", target.display()));
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &target.to_string_lossy()])
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(target)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(target)
            .spawn()
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[tauri::command]
async fn show_main_window(app: tauri::AppHandle) -> Result<(), String> {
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
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    check: UpdateCheckResult,
) -> Result<String, String> {
    let app_c = app.clone();
    state
        .engine
        .download_verified_update_with_progress(&check, move |ev| {
            let _ = app_c.emit("veloce://update-progress", &ev);
        })
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn install_update_and_restart(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    package_path: String,
) -> Result<(), String> {
    let updates_dir = state.engine.paths().data_dir.join("updates");
    std::fs::create_dir_all(&updates_dir).map_err(|e| e.to_string())?;
    let pkg = PathBuf::from(&package_path);
    if !pkg.is_file() {
        return Err("未找到已下载的更新包文件".to_string());
    }
    let canon_updates = std::fs::canonicalize(&updates_dir).map_err(|e| e.to_string())?;
    let canon_pkg = std::fs::canonicalize(&pkg).map_err(|e| e.to_string())?;
    if !canon_pkg.starts_with(&canon_updates) {
        return Err("安全校验未通过：更新包必须位于应用更新目录内".to_string());
    }

    let _ = app.emit(
        "veloce://update-progress",
        &UpdateProgressEvent {
            stage: "installing".to_string(),
            downloaded_bytes: 0,
            total_bytes: None,
            percent: 100,
        },
    );

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let pid = std::process::id();
        let current_exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let app_dir = current_exe
            .parent()
            .ok_or_else(|| "无法获取当前程序目录".to_string())?
            .to_path_buf();
        let ext = canon_pkg
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        if ext == "zip" {
            let stage_dir = updates_dir.join("staged-portable");
            let pkg_clone = canon_pkg.clone();
            let stage_clone = stage_dir.clone();
            tokio::task::spawn_blocking(move || {
                veloce_core::updater::stage_portable_update_zip(&pkg_clone, &stage_clone)
            })
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

            let script_path = updates_dir.join("apply-portable-update.ps1");
            let script = r#"$ErrorActionPreference = 'SilentlyContinue'
$targetPid = [int]$env:VELOCE_PID
for ($i = 0; $i -lt 40; $i++) {
    if (-not (Get-Process -Id $targetPid -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 500
}
$stage = $env:VELOCE_STAGE_DIR
$appDir = $env:VELOCE_APP_DIR
if (Test-Path -LiteralPath $stage) {
    Get-ChildItem -LiteralPath $stage -Force | ForEach-Object {
        if ($_.Name -eq 'data' -or $_.Name -eq 'portable.flag') { return }
        $dest = Join-Path $appDir $_.Name
        if ($_.PSIsContainer) {
            if (Test-Path -LiteralPath $dest) { Remove-Item -LiteralPath $dest -Recurse -Force }
            Copy-Item -LiteralPath $_.FullName -Destination $dest -Recurse -Force
        } else {
            Copy-Item -LiteralPath $_.FullName -Destination $dest -Force
        }
    }
    Remove-Item -LiteralPath $stage -Recurse -Force
}
if ($env:VELOCE_ZIP_PATH -and (Test-Path -LiteralPath $env:VELOCE_ZIP_PATH)) {
    Remove-Item -LiteralPath $env:VELOCE_ZIP_PATH -Force
}
Start-Process -FilePath $env:VELOCE_EXE_PATH
"#;
            std::fs::write(&script_path, script).map_err(|e| e.to_string())?;
            std::process::Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-WindowStyle",
                    "Hidden",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(&script_path)
                .env("VELOCE_PID", pid.to_string())
                .env("VELOCE_STAGE_DIR", &stage_dir)
                .env("VELOCE_APP_DIR", &app_dir)
                .env("VELOCE_EXE_PATH", &current_exe)
                .env("VELOCE_ZIP_PATH", &canon_pkg)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("无法启动便携更新程序: {e}"))?;
        } else if ext == "exe" {
            let script_path = updates_dir.join("apply-nsis-update.ps1");
            let script = r#"$ErrorActionPreference = 'SilentlyContinue'
$targetPid = [int]$env:VELOCE_PID
for ($i = 0; $i -lt 40; $i++) {
    if (-not (Get-Process -Id $targetPid -ErrorAction SilentlyContinue)) { break }
    Start-Sleep -Milliseconds 500
}
$args = "/S /UPDATE /R /D=$($env:VELOCE_APP_DIR)"
Start-Process -FilePath $env:VELOCE_INSTALLER -ArgumentList $args -Wait -WindowStyle Hidden
if ($env:VELOCE_INSTALLER -and (Test-Path -LiteralPath $env:VELOCE_INSTALLER)) {
    Remove-Item -LiteralPath $env:VELOCE_INSTALLER -Force
}
"#;
            std::fs::write(&script_path, script).map_err(|e| e.to_string())?;
            std::process::Command::new("powershell.exe")
                .args([
                    "-NoProfile",
                    "-NonInteractive",
                    "-WindowStyle",
                    "Hidden",
                    "-ExecutionPolicy",
                    "Bypass",
                    "-File",
                ])
                .arg(&script_path)
                .env("VELOCE_PID", pid.to_string())
                .env("VELOCE_INSTALLER", &canon_pkg)
                .env("VELOCE_APP_DIR", &app_dir)
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("无法启动静默更新程序: {e}"))?;
        } else {
            return Err(format!("不支持的更新包格式: .{ext}"));
        }

        let app_exit = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(180)).await;
            app_exit.state::<AppLifecycleState>().set_exiting(true);
            app_exit.exit(0);
        });
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, canon_pkg);
        Err("当前仅支持 Windows 一键自动更新".to_string())
    }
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
fn uninstall_managed_ffmpeg(state: State<'_, AppState>) -> Result<FfmpegStatus, String> {
    state
        .engine
        .uninstall_managed_ffmpeg()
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
async fn open_login_window(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    url: String,
    title: Option<String>,
) -> Result<(), String> {
    login_window::open_login_window(&app, &state.engine, &url, title.as_deref())
}

#[tauri::command]
async fn capture_login_cookies(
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
async fn close_login_window(app: tauri::AppHandle, state: State<'_, AppState>) -> Result<(), String> {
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
async fn update_preferences(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    mut prefs: Preferences,
) -> Result<Preferences, String> {
    prefs.floating_orb.opacity = prefs.floating_orb.opacity.clamp(50, 100);
    let prev_auto_start = state.engine.preferences().auto_start_silent;
    let updated = state
        .engine
        .update_preferences(prefs)
        .map_err(|e| e.to_string())?;
    // When enabled, reconcile on every save as well: a missing/corrupted Run entry
    // (or a disabled Task Manager approval flag) is then repaired without requiring
    // the user to toggle the switch off and on again.
    if prev_auto_start != updated.auto_start_silent || updated.auto_start_silent {
        if let Err(err) = protocol::sync_auto_start_registry(updated.auto_start_silent) {
            error!(error = %err, "Failed to update Windows auto-start registry entry");
            return Err(err);
        }
    }
    let has_active = state
        .engine
        .get_snapshot()
        .map(|s| s.active_count + s.queued_count > 0)
        .unwrap_or(false);
    floating_orb::sync_floating_orb(&app, updated.floating_orb_enabled, &updated.floating_orb, has_active);
    tray::sync_theme_icons_for_pref(&app, &updated.theme);
    let _ = app.emit("veloce://preferences-updated", &updated);
    Ok(updated)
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
    let saved_payload = state.pending_handoffs.lock().ok().and_then(|mut pending| {
        let idx = pending.iter().position(|p| p.handoff_id == hid);
        idx.map(|i| pending.remove(i))
    });
    let server_opt = state
        .api_server
        .lock()
        .ok()
        .and_then(|g| g.clone());
    let Some(server) = server_opt else {
        if resolution.action == "cancel" {
            return Ok(());
        }
        return Err("Local API server is not running".to_string());
    };

    match server.resolve_handoff(resolution.clone()) {
        Ok(()) => Ok(()),
        Err(veloce_core::VeloceError::TaskNotFound(_)) => {
            if resolution.action == "accept" {
                let Some(payload) = saved_payload else {
                    return Err("该下载请求已过期且缺少原始链接信息，请重新触发下载".to_string());
                };
                state
                    .engine
                    .create_task(CreateTaskRequest {
                        url: payload.url,
                        filename: resolution.filename,
                        browser_filename_hint: payload.filename_hint,
                        save_dir: resolution.save_dir.or(Some(payload.suggested_dir)),
                        max_connections: resolution
                            .max_connections
                            .or(Some(payload.default_connections)),
                        speed_limit_bps: None,
                        headers: None,
                        referer: payload.referer,
                        auto_categorize: Some(false),
                        start_immediately: Some(true),
                        protocol: None,
                        media_options: None,
                        bt_options: None,
                    })
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            } else {
                // Closing / dismissing / returning an expired or disconnected handoff must never trap the window open.
                Ok(())
            }
        }
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
fn quit_app(app: tauri::AppHandle) {
    lifecycle::request_app_exit(&app);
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

fn startup_error(message: &str) {
    error!(%message, "Veloce startup failed");
    let report = format!("Veloce {} 启动失败\n\n{message}", env!("CARGO_PKG_VERSION"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let logs = dir.join("logs");
            if std::fs::create_dir_all(&logs).is_ok() {
                let _ = std::fs::write(logs.join("startup-error.log"), &report);
            }
        }
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let text: Vec<u16> = report.encode_utf16().chain([0]).collect();
        let title: Vec<u16> = "Veloce".encode_utf16().chain([0]).collect();
        // SAFETY: both buffers are NUL-terminated and live until MessageBoxW returns.
        unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONERROR); }
    }
}

pub fn run() {
    let initial_open_arg = protocol::extract_open_arg_from_env();
    let start_silent = protocol::has_silent_arg_from_env() && initial_open_arg.is_none();
    if let Ok(paths) = AppPaths::discover() {
        if single_instance::try_activate_existing(&paths.data_dir, initial_open_arg.as_deref()) {
            return;
        }
    }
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
        .setup(move |app| {
            let fail = |reason: String| {
                startup_error(&reason);
                app.state::<AppLifecycleState>().set_exiting(true);
                app.handle().exit(1);
                Ok(())
            };
            let paths = match AppPaths::discover() {
                Ok(paths) => paths,
                Err(err) => return fail(format!("无法访问应用数据目录，请检查写入权限。\n{err}")),
            };
            info!(
                data_dir = %paths.data_dir.display(),
                portable = paths.portable_mode,
                "Starting Veloce core engine"
            );

            let location = paths.data_dir.clone();
            notify::init_windows_notifications(&location);
            let engine = match tauri::async_runtime::block_on(async { VeloceEngine::start(paths) }) {
                Ok(engine) => engine,
                Err(err) => return fail(format!("无法启动下载引擎。\n{}\n{err}", location.display())),
            };
            let power_mgr = Arc::new(PowerManager::new());
            let bg_cancel = CancellationToken::new();

            // Reconcile the Run entry on every launch so a Windows upgrade, an
            // in-place auto-update, an install-path change, or a cleanup tool that
            // removed the entry cannot leave the saved preference without a real
            // startup registration.
            let auto_start_silent = engine.preferences().auto_start_silent;
            if let Err(err) = protocol::sync_auto_start_registry(auto_start_silent) {
                error!(
                    error = %err,
                    auto_start_silent,
                    "Failed to reconcile Windows auto-start registry entry"
                );
            }

            let initial_theme = engine.preferences().theme.clone();
            if let Err(err) = tray::setup_tray(app.handle(), &initial_theme) {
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
                                let main_window = app_handle.get_webview_window("main");
                                let main_exists = main_window.is_some();
                                let orb_exists = floating_orb::is_floating_orb_visible(&app_handle);

                                if main_exists || orb_exists {
                                    let _ = app_handle.emit("veloce://snapshot", &snapshot);
                                }

                                let has_active = snapshot.active_count + snapshot.queued_count > 0;
                                if prefs.floating_orb_enabled && prefs.floating_orb.auto_hide_when_idle {
                                    let should_show_orb = has_active;
                                    if orb_exists != should_show_orb {
                                        floating_orb::sync_floating_orb(
                                            &app_handle,
                                            true,
                                            &prefs.floating_orb,
                                            has_active,
                                        );
                                    }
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

                                notifier.process_snapshot(&snapshot, false);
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
                let app_c = notifier_handle.clone();
                let payload_c = payload.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(err) = handoff_window::show_handoff_window(&app_c) {
                        error!(error = %err, "Failed to open standalone handoff dialog");
                    }
                    let _ = app_c.emit_to(
                        handoff_window::HANDOFF_WINDOW_LABEL,
                        "veloce://extension-handoff",
                        &payload_c,
                    );
                });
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

            let initial_prefs = engine.preferences();
            let show_orb = initial_prefs.floating_orb_enabled;
            let orb_cfg = initial_prefs.floating_orb.clone();
            let initial_has_active = engine
                .get_snapshot()
                .map(|s| s.active_count + s.queued_count > 0)
                .unwrap_or(false);
            let instance_cancel = bg_cancel.clone();
            app.manage(context_menu::ContextMenuState::default());
            app.manage(AppState {
                engine,
                power: power_mgr,
                bg_cancel,
                pending_clipboard_url: Mutex::new(None),
                ignored_clipboard_url: Mutex::new(None),
                pending_external_open: Mutex::new(initial_open_arg),
                pending_handoffs: Mutex::new(Vec::new()),
                api_server: Mutex::new(api_server),
                instance_guard: Mutex::new(None),
            });
            if start_silent {
                info!("Launching Veloce silently into system tray");
                lifecycle::init_webview_profile_only(app.handle());
            } else if let Err(err) = lifecycle::create_main_window(app.handle()) {
                return fail(format!("无法创建 WebView2 主窗口。\n{}\n{err}", location.display()));
            }
            match single_instance::start_listener(
                app.handle().clone(),
                location.clone(),
                instance_cancel,
            ) {
                Ok(guard) => {
                    if let Ok(mut slot) = app.state::<AppState>().instance_guard.lock() {
                        *slot = Some(guard);
                    }
                }
                Err(err) => {
                    error!(error = %err, "Failed to start single-instance wake-up listener");
                }
            }
            if show_orb {
                floating_orb::sync_floating_orb(app.handle(), true, &orb_cfg, initial_has_active);
            }
            Ok(())
        })
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                if let Some(state) = window.try_state::<AppState>() {
                    let prefs = state.engine.preferences();
                    handle_close_requested(window, api, prefs.close_behavior, prefs.lightweight_mode);
                }
            }
            tauri::WindowEvent::Resized(size) if window.label() == "main" => {
                lifecycle::save_main_window_size(window.app_handle(), size.width, size.height);
            }
            tauri::WindowEvent::Moved(pos) if window.label() == floating_orb::FLOATING_ORB_LABEL => {
                if let Some(state) = window.try_state::<AppState>() {
                    let prefs = state.engine.preferences();
                    if prefs.floating_orb.style != veloce_core::FloatingOrbStyle::Taskbar
                        && window.is_visible().unwrap_or(false)
                        && pos.x > -10000
                        && pos.y > -10000
                    {
                        lifecycle::save_orb_position(&state.engine.paths().data_dir, pos.x, pos.y);
                    }
                }
            }
            tauri::WindowEvent::Focused(false) if window.label() == context_menu::CONTEXT_MENU_LABEL => {
                context_menu::on_context_menu_focus_lost(window.app_handle());
            }
            _ => {}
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
            uninstall_managed_ffmpeg,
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
            show_floating_orb_context_menu,
            get_context_menu_payload,
            execute_context_menu_action,
            hide_context_menu,
            hide_handoff_window,
            sync_theme_icons,
            confirm_window_close,
            open_browser_extension_dir,
            detect_installed_browsers,
            read_clipboard_text,
            ignore_clipboard_url,
            open_local_path,
            show_main_window,
            get_protocol_association_status,
            register_protocol_associations,
            unregister_protocol_associations,
            check_for_updates,
            download_verified_update,
            install_update_and_restart,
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
            startup_error(&format!("无法初始化桌面应用。\n{err}"));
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
                    if let Ok(mut guard) = state.instance_guard.lock() {
                        if let Some(g) = guard.take() {
                            g.cleanup();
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
