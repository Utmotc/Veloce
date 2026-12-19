<script lang="ts">
  import { api, createDefaultPreferences } from '../api';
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
  } from './ui';
  import type {
    AppInfo,
    CategoryRule,
    DbIntegrityReport,
    DiagnosticExportResult,
    FfmpegStatus,
    InstalledExtension,
    MirrorBenchmarkResult,
    Preferences,
    ProtocolAssociationStatus,
    SpeedSchedule,
    UpdateCheckResult,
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
  } from 'lucide-svelte';

  interface Props {
    prefs: Preferences;
    appInfo: AppInfo | null;
    initialTab?: 'general' | 'network' | 'api' | 'vault' | 'bt' | 'schedule' | 'appearance' | 'categories' | 'diagnostics';
    onClose: () => void;
    onSaved: (next: Preferences) => void;
    onNotify: (msg: string, isError?: boolean) => void;
  }

  let { prefs, appInfo, initialTab = 'general', onClose, onSaved, onNotify }: Props = $props();

  let tab = $state<'general' | 'network' | 'api' | 'vault' | 'bt' | 'schedule' | 'appearance' | 'categories' | 'diagnostics'>('general');
  let appliedInitialTab = false;
  $effect(() => {
    if (!appliedInitialTab) {
      appliedInitialTab = true;
      tab = initialTab;
    }
  });
  let showToken = $state(false);
  let draft = $state<Preferences>(createDefaultPreferences());
  let globalLimitKbps = $state(0);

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

  $effect(() => {
    draft = {
      ...prefs,
      proxy: { ...prefs.proxy },
      githubMirror: {
        ...prefs.githubMirror,
        mirrors: prefs.githubMirror.mirrors.map((m) => ({ ...m })),
      },
      api: { ...prefs.api },
      automation: { ...prefs.automation },
      bt: { ...prefs.bt, trackers: [...prefs.bt.trackers] },
      autoExtract: { ...prefs.autoExtract },
      updater: { ...prefs.updater },
    };
    btTrackersText = prefs.bt.trackers.join('\n');
    globalLimitKbps = Math.round(prefs.globalSpeedLimitBps / 1024);
  });

  $effect(() => {
    api.listCategoryRules().then((r) => (rules = r)).catch(() => {});
    api.listSpeedSchedules().then((s) => (schedules = s)).catch(() => {});
    api.detectSystemProxy().then((p) => (detectedProxy = p)).catch(() => {});
    api.getMirrorBenchmarks().then((b) => (benchmarks = b)).catch(() => {});
    api.listExtensions().then((e) => (extensions = e)).catch(() => {});
    api.getFfmpegStatus().then((f) => (ffmpegStatus = f)).catch(() => {});
    api.listVaultAccounts().then((a) => (vaultAccounts = a)).catch(() => {});
    api.getProtocolAssociationStatus().then((p) => (protocolStatus = p)).catch(() => {});
  });

  const accents = [
    { id: 'blue', label: '经典蓝', color: '#3b82f6' },
    { id: 'indigo', label: '电光靛', color: '#6366f1' },
    { id: 'emerald', label: '翡翠绿', color: '#10b981' },
    { id: 'cyan', label: '极光青', color: '#06b6d4' },
    { id: 'amber', label: '琥珀金', color: '#f59e0b' },
    { id: 'rose', label: '绯红玫', color: '#f43f5e' },
    { id: 'zinc', label: '极简灰', color: '#71717a' },
  ];

  async function chooseDefaultDir() {
    const picked = await api.pickDirectory(draft.defaultDownloadDir);
    if (picked) draft.defaultDownloadDir = picked;
  }

  async function savePreferences() {
    try {
      const payload: Preferences = {
        ...draft,
        globalSpeedLimitBps: Math.max(0, globalLimitKbps) * 1024,
        bt: {
          ...draft.bt,
          trackers: btTrackersText
            .split(/\r?\n/)
            .map((s) => s.trim())
            .filter(Boolean),
        },
      };
      const updated = await api.updatePreferences(payload);
      onSaved(updated);
      onNotify('偏好设置已保存');
    } catch (err) {
      onNotify(`保存失败：${err}`, true);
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

  async function handleDownloadUpdate() {
    if (!updateResult) return;
    downloadingUpdate = true;
    try {
      const path = await api.downloadVerifiedUpdate(updateResult);
      onNotify(`更新包已下载并通过校验：${path}`);
    } catch (err) {
      onNotify(`下载更新失败：${err}`, true);
    } finally {
      downloadingUpdate = false;
    }
  }

  const tabs = [
    { id: 'general' as const, label: '下载与系统', desc: '默认保存路径、并发性能、托盘行为与智能校验', icon: Sliders },
    { id: 'network' as const, label: '网络与镜像', desc: '作用域代理配置与 GitHub 镜像节点测速回退', icon: Globe },
    { id: 'api' as const, label: '接口自动化', desc: '本地 REST / MCP 服务、扩展接管与 Webhook 脚本', icon: Plug },
    { id: 'vault' as const, label: '凭据保险箱', desc: 'AES-256-GCM 加密凭据、隔离登录与迁移备份', icon: KeyRound },
    { id: 'bt' as const, label: 'BT 与解压', desc: 'BitTorrent 引擎、自动解压、悬浮球与系统协议', icon: HardDriveDownload },
    { id: 'schedule' as const, label: '定时限速', desc: '按星期与时间段自动切换下载带宽上限', icon: Clock },
    { id: 'categories' as const, label: '自动分类', desc: '根据文件后缀自动归类到指定子目录或路径', icon: FolderTree },
    { id: 'appearance' as const, label: '外观主题', desc: '切换浅色、暗黑模式与全局主题强调色', icon: Palette },
    { id: 'diagnostics' as const, label: '诊断运维', desc: '数据库完整性自检与脱敏诊断日志导出', icon: Stethoscope },
  ];

  const activeTabMeta = $derived(tabs.find((t) => t.id === tab) ?? tabs[0]);
</script>

<Dialog open={true} {onClose} maxWidth="max-w-[900px]" class="h-[680px] max-h-[calc(100vh-2rem)] flex overflow-hidden rounded-[22px]">
  <!-- Left Navigation Rail (unified with main Sidebar monochrome style, taller 46px nav items) -->
  <div class="w-[224px] shrink-0 border-r border-[var(--border-subtle)] bg-[var(--bg-sidebar)] flex flex-col select-none">
    <div class="px-5 pt-7 pb-5 flex items-center justify-between">
      <span class="text-[16.5px] font-bold tracking-[-0.02em] text-[var(--text-primary)]">偏好设置</span>
      <Badge variant="secondary" size="xs" class="text-[10.5px] font-normal text-[var(--text-muted)]">
        v{appInfo?.version ?? '0.1.0'}
      </Badge>
    </div>

    <nav class="flex-1 overflow-y-auto veloce-scroll space-y-1.5 pb-4">
      {#each tabs as t (t.id)}
        {@const Icon = t.icon}
        {@const active = tab === t.id}
        <div class="relative px-3">
          {#if active}
            <span
              aria-hidden="true"
              class="absolute left-0 top-1/2 -translate-y-1/2 w-[3.5px] h-[26px] rounded-r-full bg-[#111111] dark:bg-white"
            ></span>
          {/if}
          <Button
            variant="ghost"
            size="sm"
            onclick={() => (tab = t.id)}
            class="w-full h-[46px] px-3.5 rounded-[12px] justify-start gap-3 text-[13.5px] {active
              ? 'bg-[var(--bg-nav-active)] text-[var(--text-primary)] font-semibold hover:bg-[var(--bg-nav-active)]'
              : 'text-[var(--text-nav)] font-normal hover:bg-[var(--bg-nav-active)]/60 hover:text-[var(--text-primary)]'}"
          >
            <Icon size={16.5} strokeWidth={active ? 2.1 : 1.75} class={active ? 'text-[var(--text-primary)]' : 'text-[var(--text-secondary)]'} />
            <span>{t.label}</span>
          </Button>
        </div>
      {/each}
    </nav>

    <div class="p-3.5 border-t border-[var(--border-subtle)]">
      <div class="px-3.5 py-2.5 rounded-[12px] bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[11px] text-[var(--text-muted)] space-y-1">
        <div class="flex items-center justify-between">
          <span class="font-medium text-[var(--text-primary)]">
            {appInfo?.portableMode ? '绿色便携模式' : '标准安装模式'}
          </span>
          <span class="w-1.5 h-1.5 rounded-full bg-[#22c55e]"></span>
        </div>
        <div class="truncate text-[10.5px]" title={appInfo?.dataDir}>{appInfo?.dataDir}</div>
      </div>
    </div>
  </div>

  <!-- Right Content Pane -->
  <div class="flex-1 flex flex-col min-w-0 h-full bg-[var(--bg-canvas)]">
    <!-- Airy Header -->
    <div class="px-8 pt-7 pb-5 shrink-0 flex items-start justify-between gap-4 border-b border-[var(--border-subtle)]">
      <div>
        <h2 class="text-[19px] font-bold tracking-[-0.02em] text-[var(--text-primary)] leading-tight">
          {activeTabMeta.label}
        </h2>
        <p class="mt-1.5 text-[12.5px] text-[var(--text-muted)]">
          {activeTabMeta.desc}
        </p>
      </div>
      <Button
        variant="outline"
        size="icon-sm"
        onclick={onClose}
        ariaLabel="关闭设置"
      >
        <X size={14} />
      </Button>
    </div>

    <!-- Scrollable Grouped Content (generous vertical rhythm & row padding) -->
    <div class="flex-1 overflow-y-auto veloce-scroll px-8 py-6 space-y-7">
      {#if tab === 'general'}
        <!-- Group 1: Storage & Speed -->
        <div class="space-y-2.5">
          <div class="px-1 text-[12px] font-semibold text-[var(--text-muted)]">存储与传输性能</div>
          <div class="rounded-[16px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
            <div class="px-6 py-5 space-y-2.5">
              <label for="def-dir" class="text-[13px] font-medium text-[var(--text-primary)]">默认下载目录</label>
              <div class="flex items-center gap-2.5">
                <Input
                  id="def-dir"
                  type="text"
                  bind:value={draft.defaultDownloadDir}
                  class="flex-1 h-9.5 rounded-[11px]"
                />
                <Button
                  variant="outline"
                  size="default"
                  onclick={chooseDefaultDir}
                >
                  <FolderOpen size={14} />
                  <span>浏览目录</span>
                </Button>
              </div>
            </div>

            <div class="px-6 py-5 grid grid-cols-2 gap-7">
              <div class="space-y-2.5">
                <div class="flex items-center justify-between text-[13px]">
                  <span class="font-medium text-[var(--text-primary)]">最大并发任务数</span>
                  <Badge variant="primary" size="xs" class="px-2.5">{draft.maxConcurrentTasks} 个</Badge>
                </div>
                <Slider min={1} max={10} bind:value={draft.maxConcurrentTasks} />
              </div>

              <div class="space-y-2.5">
                <div class="flex items-center justify-between text-[13px]">
                  <span class="font-medium text-[var(--text-primary)]">默认分片线程数</span>
                  <Badge variant="primary" size="xs" class="px-2.5">{draft.defaultConnections} 线程</Badge>
                </div>
                <Slider min={1} max={32} bind:value={draft.defaultConnections} />
              </div>
            </div>

            <div class="px-6 py-4.5 flex items-center justify-between gap-4">
              <div class="space-y-0.5">
                <div class="text-[13px] font-medium text-[var(--text-primary)]">全局下载限速</div>
                <div class="text-[12px] text-[var(--text-muted)]">设为 0 表示不限制总下载速率</div>
              </div>
              <div class="flex items-center gap-2 shrink-0">
                <Input
                  id="global-limit"
                  type="number"
                  min="0"
                  step="256"
                  bind:value={globalLimitKbps}
                  class="w-28 h-9 text-right text-[12.5px] tabular-nums"
                />
                <span class="text-[12px] text-[var(--text-muted)]">KB/s</span>
              </div>
            </div>
          </div>
        </div>

        <!-- Group 2: Window & System Behavior -->
        <div class="space-y-2.5">
          <div class="px-1 text-[12px] font-semibold text-[var(--text-muted)]">窗口与系统行为</div>
          <div class="rounded-[16px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
            <div class="px-6 py-4.5 flex items-center justify-between gap-5">
              <div class="space-y-0.5">
                <div class="text-[13px] font-medium text-[var(--text-primary)]">点击关闭按钮时</div>
                <div class="text-[12px] text-[var(--text-muted)]">选择点击右上角关闭按钮后的默认窗口动作</div>
              </div>
              <Select
                size="sm"
                class="w-[184px]"
                value={draft.closeBehavior}
                onValueChange={(v) => (draft.closeBehavior = v as typeof draft.closeBehavior)}
                options={[
                  { value: 'minimize_to_tray', label: '最小化到系统托盘' },
                  { value: 'exit', label: '直接退出 Veloce' },
                ]}
              />
            </div>

            <div class="px-6 py-4.5 flex items-center justify-between gap-5">
              <div class="space-y-0.5">
                <div class="text-[13px] font-medium text-[var(--text-primary)]">极致轻量模式（销毁 WebView）</div>
                <div class="text-[12px] text-[var(--text-muted)]">最小化到托盘时销毁界面进程释放内存，Rust 核心继续后台下载</div>
              </div>
              <Switch bind:checked={draft.lightweightMode} ariaLabel="极致轻量模式" />
            </div>

            <div class="px-6 py-4.5 flex items-center justify-between gap-5">
              <div class="space-y-0.5">
                <div class="text-[13px] font-medium text-[var(--text-primary)]">托盘悬停显示实时网速</div>
                <div class="text-[12px] text-[var(--text-muted)]">下载时在系统托盘提示中动态更新任务数与总速率</div>
              </div>
              <Switch bind:checked={draft.showTraySpeed} ariaLabel="托盘悬停显示实时网速" />
            </div>

            <div class="px-6 py-4.5 flex items-center justify-between gap-5">
              <div class="space-y-0.5">
                <div class="text-[13px] font-medium text-[var(--text-primary)]">Windows 通知中心聚合进度条</div>
                <div class="text-[12px] text-[var(--text-muted)]">后台下载时原地静默更新通知进度，完成或失败时提醒</div>
              </div>
              <Switch bind:checked={draft.toastProgressEnabled} ariaLabel="Windows 通知中心聚合进度条" />
            </div>

            <div class="px-6 py-4.5 flex items-center justify-between gap-5">
              <div class="space-y-0.5">
                <div class="text-[13px] font-medium text-[var(--text-primary)]">下载期间防止系统休眠</div>
                <div class="text-[12px] text-[var(--text-muted)]">有活跃下载任务时阻止电脑自动睡眠，完成后恢复</div>
              </div>
              <Switch bind:checked={draft.keepAwake} ariaLabel="下载期间防止系统休眠" />
            </div>
          </div>
        </div>

        <!-- Group 3: Smart Features -->
        <div class="space-y-2.5">
          <div class="px-1 text-[12px] font-semibold text-[var(--text-muted)]">智能辅助与校验</div>
          <div class="rounded-[16px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
            <div class="px-6 py-4.5 flex items-center justify-between gap-5">
              <div class="space-y-0.5">
                <div class="text-[13px] font-medium text-[var(--text-primary)]">剪贴板下载链接智能监测</div>
                <div class="text-[12px] text-[var(--text-muted)]">检测到复制可下载直链时弹出轻提示，一键发起下载</div>
              </div>
              <Switch bind:checked={draft.clipboardMonitor} ariaLabel="剪贴板下载链接智能监测" />
            </div>

            <div class="px-6 py-4.5 flex items-center justify-between gap-5">
              <div class="space-y-0.5">
                <div class="text-[13px] font-medium text-[var(--text-primary)]">分片级增量 SHA-256 完整性校验</div>
                <div class="text-[12px] text-[var(--text-muted)]">落盘时复核分片一致性并自动生成全量 SHA-256</div>
              </div>
              <Switch bind:checked={draft.verifyChunkSha256} ariaLabel="分片级增量 SHA-256 完整性校验" />
            </div>

            <div class="px-6 py-4.5 flex items-center justify-between gap-5">
              <div class="space-y-0.5">
                <div class="text-[13px] font-medium text-[var(--text-primary)]">默认按文件类型自动分类</div>
                <div class="text-[12px] text-[var(--text-muted)]">新建任务未手动指定目录时，按后缀自动归入子目录</div>
              </div>
              <Switch bind:checked={draft.autoCategorize} ariaLabel="默认按文件类型自动分类" />
            </div>
          </div>
        </div>
      {:else if tab === 'network'}
        <!-- Proxy Config -->
        <div class="space-y-2">
          <div class="px-1 text-[11.5px] font-semibold text-[var(--text-muted)]">代理设置</div>
          <div class="rounded-[16px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-5">
            <div class="flex items-center justify-between gap-4">
              <div>
                <div class="text-[13px] font-medium text-[var(--text-primary)]">作用域代理模式</div>
                <div class="text-[11.5px] text-[var(--text-muted)]">可精细控制代理应用于下载、镜像探测或更新</div>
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
                当前检测到的系统代理：
                <span class="font-mono text-[var(--text-primary)]">
                  {detectedProxy ?? '未检测到活动代理（直连）'}
                </span>
              </div>
            {/if}

            {#if draft.proxy.mode === 'custom'}
              <div class="space-y-1.5">
                <label for="proxy-url" class="text-[12px] font-medium text-[var(--text-secondary)]">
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
                <label for="proxy-bypass" class="text-[12px] font-medium text-[var(--text-secondary)]">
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

        <!-- GitHub Mirrors -->
        <div class="space-y-2">
          <div class="px-1 text-[11.5px] font-semibold text-[var(--text-muted)]">GitHub 加速镜像</div>
          <div class="rounded-[16px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-5">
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
        </div>
      {:else if tab === 'schedule'}
        <div class="space-y-2.5">
          {#if schedules.length === 0}
            <div class="rounded-[16px] p-6 text-center text-[12.5px] text-[var(--text-muted)] border border-dashed border-[var(--border-strong)] bg-[var(--bg-sidebar)]/50">
              暂无定时限速计划。可在下方按「星期 + 时间段」设置自动切换策略（支持跨午夜）。
            </div>
          {:else}
            <div class="rounded-[16px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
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

        <div class="rounded-[16px] p-5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-3.5">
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
        <!-- Theme Mode with Visual Mini Previews -->
        <div class="space-y-2.5">
          <div class="px-1 text-[11.5px] font-semibold text-[var(--text-muted)]">界面外观模式</div>
          <div class="grid grid-cols-3 gap-3.5">
            {#each [
              { id: 'light', label: '纯净浅色', desc: '极简留白', icon: Sun },
              { id: 'dark', label: '深邃暗黑', desc: '护眼沉浸', icon: Moon },
              { id: 'system', label: '跟随系统', desc: '自动切换', icon: Monitor },
            ] as mode (mode.id)}
              {@const Icon = mode.icon}
              {@const selected = draft.theme === mode.id}
              <button
                type="button"
                onclick={() => {
                  draft.theme = mode.id;
                  savePreferences();
                }}
                class="text-left p-3.5 rounded-[16px] border transition-all cursor-pointer space-y-3 {selected
                  ? 'border-[#111111] dark:border-white ring-[3px] ring-[var(--ring-focus)] bg-[var(--bg-surface)]'
                  : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:border-[var(--border-strong)]'}"
              >
                <!-- Mini UI Preview Box -->
                <div
                  class="h-16 rounded-[10px] border overflow-hidden flex {mode.id === 'dark'
                    ? 'bg-[#0e1015] border-white/10'
                    : mode.id === 'light'
                      ? 'bg-white border-[#e5e7eb]'
                      : 'bg-gradient-to-r from-white via-white to-[#0e1015] border-[#d8dce3]'}"
                >
                  <div class="w-1/3 h-full p-2 space-y-1.5 {mode.id === 'dark' ? 'bg-[#141720] border-r border-white/10' : 'bg-[#f8f9fb] border-r border-[#eceef2]'}">
                    <div class="h-1.5 w-8 rounded-full {mode.id === 'dark' ? 'bg-white/60' : 'bg-[#111111]'}"></div>
                    <div class="h-1.5 w-10 rounded-full {mode.id === 'dark' ? 'bg-white/20' : 'bg-[#d1d5db]'}"></div>
                    <div class="h-1.5 w-7 rounded-full {mode.id === 'dark' ? 'bg-white/15' : 'bg-[#e5e7eb]'}"></div>
                  </div>
                  <div class="flex-1 p-2 space-y-1.5">
                    <div class="h-1.5 w-12 rounded-full {mode.id === 'dark' ? 'bg-white/50' : 'bg-[#111111]/80'}"></div>
                    <div class="h-3 w-full rounded-[4px] {mode.id === 'dark' ? 'bg-white/10' : 'bg-[#f3f4f6]'}"></div>
                    <div class="h-3 w-full rounded-[4px] {mode.id === 'dark' ? 'bg-white/10' : 'bg-[#f3f4f6]'}"></div>
                  </div>
                </div>
                <div class="flex items-center justify-between px-0.5">
                  <div class="flex items-center gap-1.5">
                    <Icon size={14} class="text-[var(--text-primary)]" />
                    <span class="text-[13px] font-semibold text-[var(--text-primary)]">{mode.label}</span>
                  </div>
                  {#if selected}
                    <span class="w-4.5 h-4.5 rounded-full bg-[#111111] dark:bg-white text-white dark:text-[#111111] inline-flex items-center justify-center">
                      <Check size={10.5} strokeWidth={3} />
                    </span>
                  {/if}
                </div>
              </button>
            {/each}
          </div>
        </div>

        <!-- Accent Color Swatches -->
        <div class="space-y-2.5">
          <div class="px-1 text-[11.5px] font-semibold text-[var(--text-muted)]">主题强调色</div>
          <div class="rounded-[16px] p-4 bg-[var(--bg-surface)] border border-[var(--border-subtle)] grid grid-cols-3 gap-2.5">
            {#each accents as a (a.id)}
              {@const selected = draft.accentColor === a.id}
              <Button
                variant="outline"
                size="default"
                onclick={() => {
                  draft.accentColor = a.id;
                  savePreferences();
                }}
                class="px-3.5 py-2.5 h-auto rounded-[12px] justify-between {selected
                  ? 'border-[#111111] dark:border-white ring-2 ring-[var(--ring-focus)] bg-[var(--bg-sidebar)] font-semibold'
                  : 'text-[var(--text-secondary)]'}"
              >
                <span class="flex items-center gap-2.5">
                  <span class="w-4 h-4 rounded-full shadow-inner ring-1 ring-black/10" style="background-color: {a.color}"></span>
                  <span>{a.label}</span>
                </span>
                {#if selected}
                  <Check size={13.5} strokeWidth={2.5} class="text-[var(--text-primary)]" />
                {/if}
              </Button>
            {/each}
          </div>
        </div>
      {:else if tab === 'categories'}
        <div class="rounded-[16px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
          {#each rules as rule (rule.id)}
            <div class="px-6 py-4.5 flex items-center justify-between gap-4">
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

        <div class="rounded-[16px] p-5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-3">
          <div class="text-[13px] font-semibold text-[var(--text-primary)]">新增分类规则</div>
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
      {:else if tab === 'diagnostics'}
        <div class="rounded-[16px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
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
          <div class="rounded-[16px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-5">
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

            <div class="flex items-center justify-between gap-4 text-[12.5px] text-[var(--text-primary)]">
              <span>浏览器扩展接管时弹窗确认（支持归还并冷却 5 分钟）</span>
              <Switch bind:checked={draft.api.extensionConfirmDownloads} ariaLabel="浏览器扩展接管时弹窗确认" />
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
          <div class="rounded-[16px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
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
        <div class="rounded-[16px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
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
        <div class="rounded-[16px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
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
        <div class="rounded-[16px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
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
        <div class="rounded-[16px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-4">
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
        <div class="rounded-[16px] p-6 bg-[var(--bg-surface)] border border-[var(--border-subtle)] space-y-5">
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
        <div class="rounded-[16px] border border-[var(--border-subtle)] bg-[var(--bg-surface)] divide-y divide-[var(--border-subtle)] overflow-hidden">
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
            <div class="flex items-center justify-between">
              <div>
                <div class="text-[13px] font-medium text-[var(--text-primary)]">桌面悬浮进度球</div>
                <div class="text-[11.5px] text-[var(--text-muted)]">置顶显示实时总下载速率与活跃任务数</div>
              </div>
              <Button variant="outline" size="sm" onclick={() => handleToggleOrb(!draft.floatingOrbEnabled)}>
                {draft.floatingOrbEnabled ? '隐藏悬浮球' : '开启悬浮球'}
              </Button>
            </div>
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

          <div class="p-6 space-y-4">
            <div class="flex items-center justify-between gap-3">
              <span class="text-[13px] font-medium text-[var(--text-primary)]">应用内更新与 Minisign 签名校验</span>
              <Select
                size="xs"
                class="w-[146px]"
                value={draft.updater.channel}
                onValueChange={(v) => (draft.updater.channel = v as typeof draft.updater.channel)}
                options={[
                  { value: 'stable', label: '稳定版 (stable)' },
                  { value: 'beta', label: '测试版 (beta)' },
                ]}
              />
            </div>
            <Input type="url" bind:value={draft.updater.manifestUrl} placeholder="更新清单 URL（Veloce manifest JSON 或 GitHub Releases API）" class="h-8.5 text-[12px] font-mono" />
            <Input type="text" bind:value={draft.updater.publicKey} placeholder="可选：Minisign 公钥（配置后强制验签防篡改）" class="h-8.5 text-[12px] font-mono" />
            <div class="flex items-center gap-2">
              <Button variant="outline" size="sm" disabled={checkingUpdate} onclick={handleCheckUpdate}>
                {checkingUpdate ? '检查中…' : '检查更新'}
              </Button>
              {#if updateResult?.hasUpdate && updateResult.downloadUrl}
                <Button variant="primary" size="sm" disabled={downloadingUpdate} onclick={handleDownloadUpdate}>
                  {downloadingUpdate ? '下载验签中…' : `下载并校验 ${updateResult.latestVersion}`}
                </Button>
              {/if}
            </div>
          </div>
        </div>
      {/if}
    </div>

    {#if tab === 'general' || tab === 'network' || tab === 'api' || tab === 'bt' || tab === 'appearance'}
      <Separator />
      <div class="px-8 py-4 shrink-0 flex justify-end gap-2.5 bg-[var(--bg-sidebar)]/60">
        <Button variant="outline" size="sm" onclick={onClose}>
          关闭
        </Button>
        <Button variant="primary" size="sm" onclick={savePreferences}>
          保存更改
        </Button>
      </div>
    {/if}
  </div>
</Dialog>
