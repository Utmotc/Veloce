<script lang="ts">
  import { onDestroy, untrack } from 'svelte';
  import { initialAppearance, type AppearancePreview, type UiAppearance } from '../appearance.svelte';
  import AppearancePane from './AppearancePane.svelte';
  import type { SettingsTab } from '../types';
  import { CHANGELOG_ENTRIES } from '../changelog';
  import { animateTabPanel } from '../motion';
  import { ChevronDown, Settings2 } from 'lucide-svelte';
  import { openUrl } from '@tauri-apps/plugin-opener';
  import { api, createDefaultPreferences, isTauriRuntime } from '../api';
  import { formatSpeed, formatBytes } from '../format';
  import {
    Dialog,
    Button,
    Badge,
    Input,
    Textarea,
    Select,
    Slider,
    Checkbox,
    Switch,
    Separator,
    CloseDotButton,
  } from './ui';
  import type {
    AppInfo,
    CategoryRule,
    DbIntegrityReport,
    DiagnosticExportResult,
    DirectoryPreset,
    FfmpegStatus,
    InstalledExtension,
    MirrorBenchmarkResult,
    Preferences,
    ProtocolAssociationStatus,
    SpeedSchedule,
    UpdateCheckResult,
    UpdateProgressEvent,
    VaultAccountSummary,
  } from '../types';
  import {
    X,
    Sliders,
    Palette,
    FolderTree,
    FolderOpen,
    Plus,
    Trash2,
    Check,
    Sun,
    Moon,
    Monitor,
    Globe,
    Clock,
    Stethoscope,
    RefreshCw,
    Loader2,
    ShieldCheck,
    AlertTriangle,
    Download,
    Plug,
    Copy,
    KeyRound,
    Film,
    HardDriveDownload,
    PictureInPicture2,
    ArrowDownToLine,
    Sparkles,
    Compass,
    Tag,
    Pause,
    ExternalLink,
    Info,
    Store,
    ShieldAlert,
  } from 'lucide-svelte';

  interface Props {
    prefs: Preferences;
    appInfo: AppInfo | null;
    initialTab?: SettingsTab;
    onPreview: (next: AppearancePreview | null) => void;
    onClose: () => void;
    onSaved: (next: Preferences) => void;
    onNotify: (msg: string, isError?: boolean) => void;
  }

  let { prefs, appInfo, initialTab = 'general', onPreview, onClose, onSaved, onNotify }: Props = $props();

  let tab = $state<SettingsTab>('general');
  let advanced = $state(false);
  let saving = $state(false);
  let saveState = $state<'idle' | 'saving' | 'saved' | 'error'>('idle');
  let hydrated = $state(false);
  let lastSavedSig = $state('');
  let saveTimer: ReturnType<typeof setTimeout> | null = null;
  let savedBadgeTimer: ReturnType<typeof setTimeout> | null = null;
  let look = $state<UiAppearance>({ ...initialAppearance });
  let draft = $state<Preferences>(createDefaultPreferences());
  let content: HTMLDivElement;
  function selectTab(id: SettingsTab) {
    tab = id;
    content?.scrollTo(0, 0);
    queueMicrotask(() => animateTabPanel(content));
  }
  let appliedInitialTab = false;
  $effect(() => {
    if (!appliedInitialTab) {
      appliedInitialTab = true;
      tab = initialTab;
      advanced = !tabs.some((t) => t.id === tab);
    }
  });
  let showToken = $state(false);
  let globalLimitKbps = $state(0);

  // Quick Directory Presets state
  let newPresetName = $state('');
  let newPresetPath = $state('');

  // Updater state
  let downloadedUpdatePath = $state<string | null>(null);
  let updateProgress = $state<UpdateProgressEvent | null>(null);
  let applyingUpdate = $state(false);
  let showAdvancedUpdate = $state(false);
  let expandedChangelogVersion = $state<string>(CHANGELOG_ENTRIES[0]?.version ?? '0.10.2');

  // Set store URLs once approved on Edge Add-ons / Firefox AMO to enable one-click install buttons.
  const EDGE_STORE_URL = '';
  const FIREFOX_STORE_URL = '';

  const browserOptions = [
    { id: 'chrome', label: 'Google Chrome', hint: 'Chrome / Chromium 内核' },
    { id: 'edge', label: 'Microsoft Edge', hint: 'Windows 默认浏览器' },
    { id: 'firefox', label: 'Mozilla Firefox', hint: 'Gecko 内核' },
  ] as const;

  function openExternalLink(url: string) {
    if (!url) return;
    if (isTauriRuntime()) {
      void openUrl(url).catch(() => window.open(url, '_blank'));
    } else {
      window.open(url, '_blank');
    }
  }

  // Category rules state
  let rules = $state<CategoryRule[]>([]);
  let newRuleName = $state('');
  let newRuleExts = $state('');
  let newRuleDir = $state('');
  let newRuleMode = $state<'relative' | 'absolute'>('relative');

  // Network & Mirror state
  let detectedProxy = $state<string | null>(null);
  let benchmarks = $state<MirrorBenchmarkResult[]>([]);
  let benchmarking = $state(false);
  let newMirrorName = $state('');
  let newMirrorPrefix = $state('');

  // Speed schedules state
  let schedules = $state<SpeedSchedule[]>([]);
  let newSchName = $state('');
  let newSchDays = $state(0b0001_1111); // Mon-Fri default
  let newSchStart = $state('09:00');
  let newSchEnd = $state('18:00');
  let newSchLimitKbps = $state(2048);

  // Diagnostics state
  let integrityReport = $state<DbIntegrityReport | null>(null);
  let checkingIntegrity = $state(false);
  let exportingDiag = $state(false);
  let lastExport = $state<DiagnosticExportResult | null>(null);

  // Phase 4: Extensions & FFmpeg state
  let extensions = $state<InstalledExtension[]>([]);
  let ffmpegStatus = $state<FfmpegStatus | null>(null);
  let installingFfmpeg = $state(false);

  // Phase 4: Credential Vault & Isolated Login Window state
  let vaultAccounts = $state<VaultAccountSummary[]>([]);
  let vSiteKey = $state('');
  let vDisplayName = $state('');
  let vDomain = $state('');
  let vCookie = $state('');
  let vToken = $state('');
  let vIsPrimary = $state(true);
  let loginUrl = $state('');
  let loginSiteKey = $state('');
  let loginDisplayName = $state('');
  let loginWindowOpen = $state(false);
  let vaultBackupPassword = $state('');

  // Phase 5: BitTorrent, Protocol Associations, Floating Orb & Updater
  let btTrackersText = $state('');
  let protocolStatus = $state<ProtocolAssociationStatus | null>(null);
  let updateResult = $state<UpdateCheckResult | null>(null);
  let checkingUpdate = $state(false);
  let downloadingUpdate = $state(false);

  const dayLabels = [
    { bit: 0, label: '一' },
    { bit: 1, label: '二' },
    { bit: 2, label: '三' },
    { bit: 3, label: '四' },
    { bit: 4, label: '五' },
    { bit: 5, label: '六' },
    { bit: 6, label: '日' },
  ];

  function buildPayload(): Preferences {
    return {
      ...draft,
      appearance: { ...look },
      globalSpeedLimitBps: Math.max(0, Number(globalLimitKbps) || 0) * 1024,
      directoryPresets: draft.directoryPresets.map((p) => ({
        id: p.id,
        name: p.name.trim(),
        path: p.path.trim(),
      })),
      interceptedBrowsers: [...draft.interceptedBrowsers],
      bt: {
        ...draft.bt,
        trackers: btTrackersText
          .split(/\r?\n/)
          .map((s) => s.trim())
          .filter(Boolean),
      },
    };
  }

  function cloneFromPrefs(src: Preferences) {
    const defaults = createDefaultPreferences();
    look = { ...(src.appearance ?? initialAppearance) };
    draft = {
      ...defaults,
      ...src,
      proxy: { ...src.proxy },
      githubMirror: {
        ...src.githubMirror,
        mirrors: src.githubMirror.mirrors.map((m) => ({ ...m })),
      },
      api: { ...src.api },
      automation: { ...src.automation },
      bt: { ...src.bt, trackers: [...src.bt.trackers] },
      autoExtract: { ...src.autoExtract },
      updater: { ...src.updater },
      floatingOrb: {
        ...defaults.floatingOrb,
        ...(src.floatingOrb ?? {}),
        style: src.floatingOrb?.style === 'circle' ? 'circle' : 'bar',
      },
      directoryPresets: (src.directoryPresets ?? []).map((p) => ({ ...p })),
      clipboardAutoOpen:
        typeof src.clipboardAutoOpen === 'boolean' ? src.clipboardAutoOpen : true,
      interceptedBrowsers: Array.isArray(src.interceptedBrowsers)
        ? [...src.interceptedBrowsers]
        : [...defaults.interceptedBrowsers],
    };
    btTrackersText = src.bt.trackers.join('\n');
    globalLimitKbps = Math.round(src.globalSpeedLimitBps / 1024);
  }

  $effect(() => {
    if (!hydrated) {
      cloneFromPrefs(prefs);
      lastSavedSig = JSON.stringify(buildPayload());
      hydrated = true;
    }
  });

  // Load secondary lists once on open
  let installedBrowsers = $state<string[]>([]);
  let listsLoaded = false;
  $effect(() => {
    if (listsLoaded) return;
    listsLoaded = true;
    api.listCategoryRules().then((r) => (rules = r)).catch(() => {});
    api.listSpeedSchedules().then((s) => (schedules = s)).catch(() => {});
    api.detectSystemProxy().then((p) => (detectedProxy = p)).catch(() => {});
    api.getMirrorBenchmarks().then((b) => (benchmarks = b)).catch(() => {});
    api.listExtensions().then((e) => (extensions = e)).catch(() => {});
    api.getFfmpegStatus().then((f) => (ffmpegStatus = f)).catch(() => {});
    api.listVaultAccounts().then((a) => (vaultAccounts = a)).catch(() => {});
    api.getProtocolAssociationStatus().then((p) => (protocolStatus = p)).catch(() => {});
    api.detectInstalledBrowsers().then((b) => (installedBrowsers = b)).catch(() => {});
  });

  // Sync external closeBehavior updates ONLY when prefs.closeBehavior genuinely changes from outside
  // (never track draft.closeBehavior here, otherwise user selection snaps back before debounced save runs!)
  let lastPropCloseBehavior = $state<Preferences['closeBehavior'] | null>(null);
  let liveAppInfo = $state<AppInfo | null>(null);
  const currentAppInfo = $derived(liveAppInfo ?? appInfo);
  $effect(() => {
    const incoming = prefs.closeBehavior;
    if (!hydrated) {
      lastPropCloseBehavior = incoming;
      return;
    }
    if (lastPropCloseBehavior !== null && incoming !== lastPropCloseBehavior) {
      lastPropCloseBehavior = incoming;
      untrack(() => {
        if (draft.closeBehavior !== incoming) {
          draft.closeBehavior = incoming;
          lastSavedSig = JSON.stringify(buildPayload());
        }
      });
    } else if (lastPropCloseBehavior === null) {
      lastPropCloseBehavior = incoming;
    }
  });

  // Poll extension connection status while viewing the browser takeover tab
  $effect(() => {
    if (tab !== 'browser') return;
    let active = true;
    const refresh = () => {
      api.getAppInfo().then((info) => {
        if (active) liveAppInfo = info;
      }).catch(() => {});
    };
    refresh();
    const timer = setInterval(refresh, 2500);
    let unlistenUpdate: (() => void) | null = null;
    void api.listenUpdateProgress((ev) => {
      if (active) updateProgress = ev;
    }).then((fn) => {
      if (active) unlistenUpdate = fn;
      else fn();
    });
    return () => {
      active = false;
      clearInterval(timer);
      if (unlistenUpdate) unlistenUpdate();
    };
  });

  // Live preview appearance
  $effect(() => {
    if (!hydrated) return;
    onPreview({ theme: draft.theme, accentColor: draft.accentColor, appearance: { ...look } });
  });

  // Diff-driven debounced real-time auto-save (never saves when nothing changed)
  $effect(() => {
    if (!hydrated) return;
    const payload = buildPayload();
    const sig = JSON.stringify(payload);
    if (sig === lastSavedSig) return;

    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(() => {
      void persistPayload(payload, sig);
    }, 260);
  });

  async function persistPayload(payload: Preferences, sig: string) {
    if (saving) {
      if (saveTimer) clearTimeout(saveTimer);
      saveTimer = setTimeout(() => {
        const latest = buildPayload();
        const latestSig = JSON.stringify(latest);
        if (latestSig !== lastSavedSig) void persistPayload(latest, latestSig);
      }, 150);
      return;
    }
    saving = true;
    saveState = 'saving';
    try {
      const updated = await api.updatePreferences(payload);
      lastSavedSig = sig;
      onSaved(updated);
      saveState = 'saved';
      if (savedBadgeTimer) clearTimeout(savedBadgeTimer);
      savedBadgeTimer = setTimeout(() => {
        if (saveState === 'saved') saveState = 'idle';
      }, 1800);
    } catch (err) {
      saveState = 'error';
      onNotify(`自动保存失败：${err}`, true);
    } finally {
      saving = false;
    }
  }

  async function flushAndClose() {
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    const payload = buildPayload();
    const sig = JSON.stringify(payload);
    if (hydrated && sig !== lastSavedSig) {
      await persistPayload(payload, sig);
    }
    onClose();
  }

  onDestroy(() => {
    if (saveTimer) clearTimeout(saveTimer);
    if (savedBadgeTimer) clearTimeout(savedBadgeTimer);
    onPreview(null);
  });

  async function chooseDefaultDir() {
    const picked = await api.pickDirectory(draft.defaultDownloadDir);
    if (picked) draft.defaultDownloadDir = picked;
  }

  async function chooseNewPresetDir() {
    const picked = await api.pickDirectory(newPresetPath || draft.defaultDownloadDir);
    if (picked) newPresetPath = picked;
  }

  function addDirectoryPreset() {
    const name = newPresetName.trim();
    const path = newPresetPath.trim();
    if (!name || !path) {
      onNotify('请填写快捷标签名称并选择下载目录', true);
      return;
    }
    const item: DirectoryPreset = {
      id: `preset-${Date.now()}`,
      name,
      path,
    };
    draft.directoryPresets = [...draft.directoryPresets, item];
    newPresetName = '';
    newPresetPath = '';
  }

  function removeDirectoryPreset(id: string) {
    draft.directoryPresets = draft.directoryPresets.filter((p) => p.id !== id);
  }

  function toggleBrowserIntercept(browserId: string) {
    const exists = draft.interceptedBrowsers.includes(browserId);
    if (exists) {
      draft.interceptedBrowsers = draft.interceptedBrowsers.filter((b) => b !== browserId);
    } else {
      draft.interceptedBrowsers = [...draft.interceptedBrowsers, browserId];
    }
  }

  async function savePreferences() {
    if (saveTimer) {
      clearTimeout(saveTimer);
      saveTimer = null;
    }
    const payload = buildPayload();
    const sig = JSON.stringify(payload);
    if (sig !== lastSavedSig) {
      await persistPayload(payload, sig);
    }
  }

  // Mirror actions
  async function runMirrorBenchmark() {
    benchmarking = true;
    try {
      await api.updatePreferences({
        ...draft,
        globalSpeedLimitBps: Math.max(0, globalLimitKbps) * 1024,
      });
      benchmarks = await api.benchmarkGithubMirrors();
      onNotify('GitHub 镜像并发测速完成');
    } catch (err) {
      onNotify(`测速失败：${err}`, true);
    } finally {
      benchmarking = false;
    }
  }

  function addCustomMirror() {
    const name = newMirrorName.trim();
    let prefix = newMirrorPrefix.trim();
    if (!name || !prefix) {
      onNotify('请填写镜像名称和前缀地址', true);
      return;
    }
    if (!prefix.startsWith('http://') && !prefix.startsWith('https://')) {
      prefix = `https://${prefix}`;
    }
    if (!prefix.endsWith('/')) prefix += '/';
    draft.githubMirror.mirrors = [
      ...draft.githubMirror.mirrors,
      { id: `custom-${Date.now()}`, name, prefix, enabled: true },
    ];
    newMirrorName = '';
    newMirrorPrefix = '';
  }

  function removeMirror(id: string) {
    draft.githubMirror.mirrors = draft.githubMirror.mirrors.filter((m) => m.id !== id);
    if (draft.githubMirror.pinnedMirrorId === id) {
      draft.githubMirror.pinnedMirrorId = null;
    }
  }

  function findBenchmark(id: string): MirrorBenchmarkResult | undefined {
    return benchmarks.find((b) => b.id === id);
  }

  // Speed schedule helpers
  function timeToMin(t: string): number {
    const [h, m] = t.split(':').map((v) => parseInt(v, 10) || 0);
    return Math.max(0, Math.min(1439, h * 60 + m));
  }

  function minToTime(min: number): string {
    const h = Math.floor(min / 60);
    const m = min % 60;
    return `${String(h).padStart(2, '0')}:${String(m).padStart(2, '0')}`;
  }

  function formatDaysMask(mask: number): string {
    if (mask === 0b0111_1111) return '每天';
    if (mask === 0b0001_1111) return '工作日';
    if (mask === 0b0110_0000) return '周末';
    return dayLabels
      .filter((d) => (mask & (1 << d.bit)) !== 0)
      .map((d) => `周${d.label}`)
      .join(' ');
  }

  function toggleDayBit(bit: number) {
    newSchDays ^= 1 << bit;
  }

  async function addSchedule() {
    if (!newSchName.trim() || newSchDays === 0) {
      onNotify('请填写计划名称并至少选择一天', true);
      return;
    }
    try {
      await api.saveSpeedSchedule({
        id: '',
        name: newSchName.trim(),
        daysMask: newSchDays,
        startMinute: timeToMin(newSchStart),
        endMinute: timeToMin(newSchEnd),
        downloadBps: Math.max(0, newSchLimitKbps) * 1024,
        enabled: true,
      });
      newSchName = '';
      schedules = await api.listSpeedSchedules();
      onNotify('已添加定时限速计划');
    } catch (err) {
      onNotify(`添加计划失败：${err}`, true);
    }
  }

  async function toggleSchedule(s: SpeedSchedule) {
    try {
      await api.saveSpeedSchedule({ ...s, enabled: !s.enabled });
      schedules = await api.listSpeedSchedules();
    } catch (err) {
      onNotify(`更新计划失败：${err}`, true);
    }
  }

  async function removeSchedule(id: string) {
    try {
      await api.deleteSpeedSchedule(id);
      schedules = await api.listSpeedSchedules();
    } catch (err) {
      onNotify(`删除计划失败：${err}`, true);
    }
  }

  // Category actions
  async function toggleRule(rule: CategoryRule) {
    try {
      await api.saveCategoryRule({ ...rule, enabled: !rule.enabled });
      rules = await api.listCategoryRules();
    } catch (err) {
      onNotify(`更新分类规则失败：${err}`, true);
    }
  }

  async function addRule() {
    if (!newRuleName.trim() || !newRuleExts.trim() || !newRuleDir.trim()) {
      onNotify('请填写规则名称、后缀名与目标目录', true);
      return;
    }
    const extensions = newRuleExts
      .split(/[,，\s]+/)
      .map((s) => s.trim().replace(/^\./, '').toLowerCase())
      .filter(Boolean);
    try {
      await api.saveCategoryRule({
        id: '',
        name: newRuleName.trim(),
        extensions,
        directoryMode: newRuleMode,
        targetDir: newRuleDir.trim(),
        enabled: true,
        sortOrder: rules.length * 10 + 100,
      });
      newRuleName = '';
      newRuleExts = '';
      newRuleDir = '';
      rules = await api.listCategoryRules();
      onNotify('已新增自动分类规则');
    } catch (err) {
      onNotify(`新增规则失败：${err}`, true);
    }
  }

  async function removeRule(id: string) {
    try {
      await api.deleteCategoryRule(id);
      rules = await api.listCategoryRules();
    } catch (err) {
      onNotify(`删除规则失败：${err}`, true);
    }
  }

  // Diagnostics actions
  async function runIntegrityCheck() {
    checkingIntegrity = true;
    try {
      integrityReport = await api.checkDbIntegrity();
      onNotify(integrityReport.ok ? '数据库完整性检查通过' : '发现数据库完整性异常', !integrityReport.ok);
    } catch (err) {
      onNotify(`检查失败：${err}`, true);
    } finally {
      checkingIntegrity = false;
    }
  }

  async function runExportDiagnostics() {
    exportingDiag = true;
    try {
      const picked = await api.pickDirectory(appInfo?.dataDir);
      if (picked === null) {
        exportingDiag = false;
        return;
      }
      lastExport = await api.exportDiagnosticsZip(picked);
      onNotify('已导出脱敏诊断 ZIP 包');
    } catch (err) {
      onNotify(`导出失败：${err}`, true);
    } finally {
      exportingDiag = false;
    }
  }

  async function revealZip(zipPath: string) {
    const idx = Math.max(zipPath.lastIndexOf('\\'), zipPath.lastIndexOf('/'));
    if (idx > 0) {
      await api.revealInFolder(zipPath.slice(0, idx), zipPath.slice(idx + 1));
    }
  }

  async function copyText(text: string, label: string) {
    try {
      await navigator.clipboard.writeText(text);
      onNotify(`已复制${label}`);
    } catch {
      onNotify('复制失败', true);
    }
  }

  async function handleRegenerateToken() {
    try {
      const updated = await api.regenerateApiToken();
      draft.api.token = updated.api.token;
      onSaved(updated);
      onNotify('已生成新的 API Token，请同步更新浏览器扩展');
    } catch (err) {
      onNotify(`重置 Token 失败：${err}`, true);
    }
  }

  // Phase 4: Extension & FFmpeg handlers
  async function loadBuiltinExts() {
    try {
      const list = await api.installBuiltinExtensions();
      extensions = await api.listExtensions();
      onNotify(`已加载 ${list.length} 个内置示例 JS 扩展`);
    } catch (err) {
      onNotify(`加载内置扩展失败：${err}`, true);
    }
  }

  async function installExtFromDir() {
    const picked = await api.pickDirectory();
    if (!picked) return;
    try {
      const ext = await api.installExtensionFromDir(picked);
      extensions = await api.listExtensions();
      onNotify(`已安装扩展：${ext.manifest.name}`);
    } catch (err) {
      onNotify(`安装扩展失败：${err}`, true);
    }
  }

  async function toggleExtension(ext: InstalledExtension) {
    try {
      await api.setExtensionEnabled(ext.manifest.id, !ext.enabled);
      extensions = await api.listExtensions();
    } catch (err) {
      onNotify(`切换扩展状态失败：${err}`, true);
    }
  }

  async function removeExtension(id: string) {
    try {
      await api.uninstallExtension(id);
      extensions = await api.listExtensions();
      onNotify('已卸载扩展');
    } catch (err) {
      onNotify(`卸载扩展失败：${err}`, true);
    }
  }

  async function installManagedFfmpeg() {
    installingFfmpeg = true;
    try {
      ffmpegStatus = await api.installManagedFfmpeg();
      onNotify('FFmpeg 静态组件下载安装成功，已支持无损混流封装');
    } catch (err) {
      onNotify(`下载 FFmpeg 失败：${err}`, true);
    } finally {
      installingFfmpeg = false;
    }
  }

  // Phase 4: Vault & Isolated Login Window handlers
  async function saveVaultManual() {
    if (!vSiteKey.trim()) {
      onNotify('请填写站点标识（siteKey）', true);
      return;
    }
    try {
      await api.saveVaultAccount({
        siteKey: vSiteKey.trim(),
        displayName: vDisplayName.trim() || vSiteKey.trim(),
        domain: vDomain.trim(),
        authType: vToken.trim() && !vCookie.trim() ? 'token' : 'cookie',
        isPrimary: vIsPrimary,
        secret: {
          cookies: vCookie.trim() || null,
          token: vToken.trim() || null,
          extraHeaders: {},
        },
      });
      vSiteKey = '';
      vDisplayName = '';
      vDomain = '';
      vCookie = '';
      vToken = '';
      vaultAccounts = await api.listVaultAccounts();
      onNotify('凭据已加密存入本地保险箱');
    } catch (err) {
      onNotify(`保存凭据失败：${err}`, true);
    }
  }

  async function removeVaultAccount(id: string) {
    try {
      await api.deleteVaultAccount(id);
      vaultAccounts = await api.listVaultAccounts();
    } catch (err) {
      onNotify(`删除凭据失败：${err}`, true);
    }
  }

  async function handleOpenLoginWindow() {
    if (!loginUrl.trim()) {
      onNotify('请输入需要登录的站点 URL', true);
      return;
    }
    try {
      await api.openLoginWindow(loginUrl.trim(), loginDisplayName.trim() || 'Veloce 隔离登录窗口');
      loginWindowOpen = true;
      onNotify('已打开无痕隔离登录窗口，登录完成后点击「捕获登录态」');
    } catch (err) {
      onNotify(`打开登录窗口失败：${err}`, true);
    }
  }

  async function handleCaptureCookies() {
    if (!loginSiteKey.trim() || !loginUrl.trim()) {
      onNotify('请填写站点标识和登录 URL', true);
      return;
    }
    try {
      await api.captureLoginCookies(
        loginSiteKey.trim(),
        loginDisplayName.trim() || loginSiteKey.trim(),
        loginUrl.trim(),
        true
      );
      loginWindowOpen = false;
      vaultAccounts = await api.listVaultAccounts();
      onNotify('已加密捕获 Cookie 并自动销毁隔离窗口');
    } catch (err) {
      onNotify(`捕获失败：${err}`, true);
    }
  }

  async function handleExportVault() {
    if (vaultBackupPassword.length < 4) {
      onNotify('备份口令至少需要 4 个字符', true);
      return;
    }
    const outPath = await api.pickSaveFile('veloce-backup.veloce-vault', [
      { name: 'Veloce Vault Backup', extensions: ['veloce-vault'] },
    ]);
    if (!outPath) return;
    try {
      await api.exportVaultBackup(vaultBackupPassword, outPath);
      onNotify('已导出 AES-256-GCM 加密凭据备份');
    } catch (err) {
      onNotify(`导出备份失败：${err}`, true);
    }
  }

  async function handleImportVault() {
    if (vaultBackupPassword.length < 4) {
      onNotify('请先输入恢复口令', true);
      return;
    }
    const inPath = await api.pickFile([
      { name: 'Veloce Vault Backup', extensions: ['veloce-vault'] },
    ]);
    if (!inPath) return;
    try {
      const count = await api.importVaultBackup(vaultBackupPassword, inPath);
      vaultAccounts = await api.listVaultAccounts();
      onNotify(`已从加密备份恢复 ${count} 个账号凭据`);
    } catch (err) {
      onNotify(`恢复备份失败：${err}`, true);
    }
  }

  async function handleToggleOrb(next: boolean) {
    try {
      await api.toggleFloatingOrb(next);
      draft.floatingOrbEnabled = next;
      const payload = buildPayload();
      lastSavedSig = JSON.stringify(payload);
      onSaved(payload);
      onNotify(next ? '已开启桌面悬浮进度球' : '已隐藏桌面悬浮进度球');
    } catch (err) {
      onNotify(`切换悬浮球失败：${err}`, true);
    }
  }

  async function handleRegisterProtocols() {
    try {
      protocolStatus = await api.registerProtocolAssociations();
      onNotify('已注册 magnet://、veloce:// 与 .torrent 系统关联');
    } catch (err) {
      onNotify(`注册协议失败：${err}`, true);
    }
  }

  async function handleUnregisterProtocols() {
    try {
      protocolStatus = await api.unregisterProtocolAssociations();
      onNotify('已取消系统协议关联');
    } catch (err) {
      onNotify(`取消协议关联失败：${err}`, true);
    }
  }

  async function handleCheckUpdate() {
    checkingUpdate = true;
    try {
      await savePreferences();
      updateResult = await api.checkForUpdates();
      onNotify(
        updateResult.hasUpdate
          ? `发现新版本 ${updateResult.latestVersion}`
          : '当前已是最新版本'
      );
    } catch (err) {
      onNotify(`检查更新失败：${err}`, true);
    } finally {
      checkingUpdate = false;
    }
  }

  async function handleOneClickUpdate() {
    if (!updateResult) return;
    downloadingUpdate = true;
    applyingUpdate = false;
    updateProgress = { stage: 'downloading', downloadedBytes: 0, totalBytes: null, percent: 0 };
    try {
      const path = await api.downloadVerifiedUpdate(updateResult);
      downloadedUpdatePath = path;
      downloadingUpdate = false;
      applyingUpdate = true;
      updateProgress = { stage: 'installing', downloadedBytes: 0, totalBytes: null, percent: 100 };
      onNotify('校验通过，正在自动更新并重启 Veloce…');
      await api.installUpdateAndRestart(path, updateResult?.latestVersion);
    } catch (err) {
      applyingUpdate = false;
      onNotify(`自动更新失败：${err}`, true);
    } finally {
      downloadingUpdate = false;
    }
  }

  async function handleApplyDownloadedUpdate() {
    if (!downloadedUpdatePath) return;
    applyingUpdate = true;
    updateProgress = { stage: 'installing', downloadedBytes: 0, totalBytes: null, percent: 100 };
    try {
      onNotify('正在自动更新并重启 Veloce…');
      await api.installUpdateAndRestart(downloadedUpdatePath, updateResult?.latestVersion);
    } catch (err) {
      applyingUpdate = false;
      onNotify(`启动自动更新失败：${err}`, true);
    }
  }

  const tabs = [
    { id: 'general', label: '常规设置', icon: Sliders },
    { id: 'appearance', label: '外观主题', icon: Palette },
    { id: 'categories', label: '目录与分类', icon: FolderTree },
    { id: 'browser', label: '浏览器接管', icon: Compass },
    { id: 'floating_orb', label: '悬浮窗', icon: PictureInPicture2 },
    { id: 'network', label: '网络与代理', icon: Globe },
    { id: 'schedule', label: '定时限速', icon: Clock },
    { id: 'bt', label: 'BT 与解压', icon: HardDriveDownload },
    { id: 'updates', label: '版本更新', icon: Sparkles },
    { id: 'about', label: '关于', icon: Info },
  ] as const;
  const extraTabs = [
    { id: 'vault', label: '凭据保险箱', icon: KeyRound },
    { id: 'api', label: '接口与自动化', icon: Plug },
    { id: 'diagnostics', label: '诊断与修复', icon: Stethoscope },
  ] as const;
  const activeTabMeta = $derived([...tabs, ...extraTabs].find((t) => t.id === tab) ?? tabs[0]);
