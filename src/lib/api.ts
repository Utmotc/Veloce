import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import { open, save } from '@tauri-apps/plugin-dialog';
import { mockStore } from './previewMock';
import type {
  AppInfo,
  BatchCreateRequest,
  BatchPreviewItem,
  BtProbeResult,
  CategoryRule,
  ClipboardDetectedPayload,
  ContextMenuPayload,
  CreateTaskRequest,
  DbIntegrityReport,
  DiagnosticExportResult,
  DiskSpaceInfo,
  ExtractResult,
  FfmpegStatus,
  GlobalSnapshot,
  HandoffResolution,
  HashAlgorithm,
  HashVerifyResult,
  InstalledExtension,
  MirrorBenchmarkResult,
  PendingHandoffPayload,
  PowerState,
  Preferences,
  ProbeResult,
  ProtocolAssociationStatus,
  ResolvedResource,
  SaveVaultAccountRequest,
  ShutdownCountdownPayload,
  SpeedSchedule,
  TaskView,
  UpdateCheckResult,
  UpdateProgressEvent,
  VaultAccountSummary,
  VaultSecret,
} from './types';

export function createDefaultPreferences(): Preferences {
  return {
    defaultDownloadDir: '',
    maxConcurrentTasks: 3,
    defaultConnections: 8,
    globalSpeedLimitBps: 0,
    autoCategorize: false,
    verifyChunkSha256: true,
    theme: 'light',
    accentColor: 'zinc',
    userAgent: 'Veloce/0.10.3',
    closeBehavior: 'ask',
    lightweightMode: true,
    showTraySpeed: true,
    toastProgressEnabled: false,
    keepAwake: true,
    clipboardMonitor: true,
    proxy: {
      mode: 'system',
      customUrl: '',
      bypassList: 'localhost,127.0.0.1,::1,*.local',
      applyToDownloads: true,
      applyToMirrorProbe: false,
      applyToUpdates: true,
    },
    githubMirror: {
      enabled: true,
      pinnedMirrorId: null,
      mirrors: [],
    },
    api: {
      enabled: true,
      port: 17890,
      token: '',
      extensionConfirmDownloads: true,
      extensionCancelCooldown: false,
    },
    automation: {
      webhookEnabled: false,
      webhookUrl: '',
      webhookSecret: '',
      webhookOnComplete: true,
      webhookOnFail: true,
      postScriptEnabled: false,
      postScriptCommand: '',
    },
    bt: {
      enabled: true,
      listenPort: 42068,
      enableDht: true,
      stopSeedingOnComplete: true,
      maxSeedRatio: 1.0,
      trackers: [],
    },
    autoExtract: {
      enabled: false,
      createSubfolder: true,
      deleteArchiveToTrash: false,
    },
    updater: {
      channel: 'stable',
      manifestUrl: '',
      publicKey: '',
      autoCheck: false,
    },
    floatingOrbEnabled: false,
    floatingOrb: {
      style: 'bar',
      taskbarSlot: 'left',
      alwaysOnTop: true,
      showSpeed: true,
      showTaskCount: true,
      opacity: 95,
      autoHideWhenIdle: false,
    },
    directoryPresets: [],
    clipboardAutoOpen: true,
    interceptedBrowsers: ['chrome', 'edge', 'firefox'],
    autoStartSilent: false,
  };
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export const api = {
  async getAppInfo(): Promise<AppInfo> {
    if (!isTauriRuntime()) {
      return {
        version: '0.10.3',
        portableMode: true,
        dataDir: './data',
        dbPath: './data/veloce.db',
        apiBoundPort: 17890,
      };
    }
    return invoke<AppInfo>('get_app_info');
  },

  async getDiskSpace(path?: string | null): Promise<DiskSpaceInfo | null> {
    if (!isTauriRuntime()) {
      return {
        path: 'C:\\',
        totalBytes: 512 * 1024 ** 3,
        freeBytes: 184 * 1024 ** 3,
        usedBytes: 328 * 1024 ** 3,
      };
    }
    try {
      return await invoke<DiskSpaceInfo>('get_disk_space', { path: path ?? null });
    } catch {
      return null;
    }
  },

  async getSnapshot(): Promise<GlobalSnapshot> {
    if (!isTauriRuntime()) {
      return mockStore.getSnapshot();
    }
    return invoke<GlobalSnapshot>('get_snapshot');
  },

  async listenSnapshot(cb: (snap: GlobalSnapshot) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return mockStore.subscribe(cb);
    return listen<GlobalSnapshot>('veloce://snapshot', (ev) => cb(ev.payload));
  },

  async listenShutdownCountdown(
    cb: (payload: ShutdownCountdownPayload) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<ShutdownCountdownPayload>('veloce://shutdown-countdown', (ev) =>
      cb(ev.payload)
    );
  },

  async listenClipboardDetected(
    cb: (payload: ClipboardDetectedPayload) => void,
    targetWindow?: string
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<ClipboardDetectedPayload>(
      'veloce://clipboard-detected',
      (ev) => cb(ev.payload),
      // Clipboard events are window-targeted. Without an explicit target Tauri's
      // JS listen() defaults to `Any`, which makes the main window receive events
      // intended only for the standalone handoff panel (and vice versa).
      targetWindow ? { target: targetWindow } : undefined
    );
  },

  async getTaskDetail(taskId: string): Promise<TaskView> {
    return invoke<TaskView>('get_task_detail', { taskId });
  },

  async probeUrl(
    url: string,
    headers?: Record<string, string> | null,
    referer?: string | null
  ): Promise<ProbeResult> {
    return invoke<ProbeResult>('probe_url', {
      url,
      headers: headers ?? null,
      referer: referer ?? null,
    });
  },

  async previewBatchNames(
    urls: string[],
    renameTemplate?: string | null,
    saveDir?: string | null,
    autoCategorize?: boolean | null
  ): Promise<BatchPreviewItem[]> {
    return invoke<BatchPreviewItem[]>('preview_batch_names', {
      urls,
      renameTemplate: renameTemplate ?? null,
      saveDir: saveDir ?? null,
      autoCategorize: autoCategorize ?? null,
    });
  },

  async createTask(req: CreateTaskRequest): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.createTask(req);
      return;
    }
    await invoke('create_task', { req });
  },

  async createBatchTasks(req: BatchCreateRequest): Promise<void> {
    if (!isTauriRuntime()) {
      req.urls.forEach((url) => mockStore.createTask({ url, saveDir: req.saveDir }));
      return;
    }
    await invoke('create_batch_tasks', { req });
  },

  async pauseTask(taskId: string): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.pauseTask(taskId);
      return;
    }
    await invoke('pause_task', { taskId });
  },

  async resumeTask(taskId: string): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.resumeTask(taskId);
      return;
    }
    await invoke('resume_task', { taskId });
  },

  async retryTask(taskId: string): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.resumeTask(taskId);
      return;
    }
    await invoke('retry_task', { taskId });
  },

  async pauseAll(): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.pauseAll();
      return;
    }
    await invoke('pause_all');
  },

  async resumeAll(): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.resumeAll();
      return;
    }
    await invoke('resume_all');
  },

  async updateTaskSpeedLimit(taskId: string, speedLimitBps: number): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('update_task_speed_limit', { taskId, speedLimitBps });
  },

  async deleteTask(taskId: string, deleteFiles: boolean): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.deleteTask(taskId);
      return;
    }
    await invoke('delete_task', { taskId, deleteFiles });
  },

  async renameCompletedTask(taskId: string, newFilename: string): Promise<void> {
    await invoke('rename_completed_task', { taskId, newFilename });
  },

  async verifyTaskHash(
    taskId: string,
    algorithm: HashAlgorithm,
    expected?: string | null
  ): Promise<HashVerifyResult> {
    return invoke<HashVerifyResult>('verify_task_hash', {
      taskId,
      algorithm,
      expected: expected ?? null,
    });
  },

  async getPreferences(): Promise<Preferences> {
    const defaults = createDefaultPreferences();
    const raw = !isTauriRuntime()
      ? mockStore.getPrefs(defaults)
      : await invoke<Preferences>('get_preferences');
    return {
      ...defaults,
      ...raw,
      floatingOrb: {
        ...defaults.floatingOrb,
        ...(raw.floatingOrb ?? {}),
      },
      directoryPresets: Array.isArray(raw.directoryPresets) ? raw.directoryPresets : [],
      clipboardAutoOpen:
        typeof raw.clipboardAutoOpen === 'boolean' ? raw.clipboardAutoOpen : true,
      interceptedBrowsers: Array.isArray(raw.interceptedBrowsers)
        ? raw.interceptedBrowsers
        : [...defaults.interceptedBrowsers],
    };
  },

  async updatePreferences(prefs: Preferences): Promise<Preferences> {
    if (!isTauriRuntime()) {
      return mockStore.updatePrefs(prefs);
    }
    return invoke<Preferences>('update_preferences', { prefs });
  },

  async listCategoryRules(): Promise<CategoryRule[]> {
    if (!isTauriRuntime()) return [];
    return invoke<CategoryRule[]>('list_category_rules');
  },

  async saveCategoryRule(rule: CategoryRule): Promise<CategoryRule> {
    return invoke<CategoryRule>('save_category_rule', { rule });
  },

  async deleteCategoryRule(id: string): Promise<void> {
    await invoke('delete_category_rule', { id });
  },

  async listSpeedSchedules(): Promise<SpeedSchedule[]> {
    if (!isTauriRuntime()) return [];
    return invoke<SpeedSchedule[]>('list_speed_schedules');
  },

  async saveSpeedSchedule(schedule: SpeedSchedule): Promise<SpeedSchedule> {
    return invoke<SpeedSchedule>('save_speed_schedule', { schedule });
  },

  async deleteSpeedSchedule(id: string): Promise<void> {
    await invoke('delete_speed_schedule', { id });
  },

  async getMirrorBenchmarks(): Promise<MirrorBenchmarkResult[]> {
    if (!isTauriRuntime()) return [];
    return invoke<MirrorBenchmarkResult[]>('get_mirror_benchmarks');
  },

  async benchmarkGithubMirrors(testUrl?: string | null): Promise<MirrorBenchmarkResult[]> {
    return invoke<MirrorBenchmarkResult[]>('benchmark_github_mirrors', {
      testUrl: testUrl ?? null,
    });
  },

  async detectSystemProxy(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string | null>('detect_system_proxy');
  },

  async checkDbIntegrity(): Promise<DbIntegrityReport> {
    return invoke<DbIntegrityReport>('check_db_integrity');
  },

  async exportDiagnosticsZip(targetDir?: string | null): Promise<DiagnosticExportResult> {
    return invoke<DiagnosticExportResult>('export_diagnostics_zip', {
      targetDir: targetDir ?? null,
    });
  },

  async getPowerState(): Promise<PowerState> {
    if (!isTauriRuntime()) {
      return {
        keepAwakeActive: false,
        shutdownArmed: false,
        shutdownCountdownActive: false,
        shutdownRemainingSeconds: 0,
      };
    }
    return invoke<PowerState>('get_power_state');
  },

  async setShutdownAfterComplete(armed: boolean): Promise<PowerState> {
    return invoke<PowerState>('set_shutdown_after_complete', { armed });
  },

  async cancelShutdown(): Promise<PowerState> {
    return invoke<PowerState>('cancel_shutdown');
  },

  async confirmWindowClose(action: 'minimize_to_tray' | 'exit', remember: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('confirm_window_close', { action, remember });
  },

  async listenCloseConfirmRequested(cb: () => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen('veloce://close-confirm-requested', () => cb());
  },

  async showFloatingOrbContextMenu(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('show_floating_orb_context_menu');
  },

  async snapFloatingOrbToTaskbar(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('snap_floating_orb_to_taskbar');
  },

  async openBrowserExtensionDir(): Promise<string> {
    if (!isTauriRuntime()) return 'extensions/browser';
    return invoke<string>('open_browser_extension_dir');
  },

  async detectInstalledBrowsers(): Promise<string[]> {
    if (!isTauriRuntime()) return ['chrome', 'edge'];
    return invoke<string[]>('detect_installed_browsers');
  },

  async takePendingClipboardUrl(): Promise<ClipboardDetectedPayload | null> {
    if (!isTauriRuntime()) return null;
    return invoke<ClipboardDetectedPayload | null>('take_pending_clipboard_url');
  },

  async ignoreClipboardUrl(url: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('ignore_clipboard_url', { url });
  },

  async consumeClipboardUrl(url: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('consume_clipboard_url', { url });
  },

  async openLocalPath(path: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('open_local_path', { path });
  },

  async regenerateApiToken(): Promise<Preferences> {
    return invoke<Preferences>('regenerate_api_token');
  },

  async listPendingHandoffs(): Promise<PendingHandoffPayload[]> {
    if (!isTauriRuntime()) return [];
    return invoke<PendingHandoffPayload[]>('list_pending_handoffs');
  },

  async resolveExtensionHandoff(resolution: HandoffResolution): Promise<void> {
    await invoke('resolve_extension_handoff', { resolution });
  },

  async listenExtensionHandoff(
    cb: (payload: PendingHandoffPayload) => void
  ): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<PendingHandoffPayload>('veloce://extension-handoff', (ev) => cb(ev.payload));
  },

  async quitApp(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('quit_app');
  },

  async revealInFolder(saveDir: string, filename?: string | null): Promise<void> {
    await invoke('reveal_in_folder', { saveDir, filename: filename ?? null });
  },

  async openTaskFile(saveDir: string, filename: string): Promise<void> {
    await invoke('open_task_file', { saveDir, filename });
  },

  async pickDirectory(defaultPath?: string): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath,
    });
    return typeof selected === 'string' ? selected : null;
  },

  async pickFile(filters?: { name: string; extensions: string[] }[]): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    const selected = await open({
      directory: false,
      multiple: false,
      filters,
    });
    return typeof selected === 'string' ? selected : null;
  },

  async pickSaveFile(defaultPath?: string, filters?: { name: string; extensions: string[] }[]): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    const selected = await save({ defaultPath, filters });
    return typeof selected === 'string' ? selected : null;
  },

  // Phase 4: Smart Resolve (JS Extensions + HLS/DASH + HTTP)
  async resolveInput(
    input: string,
    headers?: Record<string, string> | null,
    referer?: string | null
  ): Promise<ResolvedResource> {
    return invoke<ResolvedResource>('resolve_input', {
      input,
      headers: headers ?? null,
      referer: referer ?? null,
    });
  },

  async finishLiveRecording(taskId: string): Promise<void> {
    await invoke('finish_live_recording', { taskId });
  },

  // Phase 4: FFmpeg
  async getFfmpegStatus(): Promise<FfmpegStatus> {
    if (!isTauriRuntime()) {
      return { available: false, source: 'none', path: null, version: null };
    }
    return invoke<FfmpegStatus>('get_ffmpeg_status');
  },

  async installManagedFfmpeg(): Promise<FfmpegStatus> {
    return invoke<FfmpegStatus>('install_managed_ffmpeg');
  },

  async uninstallManagedFfmpeg(): Promise<FfmpegStatus> {
    if (!isTauriRuntime()) {
      return { available: false, source: 'none', path: null, version: null };
    }
    return invoke<FfmpegStatus>('uninstall_managed_ffmpeg');
  },

  // Phase 4: Credential Vault & Isolated Login Window
  async listVaultAccounts(): Promise<VaultAccountSummary[]> {
    if (!isTauriRuntime()) return mockStore.listVaultAccounts();
    return invoke<VaultAccountSummary[]>('list_vault_accounts');
  },

  async saveVaultAccount(req: SaveVaultAccountRequest): Promise<VaultAccountSummary> {
    return invoke<VaultAccountSummary>('save_vault_account', { req });
  },

  async getVaultSecret(id: string): Promise<VaultSecret | null> {
    return invoke<VaultSecret | null>('get_vault_secret', { id });
  },

  async deleteVaultAccount(id: string): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.deleteVaultAccount(id);
      return;
    }
    await invoke('delete_vault_account', { id });
  },

  async exportVaultBackup(password: string, outPath: string): Promise<string> {
    return invoke<string>('export_vault_backup', { password, outPath });
  },

  async importVaultBackup(password: string, backupPath: string): Promise<number> {
    return invoke<number>('import_vault_backup', { password, backupPath });
  },

  async openLoginWindow(url: string, title?: string | null): Promise<void> {
    await invoke('open_login_window', { url, title: title ?? null });
  },

  async captureLoginCookies(
    siteKey: string,
    displayName: string,
    url: string,
    isPrimary: boolean
  ): Promise<VaultAccountSummary> {
    return invoke<VaultAccountSummary>('capture_login_cookies', {
      siteKey,
      displayName,
      url,
      isPrimary,
    });
  },

  async closeLoginWindow(): Promise<void> {
    await invoke('close_login_window');
  },

  // Phase 4: Sandboxed JS Extensions
  async listExtensions(): Promise<InstalledExtension[]> {
    if (!isTauriRuntime()) return mockStore.listExtensions();
    return invoke<InstalledExtension[]>('list_extensions');
  },

  async installExtensionFromDir(dirPath: string): Promise<InstalledExtension> {
    return invoke<InstalledExtension>('install_extension_from_dir', { dirPath });
  },

  async setExtensionEnabled(id: string, enabled: boolean): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.setExtensionEnabled(id, enabled);
      return;
    }
    await invoke('set_extension_enabled', { id, enabled });
  },

  async uninstallExtension(id: string): Promise<void> {
    if (!isTauriRuntime()) {
      mockStore.uninstallExtension(id);
      return;
    }
    await invoke('uninstall_extension', { id });
  },

  async installBuiltinExtensions(): Promise<InstalledExtension[]> {
    return invoke<InstalledExtension[]>('install_builtin_extensions');
  },

  // Phase 5: BitTorrent, Auto-Extract, Floating Orb, Protocol Association & Updater
  async probeBtFile(path: string): Promise<BtProbeResult> {
    return invoke<BtProbeResult>('probe_bt_file', { path });
  },

  async extractTaskArchive(taskId: string): Promise<ExtractResult> {
    return invoke<ExtractResult>('extract_task_archive', { taskId });
  },

  async toggleFloatingOrb(show: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('toggle_floating_orb', { show });
  },

  async readClipboardText(): Promise<string | null> {
    if (isTauriRuntime()) {
      return invoke<string | null>('read_clipboard_text');
    }
    try {
      return (await navigator.clipboard.readText()) || null;
    } catch {
      return null;
    }
  },

  async listenPreferencesUpdated(cb: (prefs: Preferences) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<Preferences>('veloce://preferences-updated', (ev) => cb(ev.payload));
  },

  async showMainWindow(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('show_main_window');
  },

  async getProtocolAssociationStatus(): Promise<ProtocolAssociationStatus> {
    if (!isTauriRuntime()) {
      return {
        supported: false,
        magnetRegistered: false,
        veloceSchemeRegistered: false,
        torrentFileRegistered: false,
      };
    }
    return invoke<ProtocolAssociationStatus>('get_protocol_association_status');
  },

  async registerProtocolAssociations(): Promise<ProtocolAssociationStatus> {
    return invoke<ProtocolAssociationStatus>('register_protocol_associations');
  },

  async unregisterProtocolAssociations(): Promise<ProtocolAssociationStatus> {
    return invoke<ProtocolAssociationStatus>('unregister_protocol_associations');
  },

  async checkForUpdates(): Promise<UpdateCheckResult> {
    return invoke<UpdateCheckResult>('check_for_updates');
  },

  async downloadVerifiedUpdate(check: UpdateCheckResult): Promise<string> {
    return invoke<string>('download_verified_update', { check });
  },

  async listenUpdateProgress(cb: (ev: UpdateProgressEvent) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<UpdateProgressEvent>('veloce://update-progress', (ev) => cb(ev.payload));
  },

  async installUpdateAndRestart(packagePath: string, targetVersion?: string | null): Promise<void> {
    await invoke('install_update_and_restart', { packagePath, targetVersion: targetVersion ?? null });
  },

  async takePendingExternalOpen(): Promise<string | null> {
    if (!isTauriRuntime()) return null;
    return invoke<string | null>('take_pending_external_open');
  },

  async listenExternalOpen(cb: (target: string) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<string>('veloce://external-open', (ev) => cb(ev.payload));
  },

  async getContextMenuPayload(): Promise<ContextMenuPayload | null> {
    if (!isTauriRuntime()) return null;
    return invoke<ContextMenuPayload | null>('get_context_menu_payload');
  },

  async executeContextMenuAction(action: string): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('execute_context_menu_action', { action });
  },

  async hideContextMenu(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('hide_context_menu');
  },

  async listenContextMenuOpen(cb: (payload: ContextMenuPayload) => void): Promise<UnlistenFn> {
    if (!isTauriRuntime()) return () => {};
    return listen<ContextMenuPayload>('veloce://context-menu-open', (ev) => cb(ev.payload));
  },

  async hideHandoffWindow(): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('hide_handoff_window');
  },

  async syncThemeIcons(isDark: boolean): Promise<void> {
    if (!isTauriRuntime()) return;
    await invoke('sync_theme_icons', { isDark });
  },
};