</script>

{#snippet navItem(t: typeof tabs[number] | typeof extraTabs[number])}
  {@const Icon = t.icon}
  <button class="nav-item" aria-current={tab === t.id ? 'page' : undefined} onclick={() => selectTab(t.id)}>
    <Icon size={16} strokeWidth={1.8} />{t.label}
  </button>
{/snippet}

<Dialog onClose={flushAndClose} maxWidth="max-w-[846px]" class="h-[620px] max-h-[calc(100vh-2rem)] flex overflow-hidden rounded-[18px]">
  <div class="w-full h-full flex min-h-0">
  <aside class="settings-rail">
    <div class="px-3 pt-1 pb-4 text-[17px] font-bold">设置</div>
    <nav class="flex-1 overflow-y-auto veloce-scroll" aria-label="设置分类">
      {#each tabs as item}
        {@render navItem(item)}
      {/each}
      <div class="my-2.5 mx-3 h-px bg-[var(--border-subtle)]"></div>
      <button class="nav-item" aria-expanded={advanced} onclick={() => {
        advanced = !advanced;
        if (!advanced && extraTabs.some(t => t.id === tab)) selectTab('general');
      }}>
        <Settings2 size={16} strokeWidth={1.8} />高级设置
        <ChevronDown class="ml-auto transition-transform {advanced ? 'rotate-180' : ''}" size={14} />
      </button>
      {#if advanced}
        <div class="pl-2">
          {#each extraTabs as item}
            {@render navItem(item)}
          {/each}
        </div>
      {/if}
    </nav>
    <div class="pt-3 px-3 text-[11px] text-[var(--text-secondary)]" title={appInfo?.dataDir}>
      Veloce v {appInfo?.version ?? '0.10.2'} · {appInfo?.portableMode ? '便携版' : '安装版'}
    </div>
  </aside>
  <div class="flex-1 flex flex-col min-w-0 h-full">
    <div class="px-7 pt-5 pb-3.5 flex items-center justify-between gap-3 border-b border-[var(--border-subtle)] shrink-0">
      <h2 class="text-[18px] font-bold">{activeTabMeta.label}</h2>
      <div class="flex items-center gap-3 shrink-0">
        {#if saveState === 'saving'}
          <span class="inline-flex items-center gap-1.5 text-[11.5px] text-[var(--text-muted)]">
            <Loader2 size={12} class="animate-spin" />
            <span>保存中…</span>
          </span>
        {:else if saveState === 'saved'}
          <span class="inline-flex items-center gap-1 text-[11.5px] text-[var(--success)]">
            <Check size={12} strokeWidth={2.5} />
            <span>已自动保存</span>
          </span>
        {:else if saveState === 'error'}
          <span class="text-[11.5px] text-[var(--danger)]">保存失败</span>
        {/if}
        <CloseDotButton onclick={flushAndClose} ariaLabel="关闭设置" title="关闭设置" />
      </div>
    </div>
    <div bind:this={content} class="flex-1 overflow-y-auto veloce-scroll px-7 pt-5 pb-6 space-y-4">
      {#if tab === 'general'}
        <div class="pb-4 border-b border-[var(--border-subtle)]">
          <label for="def-dir" class="block mb-2.5 text-[13px] font-medium text-[var(--text-primary)]">下载位置</label>
          <div class="flex items-center gap-2.5">
            <Input id="def-dir" bind:value={draft.defaultDownloadDir} class="flex-1 min-w-0 h-9" />
            <Button variant="outline" onclick={chooseDefaultDir}><FolderOpen size={14} />浏览</Button>
          </div>
        </div>
        <div class="rows">
          <div><span>下载限速<small>设为 0 时不限速</small></span>
            <div class="flex gap-2 items-center">
              <Input id="global-limit" type="number" min="0" step="256" bind:value={globalLimitKbps} class="w-24 h-8 text-right tabular-nums" />
              <span class="text-[12px] text-[var(--text-secondary)]">KB/s</span>
            </div>
          </div>
          <div><span>同时下载 {draft.maxConcurrentTasks} 个任务</span><div class="w-48"><Slider min={1} max={10} bind:value={draft.maxConcurrentTasks} /></div></div>
          <div><span>每个任务 {draft.defaultConnections} 个连接</span><div class="w-48"><Slider min={1} max={32} bind:value={draft.defaultConnections} /></div></div>
          <div>
            <span>剪贴板监听下载链接<small>复制链接后在 Veloce 中快速接管</small></span>
            <Switch bind:checked={draft.clipboardMonitor} ariaLabel="检测剪贴板下载链接" />
          </div>
          <div>
            <span>复制链接后自动弹出下载面板<small>开启后无需点击提示即可直接进入新建下载</small></span>
            <Switch bind:checked={draft.clipboardAutoOpen} ariaLabel="复制链接后自动弹出下载面板" />
          </div>
          <div>关闭主窗口时
            <Select size="sm" class="w-[160px]" value={draft.closeBehavior}
              onValueChange={(v) => (draft.closeBehavior = v as typeof draft.closeBehavior)}
              options={[
                { value: 'ask', label: '每次询问' },
                { value: 'minimize_to_tray', label: '最小化到托盘' },
                { value: 'exit', label: '结束软件' },
              ]} />
          </div>
          <div>
            <span>开机自动启动并静默到托盘<small>Windows 开机后自动在后台启动并驻留系统托盘，不弹出主窗口；每次启动自动校验并修复自启项</small></span>
            <Switch bind:checked={draft.autoStartSilent} ariaLabel="开机自动启动并静默到托盘" />
          </div>
          <div>最小化到托盘时释放界面内存<Switch bind:checked={draft.lightweightMode} ariaLabel="轻量模式" /></div>
          <div>下载时阻止自动休眠<Switch bind:checked={draft.keepAwake} ariaLabel="下载时阻止自动休眠" /></div>
          <div>校验分片完整性（SHA-256）<Switch bind:checked={draft.verifyChunkSha256} ariaLabel="校验分片完整性" /></div>
        </div>
      {:else if tab === 'floating_orb'}
        <!-- Live Preview Card matching selected style -->
        <div class="rounded-[18px] p-6 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] flex flex-col items-center justify-center gap-3.5 min-h-[126px]">
          {#if draft.floatingOrb.style === 'circle'}
            <!-- Matches real FloatingOrb circular fishbowl 1:1 with dual-layer animated water waves -->
            <div
              class="relative w-[70px] h-[70px] rounded-full overflow-hidden border border-[var(--border-strong)] bg-[var(--bg-elevated)] flex items-center justify-center shadow-[0_4px_12px_rgba(15,23,42,0.16),0_1px_3px_rgba(15,23,42,0.08)]"
              style="opacity: {Math.max(0.5, Math.min(1, draft.floatingOrb.opacity / 100))};"
            >
              <div class="absolute inset-x-0 bottom-0 h-[62%]">
                <svg
                  class="preview-wave-back absolute -top-[10px] left-0 w-[200%] h-[14px]"
                  viewBox="0 0 240 24"
                  preserveAspectRatio="none"
                >
                  <path
                    d="M0 12 Q30 0 60 12 T120 12 T180 12 T240 12 V24 H0 Z"
                    fill="rgba(56, 189, 248, 0.55)"
                  />
                </svg>
                <svg
                  class="preview-wave-front absolute -top-[8px] left-0 w-[200%] h-[14px]"
                  viewBox="0 0 240 24"
                  preserveAspectRatio="none"
                >
                  <path
                    d="M0 12 Q30 22 60 12 T120 12 T180 12 T240 12 V24 H0 Z"
                    fill="rgba(37, 99, 235, 0.78)"
                  />
                </svg>
                <div class="w-full h-full bg-gradient-to-t from-[#1d4ed8]/90 via-[#2563eb]/82 to-[#38bdf8]/78"></div>
              </div>
              <div class="pointer-events-none absolute top-1.5 left-3 right-3 h-4 rounded-full bg-gradient-to-b from-white/55 to-transparent"></div>
              <span class="relative z-10 text-[13px] font-bold text-white tabular-nums leading-none drop-shadow-[0_1px_2px_rgba(0,0,0,0.28)]">62%</span>
            </div>
          {:else}
            <div
              class="relative w-[156px] h-[34px] rounded-[10px] overflow-hidden border border-[var(--border-strong)] bg-[var(--bg-elevated)] flex items-center justify-center shadow-[0_4px_12px_rgba(15,23,42,0.16),0_1px_3px_rgba(15,23,42,0.08)]"
              style="opacity: {Math.max(0.5, Math.min(1, draft.floatingOrb.opacity / 100))};"
            >
              <div class="absolute inset-y-0 left-0 w-[62%] bg-gradient-to-r from-[#2563eb] via-[#3b82f6] to-[#38bdf8]"></div>
              <span class="relative z-10 text-[12.5px] font-bold text-white tabular-nums">62%</span>
            </div>
          {/if}
          <div class="text-[11.5px] text-[var(--text-muted)]">
            实时预览 · 无任务时显示「无任务」· 右键弹出暂停/继续/删除菜单
          </div>
        </div>

        <!-- 3 Style Selector Cards (Taskbar mode disabled: coming soon) -->
        <div class="space-y-2">
          <div class="px-1 text-[12.5px] font-semibold text-[var(--text-primary)]">悬浮窗样式</div>
          <div class="grid grid-cols-3 gap-2.5">
            {#each [
              { id: 'bar', title: '横条进度', desc: '向右填满 · 右键菜单', disabled: false },
              { id: 'circle', title: '圆形鱼缸', desc: '水波涨满 · 右键菜单', disabled: false },
              { id: 'taskbar', title: '任务栏兼容', desc: '贴合 Win11 状态栏', disabled: true },
            ] as s (s.id)}
              {@const active = !s.disabled && draft.floatingOrb.style === s.id}
              <button
                type="button"
                disabled={s.disabled}
                onclick={() => {
                  if (!s.disabled) draft.floatingOrb.style = s.id as typeof draft.floatingOrb.style;
                }}
                class="rounded-[18px] p-3.5 text-left border transition-all {s.disabled
                  ? 'opacity-55 cursor-not-allowed bg-[var(--bg-sidebar)] border-[var(--border-subtle)] text-[var(--text-muted)]'
                  : active
                    ? 'cursor-pointer bg-[var(--accent-soft)] border-[var(--accent-border)] ring-1 ring-[var(--accent-border)]'
                    : 'cursor-pointer bg-[var(--bg-surface)] border-[var(--border-subtle)] hover:border-[var(--border-strong)]'}"
              >
                <div class="flex items-center justify-between gap-1.5">
                  <span class="text-[13px] font-semibold {s.disabled ? 'text-[var(--text-muted)]' : 'text-[var(--text-primary)]'}">{s.title}</span>
                  {#if s.disabled}
                    <Badge variant="secondary" size="xs">敬请期待</Badge>
                  {/if}
                </div>
                <div class="text-[11px] text-[var(--text-muted)] mt-0.5">{s.desc}</div>
              </button>
            {/each}
          </div>
        </div>

        <div class="rows">
          <div>
            <span>开启桌面悬浮窗<small>在桌面或任务栏显示下载进度浮窗</small></span>
            <Switch
              checked={draft.floatingOrbEnabled}
              onCheckedChange={(v) => handleToggleOrb(v)}
              ariaLabel="开启桌面悬浮窗"
            />
          </div>
          <div>
            <span>始终置顶显示<small>在其他应用窗口上方保持可见</small></span>
            <Switch bind:checked={draft.floatingOrb.alwaysOnTop} ariaLabel="始终置顶显示" />
          </div>
          <div>
            <span>无下载任务时自动隐藏<small>关闭时空闲会显示「无任务」</small></span>
            <Switch bind:checked={draft.floatingOrb.autoHideWhenIdle} ariaLabel="无下载任务时自动隐藏" />
          </div>
          <div>
            <span>悬浮窗透明度 ({draft.floatingOrb.opacity}%)</span>
            <div class="w-48">
              <Slider min={50} max={100} bind:value={draft.floatingOrb.opacity} />
            </div>
          </div>
        </div>
      {:else if tab === 'network'}
        <!-- Proxy Config -->
        <div class="space-y-2">
          <div class="px-1 text-[11.5px] font-semibold text-[var(--text-muted)]">代理设置</div>
          <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-5">
            <div class="flex items-center justify-between gap-4">
              <div>
                <div class="text-[13px] font-medium text-[var(--text-primary)]">作用域代理模式</div>
                <div class="text-[11.5px] text-[var(--text-muted)]">「自动跟随系统代理」会在每次请求时实时检测代理开关，可精细控制代理应用于下载、镜像探测或更新</div>
              </div>
              <Select
                size="sm"
                class="w-[184px]"
                value={draft.proxy.mode}
                onValueChange={(v) => (draft.proxy.mode = v as typeof draft.proxy.mode)}
                options={[
                  { value: 'none', label: '不使用代理（直连）' },
                  { value: 'system', label: '自动跟随系统代理' },
                  { value: 'custom', label: '自定义代理' },
                ]}
              />
            </div>

            {#if draft.proxy.mode === 'system'}
              <div class="text-[12px] px-3.5 py-2.5 rounded-[11px] bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] text-[var(--text-secondary)]">
                <div>
                  当前检测到的系统代理：
                  <span class="font-mono text-[var(--text-primary)]">
                    {detectedProxy ?? '未检测到活动代理（直连）'}
                  </span>
                </div>
                <div class="mt-1 text-[11.5px] text-[var(--text-muted)] leading-relaxed">
                  打开代理软件后自动走系统代理，关闭后自动回退到本机网络直连；无需重启 Veloce，也无需手动切换为「不使用代理」。
                </div>
              </div>
            {/if}

            {#if draft.proxy.mode === 'custom'}
              <div class="space-y-1.5">
                <label for="proxy-url" class="block text-[12px] font-medium text-[var(--text-secondary)]">
                  代理地址（支持 http:// 与 socks5://）
                </label>
                <Input
                  id="proxy-url"
                  type="text"
                  bind:value={draft.proxy.customUrl}
                  placeholder="http://127.0.0.1:7890 或 socks5://127.0.0.1:7891"
                  class="h-9 text-[12px] font-mono"
                />
              </div>
            {/if}

            {#if draft.proxy.mode !== 'none'}
              <div class="space-y-1.5">
                <label for="proxy-bypass" class="block text-[12px] font-medium text-[var(--text-secondary)]">
                  绕过列表（逗号分隔）
                </label>
                <Input
                  id="proxy-bypass"
                  type="text"
                  bind:value={draft.proxy.bypassList}
                  class="h-9 text-[12px] font-mono"
                />
              </div>

              <div class="flex flex-wrap gap-6 pt-1 text-[12.5px] text-[var(--text-primary)]">
                <div class="inline-flex items-center gap-2">
                  <Checkbox bind:checked={draft.proxy.applyToDownloads} ariaLabel="下载请求" />
                  <span>下载请求</span>
                </div>
                <div class="inline-flex items-center gap-2">
                  <Checkbox bind:checked={draft.proxy.applyToMirrorProbe} ariaLabel="镜像测速" />
                  <span>镜像测速</span>
                </div>
                <div class="inline-flex items-center gap-2">
                  <Checkbox bind:checked={draft.proxy.applyToUpdates} ariaLabel="应用更新" />
                  <span>应用更新</span>
                </div>
              </div>
            {/if}
          </div>
        </div>

        <details class="advanced-panel">
          <summary>GitHub 镜像与测速<ChevronDown size={15} /></summary>
          <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-5">
            <div class="flex items-center justify-between gap-3">
              <div class="inline-flex items-center gap-3">
                <Switch bind:checked={draft.githubMirror.enabled} ariaLabel="GitHub 镜像加速与自动回退" />
                <div>
                  <div class="text-[13px] font-medium text-[var(--text-primary)]">GitHub 镜像加速与自动回退</div>
                  <div class="text-[11.5px] text-[var(--text-muted)]">失败时自动切换备选节点并回退原始直链</div>
                </div>
              </div>
              <Button
                variant="outline"
                size="xs"
                disabled={benchmarking}
                onclick={runMirrorBenchmark}
              >
                <RefreshCw size={12} class={benchmarking ? 'animate-spin' : ''} />
                <span>{benchmarking ? '测速中…' : '一键测速'}</span>
              </Button>
            </div>

            <div class="flex items-center gap-2 text-[12px] text-[var(--text-secondary)]">
              <span>优选策略：</span>
              <Button
                variant={draft.githubMirror.pinnedMirrorId === null ? 'primary' : 'outline'}
                size="xs"
                onclick={() => (draft.githubMirror.pinnedMirrorId = null)}
                class="h-6.5 px-3 text-[11px]"
              >
                自动选择最快节点
              </Button>
            </div>

            <div class="space-y-2">
              {#each draft.githubMirror.mirrors as m (m.id)}
                {@const res = findBenchmark(m.id)}
                <div class="flex items-center justify-between gap-3 px-3.5 py-2.5 rounded-[12px] bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] text-[12px]">
                  <div class="flex items-center gap-2.5 min-w-0 flex-1">
                    <Checkbox bind:checked={m.enabled} ariaLabel={m.name} />
                    <div class="min-w-0">
                      <div class="font-medium text-[var(--text-primary)] truncate">{m.name}</div>
                      <div class="text-[11px] font-mono text-[var(--text-muted)] truncate">{m.prefix}</div>
                    </div>
                  </div>
                  <div class="flex items-center gap-2 shrink-0 tabular-nums">
                    {#if res}
                      {#if res.ok}
                        <Badge variant="success" size="xs">{res.latencyMs}ms · {formatSpeed(res.speedBps ?? 0)}</Badge>
                      {:else}
                        <Badge variant="destructive" size="xs">{res.error ?? '不可用'}</Badge>
                      {/if}
                    {/if}
                    <Button
                      variant={draft.githubMirror.pinnedMirrorId === m.id ? 'primary' : 'outline'}
                      size="xs"
                      onclick={() => (draft.githubMirror.pinnedMirrorId = draft.githubMirror.pinnedMirrorId === m.id ? null : m.id)}
                      class="h-6.5 px-2.5 text-[11px]"
                    >
                      {draft.githubMirror.pinnedMirrorId === m.id ? '已固定' : '固定'}
                    </Button>
                    <Button
                      variant="ghost"
                      size="icon-xs"
                      onclick={() => removeMirror(m.id)}
                      class="w-7 h-7 text-[var(--text-muted)] hover:text-[var(--danger)] hover:bg-[var(--danger-soft)]"
                      title="删除镜像"
                      ariaLabel="删除镜像"
                    >
                      <Trash2 size={13} />
                    </Button>
                  </div>
                </div>
              {/each}
            </div>

            <div class="grid grid-cols-[130px_1fr_auto] gap-2 pt-1">
              <Input
                type="text"
                bind:value={newMirrorName}
                placeholder="镜像名称"
                class="h-8.5 text-[12px]"
              />
              <Input
                type="text"
                bind:value={newMirrorPrefix}
                placeholder="前缀 URL，如 https://gh.example.com/"
                class="h-8.5 text-[12px] font-mono"
              />
              <Button variant="outline" size="sm" onclick={addCustomMirror}>
                <Plus size={12.5} />
                <span>添加</span>
              </Button>
            </div>
          </div>
        </details>
      {:else if tab === 'schedule'}
        <div class="space-y-2.5">
          {#if schedules.length === 0}
            <div class="rounded-[18px] p-6 text-center text-[12.5px] text-[var(--text-muted)] border border-dashed border-[var(--border-strong)] bg-[var(--bg-sidebar)]/50">
              暂无定时限速计划。可在下方按「星期 + 时间段」设置自动切换策略（支持跨午夜）。
            </div>
          {:else}
            <div class="rounded-[18px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
              {#each schedules as s (s.id)}
                <div class="px-6 py-4.5 flex items-center justify-between gap-4">
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-2.5">
                      <Checkbox
                        checked={s.enabled}
                        onCheckedChange={() => toggleSchedule(s)}
                        ariaLabel={s.name}
                      />
                      <span class="font-medium text-[13px] text-[var(--text-primary)]">{s.name}</span>
                      <Badge variant="warning" size="xs">
                        {s.downloadBps === 0 ? '不限速' : formatSpeed(s.downloadBps)}
                      </Badge>
                    </div>
                    <div class="text-[11.5px] text-[var(--text-muted)] pl-6.5 mt-0.5 tabular-nums">
                      {formatDaysMask(s.daysMask)} · {minToTime(s.startMinute)} - {minToTime(s.endMinute)}
                      {s.startMinute > s.endMinute ? '（次日）' : ''}
                    </div>
                  </div>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    onclick={() => removeSchedule(s.id)}
                    class="text-[var(--text-muted)] hover:bg-[var(--danger-soft)] hover:text-[var(--danger)]"
                    ariaLabel="删除计划"
                  >
                    <Trash2 size={13.5} />
                  </Button>
                </div>
              {/each}
            </div>
          {/if}
        </div>

        <div class="rounded-[18px] p-5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-3.5">
          <div class="text-[13px] font-semibold text-[var(--text-primary)]">新增定时限速计划</div>
          <div class="grid grid-cols-2 gap-2.5">
            <Input
              type="text"
              bind:value={newSchName}
              placeholder="计划名称（如：办公时间限速）"
              class="h-9 text-[12.5px] bg-[var(--bg-surface)]"
            />
            <div class="flex items-center gap-2">
              <Input
                type="number"
                min="0"
                step="128"
                bind:value={newSchLimitKbps}
                class="flex-1 h-9 text-[12.5px] tabular-nums bg-[var(--bg-surface)]"
              />
              <span class="text-[11.5px] text-[var(--text-muted)] shrink-0">KB/s</span>
            </div>
            <div class="flex items-center gap-2 text-[12px] text-[var(--text-secondary)]">
              <span class="shrink-0">开始</span>
              <Input type="time" bind:value={newSchStart} class="flex-1 h-9 px-2.5 text-[12px] bg-[var(--bg-surface)]" />
            </div>
            <div class="flex items-center gap-2 text-[12px] text-[var(--text-secondary)]">
              <span class="shrink-0">结束</span>
              <Input type="time" bind:value={newSchEnd} class="flex-1 h-9 px-2.5 text-[12px] bg-[var(--bg-surface)]" />
            </div>
          </div>
          <div class="flex items-center gap-1.5 pt-1">
            {#each dayLabels as d (d.bit)}
              {@const active = (newSchDays & (1 << d.bit)) !== 0}
              <Button
                variant={active ? 'primary' : 'outline'}
                size="xs"
                onclick={() => toggleDayBit(d.bit)}
                class="w-8 h-8 p-0 text-[11.5px]"
              >
                {d.label}
              </Button>
            {/each}
            <Button variant="primary" size="sm" onclick={addSchedule} class="ml-auto">
              <Plus size={13} />
              <span>添加计划</span>
            </Button>
          </div>
        </div>
      {:else if tab === 'appearance'}
        <AppearancePane bind:theme={draft.theme} bind:accent={draft.accentColor} bind:look />
        <div class="rows border-t border-[var(--border-subtle)] pt-1">
          <div>
            <span>托盘显示实时网速<small>鼠标悬停托盘图标时显示当前速率与任务数</small></span>
            <Switch bind:checked={draft.showTraySpeed} ariaLabel="托盘显示实时网速" />
          </div>
        </div>
      {:else if tab === 'categories'}
        <!-- Merged Quick Directory Presets + Extension-based Auto Categorization -->
        <div class="space-y-2.5">
          <div class="px-1 flex items-center justify-between gap-2">
            <div>
              <div class="text-[13px] font-semibold text-[var(--text-primary)] flex items-center gap-1.5">
                <Tag size={14} class="text-[var(--accent)]" />
                <span>快捷下载目录标签</span>
              </div>
              <div class="text-[11.5px] text-[var(--text-muted)] mt-0.5">
                点击新建下载面板上的标签即可一键切换目录；选中标签时会优先使用该目录，不再按扩展名自动归类
              </div>
            </div>
            <Badge variant="secondary" size="xs">{draft.directoryPresets.length}</Badge>
          </div>

          {#if draft.directoryPresets.length > 0}
            <div class="rounded-[18px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
              {#each draft.directoryPresets as preset (preset.id)}
                <div class="px-5 py-3.5 flex items-center justify-between gap-3">
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-2">
                      <Badge variant="soft" size="xs">{preset.name}</Badge>
                    </div>
                    <div class="text-[11.5px] text-[var(--text-muted)] font-mono truncate mt-1" title={preset.path}>
                      {preset.path}
                    </div>
                  </div>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    onclick={() => removeDirectoryPreset(preset.id)}
                    class="text-[var(--text-muted)] hover:bg-[var(--danger-soft)] hover:text-[var(--danger)]"
                    title="删除快捷标签"
                    ariaLabel="删除快捷标签"
                  >
                    <Trash2 size={13.5} />
                  </Button>
                </div>
              {/each}
            </div>
          {:else}
            <div class="rounded-[18px] p-5 text-center text-[12px] text-[var(--text-muted)] border border-dashed border-[var(--border-strong)] bg-[var(--bg-sidebar)]/40">
              尚未添加快捷目录标签，添加后会出现在新建下载面板目录输入框上方
            </div>
          {/if}

          <div class="rounded-[18px] p-5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-3">
            <div class="text-[12.5px] font-semibold text-[var(--text-primary)]">添加快捷目录</div>
            <div class="grid grid-cols-[150px_1fr] gap-2.5">
              <Input
                type="text"
                bind:value={newPresetName}
                placeholder="标签名称（如：素材）"
                class="h-9 text-[12.5px] bg-[var(--bg-surface)]"
              />
              <div class="flex items-center gap-2 min-w-0">
                <Input
                  type="text"
                  bind:value={newPresetPath}
                  placeholder="选择或粘贴下载目录路径"
                  class="flex-1 min-w-0 h-9 text-[12px] font-mono bg-[var(--bg-surface)]"
                />
                <Button variant="outline" size="sm" onclick={chooseNewPresetDir}>
                  <FolderOpen size={13.5} />
                  <span>浏览</span>
                </Button>
              </div>
            </div>
            <Button variant="primary" size="sm" onclick={addDirectoryPreset}>
              <Plus size={13} />
              <span>添加标签</span>
            </Button>
          </div>
        </div>

        <Separator />

        <div class="space-y-3">
          <div class="rounded-[18px] px-6 py-4 bg-[var(--bg-surface)] border border-[var(--border-subtle)] flex items-center justify-between gap-4">
            <div>
              <div class="text-[13px] font-medium text-[var(--text-primary)]">按文件类型自动分类</div>
              <div class="text-[11.5px] text-[var(--text-muted)] mt-0.5">未点击快捷标签时，根据扩展名自动放入对应子目录或指定路径</div>
            </div>
            <Switch bind:checked={draft.autoCategorize} ariaLabel="按文件类型自动分类" />
          </div>
          {#if rules.length === 0}
            <div class="rounded-[18px] p-5 text-center text-[12.5px] text-[var(--text-muted)] border border-dashed border-[var(--border-strong)] bg-[var(--bg-sidebar)]/50">
              暂无扩展名分类规则，可在下方添加。
            </div>
          {:else}
            <div class="rounded-[18px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
              {#each rules as rule (rule.id)}
                <div class="px-6 py-4 flex items-center justify-between gap-4">
                  <div class="min-w-0 flex-1">
                    <div class="flex items-center gap-2.5">
                      <Checkbox
                        checked={rule.enabled}
                        onCheckedChange={() => toggleRule(rule)}
                        ariaLabel={rule.name}
                      />
                      <span class="font-medium text-[13px] text-[var(--text-primary)]">{rule.name}</span>
                      <Badge variant="secondary" size="xs">
                        {rule.directoryMode === 'relative' ? `默认目录/${rule.targetDir}` : rule.targetDir}
                      </Badge>
                    </div>
                    <div class="text-[11.5px] text-[var(--text-muted)] truncate mt-0.5 pl-6.5">
                      {rule.extensions.map((e) => `.${e}`).join('  ')}
                    </div>
                  </div>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    onclick={() => removeRule(rule.id)}
                    class="text-[var(--text-muted)] hover:bg-[var(--danger-soft)] hover:text-[var(--danger)]"
                    title="删除规则"
                    ariaLabel="删除规则"
                  >
                    <Trash2 size={13.5} />
                  </Button>
                </div>
              {/each}
            </div>
          {/if}

          <div class="rounded-[18px] p-5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-3">
            <div class="text-[13px] font-semibold text-[var(--text-primary)]">新增扩展名分类规则</div>
            <div class="grid grid-cols-2 gap-2.5">
              <Input
                type="text"
                bind:value={newRuleName}
                placeholder="名称（如：设计稿）"
                class="h-9 text-[12.5px] bg-[var(--bg-surface)]"
              />
              <Select
                size="default"
                value={newRuleMode}
                onValueChange={(v) => (newRuleMode = v as typeof newRuleMode)}
                options={[
                  { value: 'relative', label: '相对子目录' },
                  { value: 'absolute', label: '绝对路径' },
                ]}
              />
              <Input
                type="text"
                bind:value={newRuleExts}
                placeholder="后缀（如：psd, fig, ai）"
                class="h-9 text-[12.5px] bg-[var(--bg-surface)]"
              />
              <Input
                type="text"
                bind:value={newRuleDir}
                placeholder={newRuleMode === 'relative' ? '子目录名（如：Design）' : '完整路径'}
                class="h-9 text-[12.5px] bg-[var(--bg-surface)]"
              />
            </div>
            <Button variant="primary" size="sm" onclick={addRule}>
              <Plus size={13} />
              <span>添加规则</span>
            </Button>
          </div>
        </div>
      {:else if tab === 'browser'}
        <div class="rounded-[18px] p-5 bg-[var(--bg-surface)] border border-[var(--border-subtle)]">
          <div class="rows">
            <div>
              <span>监听剪贴板下载链接<small>自动识别 HTTP/HTTPS 直链、magnet:?、.torrent 与流媒体清单</small></span>
              <Switch bind:checked={draft.clipboardMonitor} ariaLabel="监听剪贴板下载链接" />
            </div>
            <div>
              <span>复制链接后自动弹出下载面板<small>唤起主窗口并自动填入链接，使用 Veloce 方式接管下载</small></span>
              <Switch bind:checked={draft.clipboardAutoOpen} ariaLabel="复制链接后自动弹出下载面板" />
            </div>
            <div>
              <span>取消下载后 5 分钟内不捕获同一网站<small>关闭时无冷却限制；开启后取消或归还下载将在 5 分钟内跳过该站点</small></span>
              <Switch bind:checked={draft.api.extensionCancelCooldown} ariaLabel="取消下载后 5 分钟内不捕获同一网站" />
            </div>
          </div>
        </div>

        <div class="space-y-2.5">
          <div class="px-1 flex items-center justify-between">
            <div>
              <div class="text-[13px] font-semibold text-[var(--text-primary)]">允许接管的浏览器</div>
              <div class="text-[11.5px] text-[var(--text-muted)] mt-0.5">未勾选的浏览器触发下载时，将自动交还给浏览器原生下载器处理</div>
            </div>
            <Badge variant="secondary" size="xs">已选 {draft.interceptedBrowsers.length}</Badge>
          </div>

          <div class="grid grid-cols-3 gap-2.5">
            {#each browserOptions as b (b.id)}
              {@const enabled = draft.interceptedBrowsers.includes(b.id)}
              <button
                type="button"
                onclick={() => toggleBrowserIntercept(b.id)}
                class="rounded-[18px] px-4 py-3.5 text-left border transition-all cursor-pointer flex items-center justify-between gap-2.5 {enabled
                  ? 'bg-[var(--accent-soft)] border-[var(--accent-border)] text-[var(--text-primary)]'
                  : 'bg-[var(--bg-surface)] border-[var(--border-subtle)] text-[var(--text-secondary)] hover:border-[var(--border-strong)]'}"
              >
                <div class="min-w-0">
                  <div class="flex items-center gap-1.5 flex-wrap">
                    <span class="text-[13px] font-semibold text-[var(--text-primary)] truncate">{b.label}</span>
                    {#if installedBrowsers.includes(b.id)}
                      <Badge variant="success" size="xs">已安装</Badge>
                    {/if}
                  </div>
                  <div class="text-[11px] text-[var(--text-muted)] truncate mt-0.5">{b.hint}</div>
                </div>
                <span
                  class="w-5 h-5 rounded-full shrink-0 inline-flex items-center justify-center border {enabled
                    ? 'bg-[var(--accent)] border-[var(--accent)] text-[var(--accent-fg)]'
                    : 'border-[var(--border-strong)] bg-transparent'}"
                >
                  {#if enabled}
                    <Check size={12} strokeWidth={2.8} />
                  {/if}
                </span>
              </button>
            {/each}
          </div>
        </div>

        <div class="rounded-[18px] p-5 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-3">
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2 text-[13px] font-semibold text-[var(--text-primary)]">
              <Store size={14.5} class="text-[var(--accent)]" />
              <span>商店一键安装浏览器插件</span>
            </div>
            {#if currentAppInfo?.extensionConnected}
              <Badge variant="success" size="xs">浏览器扩展已连接</Badge>
            {:else}
              <Badge variant="warning" size="xs">尚未检测到已连接扩展</Badge>
            {/if}
          </div>
          <div class="grid grid-cols-3 gap-2.5">
            <button
              type="button"
              disabled={!EDGE_STORE_URL}
              onclick={() => openExternalLink(EDGE_STORE_URL)}
              class="rounded-[14px] px-3.5 py-3 text-left border transition-all {!EDGE_STORE_URL
                ? 'opacity-75 cursor-not-allowed bg-[var(--bg-sidebar)] border-[var(--border-subtle)] text-[var(--text-secondary)]'
                : 'cursor-pointer bg-[var(--bg-sidebar)] border-[var(--border-subtle)] hover:border-[var(--accent-border)] text-[var(--text-primary)]'}"
            >
              <div class="text-[12.5px] font-semibold">安装 Edge 插件</div>
              <div class="text-[11px] text-[var(--text-muted)] mt-0.5">{EDGE_STORE_URL ? '前往 Edge 商店安装' : '审核中 · 敬请期待'}</div>
            </button>
            <button
              type="button"
              disabled={!FIREFOX_STORE_URL}
              onclick={() => openExternalLink(FIREFOX_STORE_URL)}
              class="rounded-[14px] px-3.5 py-3 text-left border transition-all {!FIREFOX_STORE_URL
                ? 'opacity-75 cursor-not-allowed bg-[var(--bg-sidebar)] border-[var(--border-subtle)] text-[var(--text-secondary)]'
                : 'cursor-pointer bg-[var(--bg-sidebar)] border-[var(--border-subtle)] hover:border-[var(--accent-border)] text-[var(--text-primary)]'}"
            >
              <div class="text-[12.5px] font-semibold">安装 Firefox 插件</div>
              <div class="text-[11px] text-[var(--text-muted)] mt-0.5">{FIREFOX_STORE_URL ? '前往 Firefox 商店安装' : '审核中 · 敬请期待'}</div>
            </button>
            <button
              type="button"
              disabled
              class="rounded-[14px] px-3.5 py-3 text-left border opacity-75 cursor-not-allowed bg-[var(--bg-sidebar)] border-[var(--border-subtle)] text-[var(--text-secondary)]"
            >
              <div class="text-[12.5px] font-semibold">安装 Chrome 插件</div>
              <div class="text-[11px] text-[var(--text-muted)] mt-0.5">请手动添加</div>
            </button>
          </div>
        </div>

        <div class="rounded-[18px] p-5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-3 text-[12px]">
          <div class="font-semibold text-[var(--text-primary)]">手动添加本地扩展</div>
          <ol class="text-[11.5px] text-[var(--text-secondary)] leading-relaxed space-y-1 list-decimal pl-4">
            <li>点击「打开扩展文件夹」，记下弹出的 <code class="px-1 py-0.5 rounded bg-[var(--bg-pill)] text-[10.5px]">extensions/browser</code> 目录路径。</li>
            <li>在 Edge 或 Chrome 地址栏打开扩展管理页（可点击下方快捷复制），开启右上角「开发者模式」。</li>
            <li>点击「加载解压缩的扩展」并选择该文件夹；装好后会自动配对连接，浏览器发起下载时自动弹出 Veloce 下载面板。</li>
          </ol>
          <div class="flex flex-wrap items-center gap-2 pt-0.5">
            <Button
              variant="primary"
              size="sm"
              onclick={async () => {
                try {
                  await api.openBrowserExtensionDir();
                  onNotify('已打开浏览器扩展目录');
                } catch (err) {
                  onNotify(`${err}`, true);
                }
              }}
            >
              <FolderOpen size={13.5} />
              <span>打开扩展文件夹</span>
            </Button>
            <Button
              variant="outline"
              size="sm"
              onclick={async () => {
                try {
                  await navigator.clipboard.writeText('edge://extensions');
                  onNotify('已复制 edge://extensions，请粘贴到 Edge 地址栏打开');
                } catch {
                  onNotify('edge://extensions');
                }
              }}
            >
              <Copy size={13} />
              <span>复制 Edge 扩展页地址</span>
            </Button>
            <Button
              variant="outline"
              size="sm"
              onclick={async () => {
                try {
                  await navigator.clipboard.writeText('chrome://extensions');
                  onNotify('已复制 chrome://extensions，请粘贴到 Chrome 地址栏打开');
                } catch {
                  onNotify('chrome://extensions');
                }
              }}
            >
              <Copy size={13} />
              <span>复制 Chrome 扩展页地址</span>
            </Button>
          </div>
        </div>
      {:else if tab === 'updates'}
        <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
          <div class="flex items-start justify-between gap-4">
            <div class="space-y-1">
              <div class="flex items-center gap-2">
                <span class="text-[16px] font-bold text-[var(--text-primary)]">Veloce v {appInfo?.version ?? '0.10.2'}</span>
                <Badge variant="secondary" size="xs">{draft.updater.channel === 'beta' ? '测试版通道' : '稳定版通道'}</Badge>
              </div>
              <div class="text-[12px] text-[var(--text-muted)]">
                {#if updateResult}
                  {#if updateResult.hasUpdate}
                    发现新版本 v {updateResult.latestVersion}
                  {:else}
                    当前已是最新版本（已检查 {updateResult.latestVersion || appInfo?.version || '0.10.2'}）
                  {/if}
                {:else}
                  通过随 Release 发布的静态更新清单 latest.json（内置 GitHub 镜像加速、自动回退直链）检查更新，不消耗 GitHub API 配额；校验 SHA-256 后一键静默升级并重启，无需手动安装
                {/if}
              </div>
            </div>
            <Select
              size="xs"
              class="w-[140px]"
              value={draft.updater.channel}
              onValueChange={(v) => (draft.updater.channel = v as typeof draft.updater.channel)}
              options={[
                { value: 'stable', label: '稳定版 (stable)' },
                { value: 'beta', label: '测试版 (beta)' },
              ]}
            />
          </div>

          <div class="flex flex-wrap items-center gap-2.5">
            {#if updateResult?.hasUpdate && updateResult.downloadUrl}
              <Button
                variant="primary"
                size="sm"
                disabled={downloadingUpdate || applyingUpdate}
                onclick={handleOneClickUpdate}
              >
                {#if downloadingUpdate}
                  <Loader2 size={13.5} class="animate-spin" />
                  <span>{updateProgress?.stage === 'verifying' ? '正在校验…' : `下载更新 ${updateProgress?.percent ?? 0}%`}</span>
                {:else if applyingUpdate}
                  <Loader2 size={13.5} class="animate-spin" />
                  <span>正在更新并重启…</span>
                {:else}
                  <Download size={13.5} />
                  <span>立即更新并重启（v {updateResult.latestVersion}）</span>
                {/if}
              </Button>
            {/if}
            <Button
              variant={updateResult?.hasUpdate && updateResult.downloadUrl ? 'outline' : 'primary'}
              size="sm"
              disabled={checkingUpdate || downloadingUpdate || applyingUpdate}
              onclick={handleCheckUpdate}
            >
              {#if checkingUpdate}
                <Loader2 size={13.5} class="animate-spin" />
                <span>检查中…</span>
              {:else}
                <RefreshCw size={13.5} />
                <span>检查在线更新</span>
              {/if}
            </Button>
            {#if downloadedUpdatePath && !downloadingUpdate && !applyingUpdate}
              <Button variant="outline" size="sm" onclick={handleApplyDownloadedUpdate}>
                <span>立即应用更新</span>
              </Button>
              <Button variant="ghost" size="sm" onclick={() => revealZip(downloadedUpdatePath ?? '')}>
                <span>定位文件</span>
              </Button>
            {/if}
            <Button
              variant="ghost"
              size="sm"
              onclick={() => {
                const url = 'https://github.com/Utmotc/Veloce/releases';
                if (isTauriRuntime()) {
                  void openUrl(url).catch(() => window.open(url, '_blank'));
                } else {
                  window.open(url, '_blank');
                }
              }}
            >
              <ExternalLink size={13} />
              <span>查看 GitHub Releases</span>
            </Button>
          </div>

          {#if (downloadingUpdate || applyingUpdate) && updateProgress}
            <div class="rounded-[14px] p-3.5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-2">
              <div class="flex items-center justify-between text-[12px] text-[var(--text-secondary)]">
                <span>
                  {#if updateProgress.stage === 'verifying'}
                    正在校验 SHA-256 完整性…
                  {:else if updateProgress.stage === 'installing'}
                    校验通过，正在自动更新并重启 Veloce…
                  {:else}
                    正在下载更新包…
                  {/if}
                </span>
                <span class="tabular-nums font-medium text-[var(--text-primary)]">
                  {#if updateProgress.stage === 'downloading'}
                    {updateProgress.percent}%{updateProgress.totalBytes ? ` · ${formatBytes(updateProgress.downloadedBytes)} / ${formatBytes(updateProgress.totalBytes)}` : ''}
                  {:else}
                    100%
                  {/if}
                </span>
              </div>
              <div class="h-2 rounded-full bg-[var(--bg-pill)] overflow-hidden">
                <div
                  class="h-full rounded-full bg-[var(--accent)] transition-all duration-150"
                  style="width: {Math.max(4, Math.min(100, updateProgress.percent))}%;"
                ></div>
              </div>
            </div>
          {/if}

          <div class="rows border-t border-[var(--border-subtle)] pt-1">
            <div>
              <span>启动时自动检查更新<small>后台静默检查静态更新清单的最新版本，不打扰日常下载</small></span>
              <Switch bind:checked={draft.updater.autoCheck} ariaLabel="启动时自动检查更新" />
            </div>
          </div>

          {#if updateResult?.notes}
            <div class="rounded-[18px] p-4 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-1.5">
              <div class="text-[12px] font-semibold text-[var(--text-primary)]">
                远端版本更新说明（v {updateResult.latestVersion}）
              </div>
              <pre class="whitespace-pre-wrap text-[12px] leading-relaxed text-[var(--text-secondary)] font-sans">{updateResult.notes}</pre>
            </div>
          {/if}
        </div>

        <!-- Local Built-in Version Changelog Viewer -->
        <div class="space-y-2.5">
          <div class="px-1 text-[13px] font-semibold text-[var(--text-primary)]">版本更新内容</div>
          <div class="space-y-2.5">
            {#each CHANGELOG_ENTRIES as entry (entry.version)}
              {@const isExpanded = expandedChangelogVersion === entry.version}
              <div class="rounded-[18px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] overflow-hidden">
                <button
                  type="button"
                  onclick={() => (expandedChangelogVersion = isExpanded ? '' : entry.version)}
                  class="w-full px-5 py-3.5 flex items-center justify-between gap-3 text-left cursor-pointer hover:bg-[var(--bg-surface-hover)] transition-colors"
                >
                  <div class="flex items-center gap-2.5">
                    <span class="text-[13.5px] font-bold text-[var(--text-primary)]">v {entry.version}</span>
                    <Badge variant={entry.version === (appInfo?.version ?? '0.10.2') ? 'soft' : 'secondary'} size="xs">
                      {entry.tag}
                    </Badge>
                    <span class="text-[11.5px] text-[var(--text-muted)] tabular-nums">{entry.date}</span>
                  </div>
                  <ChevronDown size={14} class="text-[var(--text-muted)] transition-transform {isExpanded ? 'rotate-180' : ''}" />
                </button>
                {#if isExpanded}
                  <div class="px-5 pb-4 pt-1 border-t border-[var(--border-subtle)]">
                    <ul class="space-y-1.5 text-[12px] text-[var(--text-secondary)] leading-relaxed list-disc pl-5">
                      {#each entry.highlights as line}
                        <li>{line}</li>
                      {/each}
                    </ul>
                  </div>
                {/if}
              </div>
            {/each}
          </div>
        </div>

        <!-- Collapsible Update Source Config -->
        <div class="rounded-[18px] border border-[var(--border-subtle)] bg-[var(--bg-sidebar)]/50 overflow-hidden">
          <button
            type="button"
            onclick={() => (showAdvancedUpdate = !showAdvancedUpdate)}
            class="w-full px-5 py-3 flex items-center justify-between text-[12px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <span>自定义更新源与验签公钥</span>
            <ChevronDown size={13.5} class="transition-transform {showAdvancedUpdate ? 'rotate-180' : ''}" />
          </button>
          {#if showAdvancedUpdate}
            <div class="px-5 pb-4 pt-1 space-y-2.5 border-t border-[var(--border-subtle)]">
              <Input type="url" bind:value={draft.updater.manifestUrl} placeholder="默认：https://github.com/Utmotc/Veloce/releases/latest/download/latest.json（留空使用官方静态清单）" class="h-8.5 text-[12px] font-mono bg-[var(--bg-surface)]" />
              <div class="text-[11px] text-[var(--text-muted)] leading-relaxed">
                留空即使用官方 latest.json；GitHub 地址会自动并行尝试内置镜像并回退直链。也兼容自定义的单一资产清单或 GitHub Releases API JSON 地址。
              </div>
              <Input type="text" bind:value={draft.updater.publicKey} placeholder="可选：Minisign 公钥（配置后强制验签防篡改）" class="h-8.5 text-[12px] font-mono bg-[var(--bg-surface)]" />
            </div>
          {/if}
        </div>
      {:else if tab === 'about'}
        <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] flex items-center justify-between gap-4">
          <div class="flex items-center gap-4 min-w-0">
            <div class="w-14 h-14 rounded-[16px] bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] flex items-center justify-center shrink-0 overflow-hidden p-2">
              <img src="/icons/Veloce_light.png" alt="Veloce" class="w-full h-full object-contain dark:hidden" />
              <img src="/icons/Veloce_dark.png" alt="Veloce" class="w-full h-full object-contain hidden dark:block" />
            </div>
            <div class="min-w-0 space-y-1">
              <div class="flex items-center gap-2 flex-wrap">
                <span class="text-[18px] font-bold text-[var(--text-primary)]">Veloce</span>
                <Badge variant="soft" size="xs">v {appInfo?.version ?? '0.10.2'}</Badge>
                <Badge variant="success" size="xs">MIT 开源</Badge>
              </div>
              <div class="text-[12.5px] text-[var(--text-secondary)]">
                轻量、高速、现代化的 Windows 多协议桌面下载器
              </div>
            </div>
          </div>
          <Button variant="outline" size="sm" onclick={() => openExternalLink('https://github.com/Utmotc/Veloce')}>
            <ExternalLink size={13.5} />
            <span>GitHub 仓库</span>
          </Button>
        </div>

        <div class="rounded-[18px] p-5 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-2.5">
          <div class="text-[13px] font-semibold text-[var(--text-primary)]">功能用途</div>
          <ul class="space-y-1.5 text-[12px] text-[var(--text-secondary)] leading-relaxed list-disc pl-5">
            <li>HTTP / HTTPS 多线程分片下载、断点续传、动态工作窃取与定时限速</li>
            <li>HLS (<code>.m3u8</code>) / DASH (<code>.mpd</code>) 流媒体抓取与按需托管 FFmpeg 无损封装</li>
            <li>BitTorrent 磁力链接与 <code>.torrent</code> 种子解析及选择性文件下载</li>
            <li>Edge / Firefox / Chrome 浏览器下载接管、剪贴板自动识别与独立下载面板</li>
            <li>双样式桌面悬浮窗（横条进度 / 圆形鱼缸水波）、快捷目录标签与智能分类</li>
            <li>本地 AES-256-GCM 凭据保险箱、REST API、MCP 服务与 Webhook 自动化回调</li>
          </ul>
        </div>

        <div class="grid grid-cols-2 gap-2.5">
          <div class="rounded-[18px] p-4 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-1">
            <div class="text-[12.5px] font-semibold text-[var(--text-primary)]">纯 Rust 高性能内核</div>
            <div class="text-[11.5px] text-[var(--text-muted)] leading-relaxed">低内存占用、无后台冗余进程，支持轻量托盘驻留与开机静默启动。</div>
          </div>
          <div class="rounded-[18px] p-4 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-1">
            <div class="text-[12.5px] font-semibold text-[var(--text-primary)]">开源透明 · 零广告</div>
            <div class="text-[11.5px] text-[var(--text-muted)] leading-relaxed">完整源码在 GitHub 公开，无弹窗广告、无捆绑推广、无静默遥测上传。</div>
          </div>
          <div class="rounded-[18px] p-4 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-1">
            <div class="text-[12.5px] font-semibold text-[var(--text-primary)]">本地隐私与数据安全</div>
            <div class="text-[11.5px] text-[var(--text-muted)] leading-relaxed">任务记录、凭据保险箱与扩展通信均仅限本机 127.0.0.1，支持 SHA-256 校验。</div>
          </div>
          <div class="rounded-[18px] p-4 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-1">
            <div class="text-[12.5px] font-semibold text-[var(--text-primary)]">精致克制的桌面体验</div>
            <div class="text-[11.5px] text-[var(--text-muted)] leading-relaxed">浅/深毛玻璃主题、自适应侧边栏、实时保存设置与丝滑动画反馈。</div>
          </div>
        </div>

        <div class="rounded-[18px] p-5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-2">
          <div class="flex items-center gap-1.5 text-[12.5px] font-semibold text-[var(--text-primary)]">
            <ShieldAlert size={14} class="text-[var(--warning)]" />
            <span>免责声明</span>
          </div>
          <p class="text-[11.5px] text-[var(--text-secondary)] leading-relaxed">
            Veloce 仅为通用网络文件传输与下载管理工具，本身不提供、不托管、不索引任何音视频或受版权保护的第三方内容。使用者应自行确保所下载资源及使用方式符合所在地法律法规及目标网站服务条款；因不当使用产生的任何法律责任或损失均由使用者自行承担。本软件基于 MIT 协议按「原样」（AS IS）提供，不作任何明示或暗示的担保。
          </p>
        </div>
      {:else if tab === 'diagnostics'}
        <div class="rounded-[18px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
          <div class="p-6 space-y-4">
            <div class="flex items-center justify-between gap-4">
              <div>
                <div class="text-[13px] font-medium text-[var(--text-primary)]">SQLite 数据库完整性检查</div>
                <div class="text-[11.5px] text-[var(--text-muted)]">执行 PRAGMA integrity_check 并统计当前任务与分片记录</div>
              </div>
              <Button variant="outline" size="sm" disabled={checkingIntegrity} onclick={runIntegrityCheck}>
                {#if checkingIntegrity}
                  <Loader2 size={13} class="animate-spin" />
                {:else}
                  <ShieldCheck size={13.5} />
                {/if}
                <span>立即检测</span>
              </Button>
            </div>

            {#if integrityReport}
              <div
                class="rounded-[12px] p-3.5 border text-[12px] space-y-1 {integrityReport.ok
                  ? 'bg-[var(--success-soft)] border-[var(--success)]/30 text-[#16a34a] dark:text-[#4ade80]'
                  : 'bg-[var(--danger-soft)] border-[var(--danger-border)] text-[var(--danger)]'}"
              >
                <div class="font-medium flex items-center gap-1.5">
                  {#if integrityReport.ok}
                    <ShieldCheck size={14} />
                    <span>检查通过：{integrityReport.messages.join(', ')}</span>
                  {:else}
                    <AlertTriangle size={14} />
                    <span>异常：{integrityReport.messages.join('; ')}</span>
                  {/if}
                </div>
                <div class="text-[11.5px] text-[var(--text-secondary)] tabular-nums">
                  数据库体积 {formatBytes(integrityReport.dbSizeBytes)} · {integrityReport.taskCount} 条任务 · {integrityReport.segmentCount} 条分片
                </div>
              </div>
            {/if}
          </div>

          <div class="p-6 space-y-4">
            <div class="flex items-center justify-between gap-4">
              <div>
                <div class="text-[13px] font-medium text-[var(--text-primary)]">导出脱敏诊断 ZIP</div>
                <div class="text-[11.5px] text-[var(--text-muted)]">自动抹除代理密码、Cookie、Token 与 URL 参数，安全排查问题</div>
              </div>
              <Button variant="primary" size="sm" disabled={exportingDiag} onclick={runExportDiagnostics}>
                {#if exportingDiag}
                  <Loader2 size={13} class="animate-spin" />
                {:else}
                  <Download size={13.5} />
                {/if}
                <span>选择位置导出</span>
              </Button>
            </div>

            {#if lastExport}
              <div class="rounded-[12px] p-3.5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] text-[11.5px] space-y-1.5">
                <div class="flex items-center justify-between gap-2">
                  <span class="font-mono text-[var(--text-primary)] truncate">{lastExport.zipPath}</span>
                  <Button
                    variant="outline"
                    size="xs"
                    onclick={() => revealZip(lastExport?.zipPath ?? '')}
                    class="h-6.5 px-2.5"
                  >
                    定位文件
                  </Button>
                </div>
                <div class="text-[var(--text-muted)]">
                  大小 {formatBytes(lastExport.sizeBytes)} · 包含 {lastExport.includedFiles.join(', ')}
                </div>
              </div>
            {/if}
          </div>
        </div>
      {:else if tab === 'api'}
        <!-- Local REST API & Extension -->
        <div class="space-y-2">
          <div class="px-1 text-[11.5px] font-semibold text-[var(--text-muted)]">本地服务与 MCP</div>
          <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-5">
            <div class="flex items-center justify-between gap-4">
              <div>
                <div class="text-[13px] font-medium text-[var(--text-primary)]">本地 REST API / 扩展接管 / MCP 服务</div>
                <div class="text-[11.5px] text-[var(--text-muted)] mt-0.5">
                  监听状态：
                  {#if appInfo?.apiBoundPort}
                    <span class="font-mono text-[#16a34a] dark:text-[#4ade80]">http://127.0.0.1:{appInfo.apiBoundPort}</span>
                  {:else}
                    <span>未启动（重启生效）</span>
                  {/if}
                </div>
              </div>
              <Switch bind:checked={draft.api.enabled} ariaLabel="启用本地 REST API 服务" />
            </div>

            <Separator />

            <div class="grid grid-cols-[120px_1fr] gap-3 items-center">
              <label for="api-port" class="text-[12px] font-medium text-[var(--text-secondary)]">起始监听端口</label>
              <Input
                id="api-port"
                type="number"
                min="1024"
                max="65500"
                bind:value={draft.api.port}
                class="w-32 h-8.5 text-[12.5px] font-mono tabular-nums"
              />
            </div>

            <div class="space-y-1.5">
              <div class="flex items-center justify-between text-[12px] text-[var(--text-secondary)]">
                <span class="font-medium">API Token（X-Veloce-Token / Bearer）</span>
                <div class="flex items-center gap-1">
                  <Button variant="ghost" size="xs" onclick={() => (showToken = !showToken)} class="h-6.5 px-2 text-[11px]">
                    {showToken ? '隐藏' : '显示'}
                  </Button>
                  <Button variant="ghost" size="xs" onclick={() => copyText(draft.api.token, 'API Token')} class="h-6.5 px-2 text-[11px] text-[var(--text-primary)]">
                    <Copy size={11} />
                    <span>复制</span>
                  </Button>
                  <Button variant="ghost" size="xs" onclick={handleRegenerateToken} class="h-6.5 px-2 text-[11px] text-[var(--warning)]">
                    <RefreshCw size={11} />
                    <span>重置</span>
                  </Button>
                </div>
              </div>
              <Input
                type={showToken ? 'text' : 'password'}
                readonly
                value={draft.api.token}
                class="h-8.5 text-[12px] font-mono"
              />
            </div>

            <div class="flex flex-wrap gap-2 pt-1">
              <Button
                variant="outline"
                size="xs"
                onclick={() => {
                  const port = appInfo?.apiBoundPort ?? draft.api.port;
                  const cfg = JSON.stringify(
                    {
                      mcpServers: {
                        veloce: {
                          url: `http://127.0.0.1:${port}/mcp`,
                          headers: { Authorization: `Bearer ${draft.api.token}` },
                        },
                      },
                    },
                    null,
                    2
                  );
                  copyText(cfg, 'MCP HTTP 配置 JSON');
                }}
              >
                <Copy size={11.5} />
                <span>复制 MCP (HTTP) 配置</span>
              </Button>

              <Button
                variant="outline"
                size="xs"
                onclick={() => {
                  const cfg = JSON.stringify(
                    {
                      mcpServers: {
                        veloce: {
                          command: 'veloce-cli',
                          args: ['mcp'],
                        },
                      },
                    },
                    null,
                    2
                  );
                  copyText(cfg, 'MCP stdio 配置 JSON');
                }}
              >
                <Copy size={11.5} />
                <span>复制 MCP (stdio) 配置</span>
              </Button>
            </div>
          </div>
        </div>

        <!-- Webhook & Post-Download Script -->
        <div class="space-y-2">
          <div class="px-1 text-[11.5px] font-semibold text-[var(--text-muted)]">自动化回调</div>
          <div class="rounded-[18px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
            <div class="p-6 space-y-4">
              <div class="flex items-center justify-between">
                <span class="text-[13px] font-medium text-[var(--text-primary)]">Webhook 回调通知</span>
                <Switch bind:checked={draft.automation.webhookEnabled} ariaLabel="启用 Webhook 回调通知" />
              </div>

              {#if draft.automation.webhookEnabled}
                <div class="space-y-2.5 pt-1">
                  <Input
                    type="url"
                    bind:value={draft.automation.webhookUrl}
                    placeholder="https://your-server.example/veloce-webhook"
                    class="h-8.5 text-[12px] font-mono"
                  />
                  <Input
                    type="password"
                    bind:value={draft.automation.webhookSecret}
                    placeholder="可选 HMAC-SHA256 签名密钥（X-Veloce-Signature）"
                    class="h-8.5 text-[12px]"
                  />
                  <div class="flex items-center gap-6 text-[12px] text-[var(--text-primary)]">
                    <div class="inline-flex items-center gap-2">
                      <Checkbox bind:checked={draft.automation.webhookOnComplete} ariaLabel="下载完成触发" />
                      <span>下载完成触发</span>
                    </div>
                    <div class="inline-flex items-center gap-2">
                      <Checkbox bind:checked={draft.automation.webhookOnFail} ariaLabel="下载失败触发" />
                      <span>下载失败触发</span>
                    </div>
                  </div>
                </div>
              {/if}
            </div>

            <div class="p-5 space-y-2.5">
              <div class="flex items-center justify-between">
                <span class="text-[13px] font-medium text-[var(--text-primary)]">下载完成后执行脚本</span>
                <Switch bind:checked={draft.automation.postScriptEnabled} ariaLabel="下载完成后执行脚本" />
              </div>
              {#if draft.automation.postScriptEnabled}
                <Input
                  type="text"
                  bind:value={draft.automation.postScriptCommand}
                  placeholder="例如：python D:/scripts/notify.py"
                  class="h-8.5 text-[12px] font-mono"
                />
                <div class="text-[11px] text-[var(--text-muted)] leading-relaxed">
                  元数据仅通过环境变量安全传入：<code>VELOCE_TASK_ID</code>、<code>VELOCE_FILENAME</code>、<code>VELOCE_FILE_PATH</code>、<code>VELOCE_SAVE_DIR</code>、<code>VELOCE_SHA256</code>、<code>VELOCE_BYTES</code>
                </div>
              {/if}
            </div>
          </div>
        </div>
      {:else if tab === 'vault'}
        <!-- Isolated WebView2 Login -->
        <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
          <div>
            <div class="text-[13px] font-medium text-[var(--text-primary)]">隔离登录窗口捕获 Cookie</div>
            <div class="text-[11.5px] text-[var(--text-muted)] mt-0.5">独立无痕 WebView2 会话，捕获后立即 AES-256-GCM 加密存储并销毁临时目录</div>
          </div>
          <div class="grid grid-cols-3 gap-2.5">
            <Input type="text" bind:value={loginSiteKey} placeholder="站点标识 (如 github)" class="h-8.5 text-[12px]" />
            <Input type="text" bind:value={loginDisplayName} placeholder="备注名称" class="h-8.5 text-[12px]" />
            <Input type="url" bind:value={loginUrl} placeholder="https://..." class="h-8.5 text-[12px]" />
          </div>
          <div class="flex items-center gap-2 pt-0.5">
            <Button variant="outline" size="sm" onclick={handleOpenLoginWindow}>
              打开隔离登录窗口
            </Button>
            <Button variant="primary" size="sm" onclick={handleCaptureCookies}>
              {loginWindowOpen ? '捕获登录态并销毁窗口' : '捕获 Cookie'}
            </Button>
          </div>
        </div>

        <!-- Manual Account Add -->
        <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
          <div class="text-[13px] font-medium text-[var(--text-primary)]">手动添加账号凭据 (AES-256-GCM)</div>
          <div class="grid grid-cols-3 gap-2.5">
            <Input type="text" bind:value={vSiteKey} placeholder="siteKey (如 github)" class="h-8.5 text-[12px]" />
            <Input type="text" bind:value={vDisplayName} placeholder="显示名称" class="h-8.5 text-[12px]" />
            <Input type="text" bind:value={vDomain} placeholder="域名 (可选)" class="h-8.5 text-[12px]" />
          </div>
          <Input type="password" bind:value={vToken} placeholder="可选：Bearer Token / PAT" class="h-8.5 text-[12px]" />
          <Input type="password" bind:value={vCookie} placeholder="可选：Cookie 字符串 (k=v; k2=v2)" class="h-8.5 text-[12px]" />
          <div class="flex items-center justify-between pt-0.5">
            <div class="inline-flex items-center gap-2 text-[12px] text-[var(--text-primary)]">
              <Checkbox bind:checked={vIsPrimary} ariaLabel="设为该站点默认主账号" />
              <span>设为该站点默认主账号</span>
            </div>
            <Button variant="primary" size="sm" onclick={saveVaultManual}>
              加密保存
            </Button>
          </div>
        </div>

        <!-- Saved Accounts List -->
        <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
          <div class="flex items-center justify-between">
            <span class="text-[13px] font-medium text-[var(--text-primary)]">已保存凭据</span>
            <Badge variant="secondary" size="xs">{vaultAccounts.length}</Badge>
          </div>
          {#if vaultAccounts.length === 0}
            <div class="text-[12px] text-[var(--text-muted)] py-3 text-center">保险箱为空</div>
          {:else}
            <div class="space-y-2">
              {#each vaultAccounts as acc (acc.id)}
                <div class="rounded-[12px] px-3.5 py-2.5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] flex items-center justify-between gap-2 text-[12px]">
                  <div class="min-w-0 flex items-center gap-2">
                    <span class="font-medium text-[var(--text-primary)]">{acc.displayName}</span>
                    <Badge variant="default" size="xs">{acc.siteKey}</Badge>
                    {#if acc.isPrimary}
                      <Badge variant="primary" size="xs">主</Badge>
                    {/if}
                    <span class="text-[11px] text-[var(--text-muted)]">
                      {[acc.hasCookies ? 'Cookie' : '', acc.hasToken ? 'Token' : ''].filter(Boolean).join(' + ') || '空'}
                    </span>
                  </div>
                  <Button
                    variant="ghost"
                    size="icon-xs"
                    onclick={() => removeVaultAccount(acc.id)}
                    class="text-[var(--text-muted)] hover:text-[var(--danger)] hover:bg-[var(--danger-soft)]"
                    title="删除凭据"
                    ariaLabel="删除凭据"
                  >
                    <Trash2 size={13.5} />
                  </Button>
                </div>
              {/each}
            </div>
          {/if}
        </div>

        <!-- Encrypted Backup Export / Import -->
        <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
          <div class="text-[13px] font-medium text-[var(--text-primary)]">加密备份与迁移 (.veloce-vault)</div>
          <div class="flex items-center gap-2">
            <Input
              type="password"
              bind:value={vaultBackupPassword}
              placeholder="输入备份/恢复口令（PBKDF2 + AES-256-GCM）"
              class="flex-1 h-8.5 text-[12px]"
            />
            <Button variant="outline" size="sm" onclick={handleExportVault}>
              导出备份
            </Button>
            <Button variant="outline" size="sm" onclick={handleImportVault}>
              导入恢复
            </Button>
          </div>
        </div>
      {:else if tab === 'bt'}
        <!-- BitTorrent Settings -->
        <div class="rounded-[18px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-5">
          <div class="flex items-center justify-between">
            <div>
              <div class="text-[13px] font-medium text-[var(--text-primary)]">纯 Rust BitTorrent 引擎 (librqbit)</div>
              <div class="text-[11.5px] text-[var(--text-muted)]">支持磁力链接、.torrent 种子与选择性文件下载</div>
            </div>
            <Switch bind:checked={draft.bt.enabled} ariaLabel="启用 BitTorrent 引擎" />
          </div>
          <div class="grid grid-cols-3 gap-3 text-[12px]">
            <div class="space-y-1.5">
              <span class="text-[var(--text-secondary)]">监听端口</span>
              <Input type="number" min="1024" max="65535" bind:value={draft.bt.listenPort} class="h-8.5 text-[12px] tabular-nums" />
            </div>
            <div class="space-y-1.5">
              <span class="text-[var(--text-secondary)]">最大分享率</span>
              <Input type="number" min="0" step="0.1" bind:value={draft.bt.maxSeedRatio} class="h-8.5 text-[12px] tabular-nums" />
            </div>
            <div class="flex flex-col justify-end gap-2 pb-1">
              <div class="inline-flex items-center gap-2 text-[var(--text-primary)]">
                <Checkbox bind:checked={draft.bt.enableDht} ariaLabel="启用 DHT" />
                <span>启用 DHT</span>
              </div>
              <div class="inline-flex items-center gap-2 text-[var(--text-primary)]">
                <Checkbox bind:checked={draft.bt.stopSeedingOnComplete} ariaLabel="完成后停种" />
                <span>完成后停种</span>
              </div>
            </div>
          </div>
          <div class="space-y-1.5">
            <div class="text-[11.5px] font-medium text-[var(--text-secondary)]">自定义 Tracker 列表（每行一条）</div>
            <Textarea rows={3} bind:value={btTrackersText} class="text-[11.5px] font-mono" />
          </div>
        </div>

        <!-- Auto-Extract + Orb + Protocol + Updater -->
        <div class="rounded-[18px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
          <div class="p-6 space-y-4">
            <div class="flex items-center justify-between">
              <span class="text-[13px] font-medium text-[var(--text-primary)]">下载完成后自动解压 (.zip / .7z / .tar.gz)</span>
              <Switch bind:checked={draft.autoExtract.enabled} ariaLabel="下载完成后自动解压" />
            </div>
            <div class="flex items-center gap-6 text-[12px] text-[var(--text-primary)]">
              <div class="inline-flex items-center gap-2">
                <Checkbox bind:checked={draft.autoExtract.createSubfolder} ariaLabel="自动创建同名子目录" />
                <span>自动创建同名子目录</span>
              </div>
              <div class="inline-flex items-center gap-2">
                <Checkbox bind:checked={draft.autoExtract.deleteArchiveToTrash} ariaLabel="解压成功后将原包移入回收站" />
                <span>解压成功后将原包移入回收站</span>
              </div>
            </div>
          </div>

          <div class="p-6 space-y-4.5">
            <div class="flex items-center justify-between gap-2 pt-1">
              <div class="text-[12px] text-[var(--text-secondary)] flex items-center gap-1.5 flex-wrap">
                <span>系统协议关联：</span>
                <Badge variant={protocolStatus?.magnetRegistered ? 'success' : 'secondary'} size="xs">magnet</Badge>
                <Badge variant={protocolStatus?.veloceSchemeRegistered ? 'success' : 'secondary'} size="xs">veloce</Badge>
                <Badge variant={protocolStatus?.torrentFileRegistered ? 'success' : 'secondary'} size="xs">.torrent</Badge>
              </div>
              <div class="flex items-center gap-2 shrink-0">
                <Button variant="primary" size="xs" onclick={handleRegisterProtocols}>
                  一键注册
                </Button>
                <Button variant="outline" size="xs" onclick={handleUnregisterProtocols}>
                  取消
                </Button>
              </div>
            </div>
          </div>
        </div>
      {/if}
    </div>
  </div>
  </div>
</Dialog>

<style>
  .settings-rail {
    display:flex; flex-direction:column; width:194px; padding:22px 12px 18px;
    background:var(--bg-sidebar); border-right:1px solid var(--border-subtle);
  }
  .nav-item, .advanced-panel summary {
    display:flex; align-items:center; gap:11px; cursor:pointer; color:var(--text-nav);
    width:100%; font-size:1rem; font-weight:500; padding:0 12px; min-height:40px;
    border-radius:10px; margin-bottom:3px; transition:background .15s;
  }
  .nav-item:hover, .advanced-panel summary:hover {background: var(--bg-nav-active)}
  .nav-item[aria-current] {color:var(--accent-ink); background:var(--bg-nav-active); font-weight:700}
  .advanced-panel {border-top:1px solid var(--border-subtle); padding-top:12px}
  .advanced-panel summary {justify-content:space-between; color:var(--text-secondary); padding:0 6px}
  .advanced-panel[open] summary :global(svg) {transform:rotate(180deg)}
  .rows {display:flex; flex-direction:column}
  .rows > div {min-height:55px; display:flex; align-items:center; justify-content:space-between; gap:12px; font-size:1rem}
  .rows > div + div {border-top:1px solid var(--border-subtle)}
  @media (max-height: 645px) {
    .nav-item {min-height:34px; margin-bottom:1px}
    .settings-rail {padding-block:12px}
    .rows > div {min-height:49px}
  }
  .rows small {display:block; color:var(--text-secondary); font-size:.88rem; padding-top:3px}
  @keyframes previewWaveScroll {
    0% { transform: translateX(0); }
    100% { transform: translateX(-50%); }
  }
  .preview-wave-front { animation: previewWaveScroll 2.8s linear infinite; }
  .preview-wave-back { animation: previewWaveScroll 4.6s linear infinite reverse; }
</style>
