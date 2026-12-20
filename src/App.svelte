<script lang="ts">
  import { onMount } from 'svelte';
  import { flip } from 'svelte/animate';
  import { fade, fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { Toaster, toast as sonner } from 'svelte-sonner';
  import { Popover, Tooltip as BitsTooltip } from 'bits-ui';
  import { api, createDefaultPreferences, isTauriRuntime } from './lib/api';
  import { detectFileKind, formatSpeed } from './lib/format';
  import { applyAppearanceToDom, initialAppearance, type AppearancePreview } from './lib/appearance.svelte';
  import type {
    AppInfo,
    SettingsTab,
    CategoryFilter,
    ClipboardDetectedPayload,
    DiskSpaceInfo,
    GlobalSnapshot,
    NavFilter,
    PendingHandoffPayload,
    Preferences,
    ShutdownCountdownPayload,
    TaskView,
  } from './lib/types';
  import Titlebar from './lib/components/Titlebar.svelte';
  import Sidebar from './lib/components/Sidebar.svelte';
  import TaskCard from './lib/components/TaskCard.svelte';
  import NewTaskModal from './lib/components/NewTaskModal.svelte';
  import TaskDetailDrawer from './lib/components/TaskDetailDrawer.svelte';
  import SettingsModal from './lib/components/SettingsModal.svelte';
  import HandoffModal from './lib/components/HandoffModal.svelte';
  import ExtensionsView from './lib/components/ExtensionsView.svelte';
  import { Button, Badge, SpeedNumber, Separator, Dialog, Checkbox, CloseDotButton } from './lib/components/ui';
  import { springPop, animateCardList } from './lib/motion';
  import {
    Plus,
    Pause,
    Play,
    AlertCircle,
    AlertTriangle,
    Info,
    Power,
    Clipboard,
    X,
    Check,
    ArrowDown,
  } from 'lucide-svelte';

  let preview = $state<AppearancePreview | null>(null);

  let appInfo = $state<AppInfo | null>(null);
  let prefs = $state<Preferences>(createDefaultPreferences());
  let diskSpace = $state<DiskSpaceInfo | null>(null);
  let extensionCount = $state(0);
  let snapshot = $state<GlobalSnapshot>({
    tasks: [],
    totalDownloadBps: 0,
    speedHistoryBps: Array(60).fill(0),
    activeCount: 0,
    queuedCount: 0,
    completedCount: 0,
    failedCount: 0,
    pausedCount: 0,
    effectiveGlobalLimitBps: 0,
    activeScheduleName: null,
  });

  let shutdownArmed = $state(false);
  let shutdownCountdown = $state<ShutdownCountdownPayload>({ active: false, remainingSeconds: 0 });
  let clipboardPrompt = $state<ClipboardDetectedPayload | null>(null);
  let modalInitialUrl = $state<string | null>(null);
  let pendingHandoffs = $state<PendingHandoffPayload[]>([]);

  let activeView = $state<'downloads' | 'extensions'>('downloads');
  let activeFilter = $state<NavFilter>('all');
  let activeCategory = $state<CategoryFilter>('all');
  let searchQuery = $state('');
  let selectedTaskId = $state<string | null>(null);
  let showNewModal = $state(false);
  let showSettings = $state(false);
  let showCloseConfirm = $state(false);
  let rememberCloseChoice = $state(false);
  let settingsInitialTab = $state<SettingsTab>('general');
  let speedPopoverOpen = $state(false);
  let searchInputEl = $state<HTMLInputElement | null>(null);

  let taskListEl = $state<HTMLDivElement | null>(null);
  let lastFilterKey = '';
  $effect(() => {
    const key = `${activeView}:${activeFilter}:${activeCategory}`;
    if (key !== lastFilterKey) {
      lastFilterKey = key;
      if (taskListEl) queueMicrotask(() => animateCardList(taskListEl));
    }
  });

  const systemTheme = window.matchMedia('(prefers-color-scheme: dark)');
  let systemDark = $state(systemTheme.matches);
  const visual = $derived(preview ?? prefs);
  const resolvedTheme = $derived<'light' | 'dark'>(
    visual.theme === 'dark' || (visual.theme === 'system' && systemDark) ? 'dark' : 'light'
  );

  function notify(msg: string, isError = false) {
    if (isError) {
      sonner.error(msg);
    } else {
      sonner.success(msg);
    }
  }

  $effect(() => {
    const root = document.documentElement;
    root.dataset.accent = visual.accentColor || 'zinc';
    root.classList.toggle('dark', resolvedTheme === 'dark');
    applyAppearanceToDom(visual.appearance ?? initialAppearance);
    void api.syncThemeIcons(resolvedTheme === 'dark');
  });

  async function refreshDiskSpace(dir?: string) {
    diskSpace = await api.getDiskSpace(dir ?? prefs.defaultDownloadDir);
  }

  async function refreshExtensionCount() {
    try {
      const list = await api.listExtensions();
      extensionCount = list.length;
    } catch {
      extensionCount = 0;
    }
  }

  let lastCompletedCount = -1;
  $effect(() => {
    const cur = snapshot.completedCount;
    if (lastCompletedCount !== -1 && cur !== lastCompletedCount) {
      refreshDiskSpace();
    }
    lastCompletedCount = cur;
  });

  onMount(() => {
    const syncSystemTheme = () => { systemDark = systemTheme.matches; };
    systemTheme.addEventListener('change', syncSystemTheme);
    let unlistenSnap: (() => void) | null = null;
    let unlistenShutdown: (() => void) | null = null;
    let unlistenClipboard: (() => void) | null = null;
    let unlistenHandoff: (() => void) | null = null;
    let unlistenExternalOpen: (() => void) | null = null;
    let unlistenPrefs: (() => void) | null = null;
    let unlistenCloseConfirm: (() => void) | null = null;

    (async () => {
      try {
        const [info, loadedPrefs, snap, powerState, pendingClip, handoffs, pendingOpen] =
          await Promise.all([
            api.getAppInfo(),
            api.getPreferences(),
            api.getSnapshot(),
            api.getPowerState(),
            api.takePendingClipboardUrl(),
            api.listPendingHandoffs(),
            api.takePendingExternalOpen(),
          ]);
        appInfo = info;
        prefs = loadedPrefs;
        snapshot = snap;
        shutdownArmed = powerState.shutdownArmed;
        shutdownCountdown = {
          active: powerState.shutdownCountdownActive,
          remainingSeconds: powerState.shutdownRemainingSeconds,
        };
        if (pendingClip) {
          if (pendingClip.autoOpen ?? loadedPrefs.clipboardAutoOpen) {
            // Auto-open is handled by the standalone download panel when Veloce is in
            // the background. The main window itself must never pop the New Task modal
            // from a clipboard link — the user opens it manually when needed.
            void api.consumeClipboardUrl(pendingClip.url);
          } else {
            clipboardPrompt = pendingClip;
          }
        }
        if (!isTauriRuntime() && handoffs.length > 0) pendingHandoffs = handoffs;
        if (pendingOpen) {
          modalInitialUrl = pendingOpen;
          showNewModal = true;
        }
        await Promise.all([refreshDiskSpace(loadedPrefs.defaultDownloadDir), refreshExtensionCount()]);
        if (isTauriRuntime() && loadedPrefs.updater?.autoCheck) {
          setTimeout(() => {
            void api
              .checkForUpdates()
              .then((r) => {
                if (r.hasUpdate && r.latestVersion) {
                  notify(`发现新版本 v ${r.latestVersion}，可在「设置 → 版本更新」下载`);
                }
              })
              .catch(() => {});
          }, 3500);
        }
      } catch (err) {
        notify(`初始化失败：${err}`, true);
      }

      unlistenSnap = await api.listenSnapshot((snap) => {
        snapshot = snap;
      });
      unlistenShutdown = await api.listenShutdownCountdown((payload) => {
        shutdownCountdown = payload;
        if (payload.active) shutdownArmed = false;
      });
      unlistenClipboard = await api.listenClipboardDetected((payload) => {
        if (!(payload.autoOpen ?? prefs.clipboardAutoOpen)) {
          clipboardPrompt = payload;
          return;
        }
        // Any auto-open delivery belongs to the standalone handoff panel. If a late
        // event still reaches the main WebView, acknowledge and drop it instead of
        // opening the New Task modal inside the software.
        clipboardPrompt = null;
        void api.consumeClipboardUrl(payload.url);
      }, 'main');
      unlistenHandoff = await api.listenExtensionHandoff((payload) => {
        if (isTauriRuntime()) return;
        if (!pendingHandoffs.some((p) => p.handoffId === payload.handoffId)) {
          pendingHandoffs = [...pendingHandoffs, payload];
        }
      });
      unlistenExternalOpen = await api.listenExternalOpen((target) => {
        modalInitialUrl = target;
        showNewModal = true;
      });
      unlistenPrefs = await api.listenPreferencesUpdated((next) => {
        prefs = next;
      });
      unlistenCloseConfirm = await api.listenCloseConfirmRequested(() => {
        rememberCloseChoice = false;
        showCloseConfirm = true;
      });
    })();

    const onKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'n') {
        e.preventDefault();
        modalInitialUrl = null;
        showNewModal = true;
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        searchInputEl?.focus();
      } else if (e.key === 'Escape') {
        if (showNewModal) showNewModal = false;
        else if (showSettings) showSettings = false;
        else if (selectedTaskId) selectedTaskId = null;
      }
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      systemTheme.removeEventListener('change', syncSystemTheme);
      window.removeEventListener('keydown', onKeyDown);
      if (unlistenSnap) unlistenSnap();
      if (unlistenShutdown) unlistenShutdown();
      if (unlistenClipboard) unlistenClipboard();
      if (unlistenHandoff) unlistenHandoff();
      if (unlistenExternalOpen) unlistenExternalOpen();
      if (unlistenPrefs) unlistenPrefs();
      if (unlistenCloseConfirm) unlistenCloseConfirm();
    };
  });

  function matchesCategory(t: TaskView, cat: CategoryFilter): boolean {
    if (cat === 'all') return true;
    const kind = detectFileKind(t.filename);
    switch (cat) {
      case 'video':
        return kind === 'video' || t.protocol === 'hls' || t.protocol === 'dash';
      case 'audio_image':
        return kind === 'audio' || kind === 'image';
      case 'archive':
        return kind === 'archive';
      case 'doc_app':
        return kind === 'doc' || kind === 'app' || kind === 'code';
      case 'bt':
        return t.protocol === 'bt';
      default:
        return true;
    }
  }

  const categoryLabels: Record<CategoryFilter, string> = {
    all: '全部',
    video: '视频媒体',
    audio_image: '音频图片',
    archive: '压缩镜像',
    doc_app: '文档程序',
    bt: 'BT 种子',
  };

  const categoryScopedTasks = $derived.by(() => {
    const q = searchQuery.trim().toLowerCase();
    return snapshot.tasks.filter((t) => {
      if (!matchesCategory(t, activeCategory)) return false;
      if (!q) return true;
      return (
        t.filename.toLowerCase().includes(q) ||
        t.url.toLowerCase().includes(q) ||
        t.saveDir.toLowerCase().includes(q)
      );
    });
  });

  const filteredTasks = $derived.by(() => {
    return categoryScopedTasks.filter((t) => {
      if (activeFilter === 'active') {
        return ['running', 'probing', 'queued', 'merging'].includes(t.status);
      }
      if (activeFilter === 'completed') {
        return t.status === 'completed';
      }
      if (activeFilter === 'stopped') {
        return ['paused', 'failed'].includes(t.status);
      }
      return true;
    });
  });

  const failedTasks = $derived(filteredTasks.filter((t) => t.status === 'failed'));
  const downloadingTasks = $derived(
    filteredTasks.filter((t) =>
      ['running', 'probing', 'merging', 'queued'].includes(t.status)
    )
  );
  const allCompletedFiltered = $derived(
    filteredTasks.filter((t) => t.status === 'completed')
  );
  const pausedTasks = $derived(
    filteredTasks.filter((t) => t.status === 'paused')
  );

  // In 'all' view, show top 2 recent completions under "已完成" and paused + older history under "已暂停 / 下载历史"
  const recentCompletedTasks = $derived(
    activeFilter === 'all' ? allCompletedFiltered.slice(0, 2) : allCompletedFiltered
  );
  const historyTasks = $derived(
    activeFilter === 'all'
      ? [...pausedTasks, ...allCompletedFiltered.slice(2)]
      : pausedTasks
  );

  const selectedTask = $derived<TaskView | null>(
    selectedTaskId ? snapshot.tasks.find((t) => t.id === selectedTaskId) ?? null : null
  );

  const limitPresets = [
    { label: '不限速', bps: 0 },
    { label: '1 MB/s', bps: 1 * 1024 * 1024 },
    { label: '5 MB/s', bps: 5 * 1024 * 1024 },
    { label: '10 MB/s', bps: 10 * 1024 * 1024 },
    { label: '25 MB/s', bps: 25 * 1024 * 1024 },
  ];

  async function handleQuickLimit(bps: number) {
    try {
      const updated = await api.updatePreferences({ ...prefs, globalSpeedLimitBps: bps });
      prefs = updated;
      speedPopoverOpen = false;
      notify(bps > 0 ? '已更新全局限速' : '已取消全局限速');
    } catch (err) {
      notify(`设置限速失败：${err}`, true);
    }
  }

  async function handleToggleTheme() {
    const nextTheme = resolvedTheme === 'dark' ? 'light' : 'dark';
    try {
      prefs = await api.updatePreferences({ ...prefs, theme: nextTheme });
    } catch (err) {
      notify(`切换主题失败：${err}`, true);
    }
  }

  async function handleDelete(task: TaskView, deleteFiles = false) {
    try {
      await api.deleteTask(task.id, deleteFiles);
      if (selectedTaskId === task.id) selectedTaskId = null;
      notify(deleteFiles ? '已删除任务并将文件移入回收站' : '已移除任务记录');
    } catch (err) {
      notify(`删除失败：${err}`, true);
    }
  }

  async function handleReveal(task: TaskView) {
    try {
      await api.revealInFolder(task.saveDir, task.status === 'completed' ? task.filename : null);
    } catch (err) {
      notify(`打开目录失败：${err}`, true);
    }
  }

  async function handleToggleShutdownArmed() {
    try {
      const next = !shutdownArmed;
      const state = await api.setShutdownAfterComplete(next);
      shutdownArmed = state.shutdownArmed;
      notify(next ? '已开启：全部下载完成后将倒计时 60 秒关机' : '已取消完成后自动关机');
    } catch (err) {
      notify(`设置失败：${err}`, true);
    }
  }

  async function handleCancelShutdown() {
    try {
      const state = await api.cancelShutdown();
      shutdownArmed = state.shutdownArmed;
      shutdownCountdown = { active: false, remainingSeconds: 0 };
      notify('已取消系统关机');
    } catch (err) {
      notify(`取消关机失败：${err}`, true);
    }
  }

  function openNewTaskWithUrl(url: string | null) {
    if (url) void api.consumeClipboardUrl(url);
    modalInitialUrl = url;
    clipboardPrompt = null;
    showNewModal = true;
  }

  function dismissClipboardPrompt(rememberIgnore = false) {
    const current = clipboardPrompt;
    clipboardPrompt = null;
    if (!current) return;
    if (rememberIgnore) {
      void api.ignoreClipboardUrl(current.url);
    } else {
      void api.consumeClipboardUrl(current.url);
    }
  }

  function openSettingsTab(tab: SettingsTab = 'general') {
    settingsInitialTab = tab;
    showSettings = true;
  }

  async function handleOpenFile(task: TaskView) {
    try {
      await api.openTaskFile(task.saveDir, task.filename);
    } catch (err) {
      notify(`打开文件失败：${err}`, true);
    }
  }
</script>

<BitsTooltip.Provider delayDuration={250}>
  <div class="app-shell h-screen w-screen flex overflow-hidden bg-[var(--bg-canvas)] text-[var(--text-primary)]">
    <!-- Left Navigation Sidebar (spans full window height top-to-bottom) -->
    <Sidebar
      {activeView}
      {activeFilter}
      {activeCategory}
      {searchQuery}
      {snapshot}
      {appInfo}
      prefs={{ ...prefs, theme: resolvedTheme }}
      {diskSpace}
      {extensionCount}
      {shutdownArmed}
      onViewChange={(v) => {
        activeView = v;
        if (v === 'extensions') selectedTaskId = null;
      }}
      onFilterChange={(f) => (activeFilter = f)}
      onCategoryChange={(c) => (activeCategory = c)}
      onSearchChange={(q) => (searchQuery = q)}
      onOpenSettings={openSettingsTab}
      onToggleTheme={handleToggleTheme}
      onToggleShutdownArmed={handleToggleShutdownArmed}
      bind:searchInputEl
    />

    <!-- Right Main Workspace (one seamless frosted glass surface — no horizontal color seam) -->
    <div class="veloce-workspace flex-1 flex min-w-0 min-h-0 relative overflow-hidden">
      {#if activeView === 'extensions'}
        <ExtensionsView
          onNotify={notify}
          onCountChange={(count) => (extensionCount = count)}
        />
      {:else}
        <div class="flex-1 flex flex-col min-w-0 h-full">
          <!-- Open Airy Workspace Header (transparent to blend seamlessly into right workspace) -->
          <div
            data-tauri-drag-region
            class="shrink-0 px-8 pt-8 pb-5 space-y-4"
          >
            <!-- Row 1: Bold Title + Subtitle on Left, 3-Color Window Controls Inline on Right -->
            <div data-tauri-drag-region class="flex items-start justify-between gap-4">
              <div class="min-w-0" data-tauri-drag-region>
                <div class="flex items-center gap-2.5">
                  <h1 class="text-[23px] font-bold tracking-[-0.025em] text-[var(--text-primary)] leading-tight">
                    下载管理器
                  </h1>
                  {#if activeCategory !== 'all'}
                    <Button
                      variant="secondary"
                      size="xs"
                      onclick={() => (activeCategory = 'all')}
                      class="h-6 px-2.5 text-[11px]"
                      title="点击清除分类筛选"
                    >
                      <span>{categoryLabels[activeCategory]}</span>
                      <X size={11} />
                    </Button>
                  {/if}
                </div>
                <p class="mt-1 text-[12.5px] text-[var(--text-muted)] tracking-[0.01em]">
                  高效 · 简洁 · 专注下载
                </p>
              </div>

              <div class="pt-1.5">
                <Titlebar />
              </div>
            </div>

            <!-- Row 2: Action Pill Buttons on Left + Total Live Download Speed Pill on Far Right -->
            <div class="flex items-center justify-between gap-4">
              <div class="flex items-center gap-2.5">
                <Button
                  variant="primary"
                  size="sm"
                  onclick={() => openNewTaskWithUrl(null)}
                >
                  <Plus size={13.5} strokeWidth={2.2} />
                  <span>新增下载</span>
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={snapshot.activeCount + snapshot.queuedCount === 0}
                  onclick={() => api.pauseAll()}
                >
                  <Pause size={11.5} fill="currentColor" />
                  <span>全部暂停</span>
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={snapshot.pausedCount === 0}
                  onclick={() => api.resumeAll()}
                >
                  <Play size={11.5} fill="currentColor" />
                  <span>全部恢复</span>
                </Button>
              </div>

              <!-- Live Total Download Bandwidth Pill (click to quick-set global limit) -->
              <Popover.Root bind:open={speedPopoverOpen}>
                <Popover.Trigger
                  class="h-[34px] px-3.5 rounded-full bg-[var(--bg-pill)] border border-[var(--border-subtle)] hover:border-[var(--border-strong)] transition-all cursor-pointer inline-flex items-center justify-center gap-2 tabular-nums shrink-0 leading-none"
                  title="当前全部下载任务总占用网速（点击快速调整全局限速）"
                >
                  <span
                    class="w-2 h-2 rounded-full shrink-0 {snapshot.totalDownloadBps > 0
                      ? 'bg-[#22c55e] shadow-[0_0_6px_rgba(34,197,94,0.6)]'
                      : 'bg-[var(--text-muted)]/50'}"
                  ></span>
                  <span class="text-[12px] text-[var(--text-secondary)] leading-none">总速度</span>
                  <span class="inline-flex items-center justify-center gap-1 text-[13px] font-bold text-[var(--text-primary)] leading-none">
                    <ArrowDown size={12} strokeWidth={2.4} class="shrink-0 block {snapshot.totalDownloadBps > 0 ? 'text-[#22c55e]' : 'text-[var(--text-muted)]'}" />
                    <SpeedNumber bps={snapshot.totalDownloadBps} mode="speed" class="leading-none" />
                  </span>
                  {#if snapshot.effectiveGlobalLimitBps > 0}
                    <Badge variant="warning" size="xs" class="h-[18px] px-1.5 text-[10px] leading-none">
                      限 {formatSpeed(snapshot.effectiveGlobalLimitBps)}
                    </Badge>
                  {/if}
                </Popover.Trigger>

                <Popover.Portal>
                  <Popover.Content
                    sideOffset={8}
                    align="end"
                    class="bits-popover-content z-[70] w-52 p-2 rounded-[18px] bg-[var(--bg-elevated)] backdrop-blur-xl border border-[var(--border-strong)] shadow-[0_18px_44px_-10px_rgba(15,23,42,0.2)] space-y-1 outline-none"
                  >
                    <div class="px-3 py-1.5 text-[11.5px] font-medium text-[var(--text-muted)]">全局下载限速</div>
                    <Separator class="my-1" />
                    {#each limitPresets as preset (preset.bps)}
                      <Button
                        variant="ghost"
                        size="sm"
                        onclick={() => handleQuickLimit(preset.bps)}
                        class="w-full h-9.5 rounded-[10px] justify-between px-3 text-[12.5px] font-normal {prefs.globalSpeedLimitBps === preset.bps
                          ? 'bg-[var(--bg-nav-active)] text-[var(--accent)] font-semibold'
                          : ''}"
                      >
                        <span>{preset.label}</span>
                        {#if prefs.globalSpeedLimitBps === preset.bps}
                          <Check size={13.5} strokeWidth={2.5} class="text-[var(--accent)]" />
                        {/if}
                      </Button>
                    {/each}
                  </Popover.Content>
                </Popover.Portal>
              </Popover.Root>
            </div>
          </div>

        <!-- Scrollable Task Stream with FLIP smooth reordering -->
        <main class="flex-1 overflow-y-auto veloce-scroll px-8 pt-1 pb-6 flex flex-col">
          {#if filteredTasks.length === 0}
            <div
              in:fade={{ duration: 160 }}
              class="flex-1 min-h-full flex flex-col items-center justify-center text-center max-w-sm mx-auto pb-10"
            >
              <h2 class="text-[14.5px] font-semibold text-[var(--text-primary)]">
                {searchQuery || activeCategory !== 'all' ? '没有匹配的任务' : '暂无下载任务'}
              </h2>
              <p class="mt-1.5 text-[12.5px] text-[var(--text-muted)] leading-relaxed">
                {searchQuery || activeCategory !== 'all'
                  ? '尝试清除搜索词或切换回「全部任务」视图。'
                  : '支持 HTTP 多线程、HLS/DASH 流媒体、BitTorrent 磁力与 JS 扩展解析，按 Ctrl+N 快速添加。'}
              </p>
            </div>
          {:else}
            <div bind:this={taskListEl} class="space-y-5 pb-4">
              <!-- Pinned Failed Group -->
              {#if failedTasks.length > 0}
                <section>
                  <div class="flex items-center gap-2 mb-2.5 text-[13.5px] font-bold text-[var(--danger)]">
                    <AlertTriangle size={14} />
                    <span>需要处理（{failedTasks.length}）</span>
                  </div>
                  <div class="flex flex-col" style="gap: var(--list-gap);">
                    {#each failedTasks as task (task.id)}
                      <div
                        animate:flip={{ duration: 280, easing: cubicOut }}
                        in:fly={{ y: 8, duration: 190, easing: cubicOut }}
                        out:fade={{ duration: 120 }}
                      >
                        <TaskCard
                          {task}
                          selected={selectedTaskId === task.id}
                          onSelect={(id) => (selectedTaskId = selectedTaskId === id ? null : id)}
                          onPause={(id) => api.pauseTask(id)}
                          onResume={(id) => api.resumeTask(id)}
                          onRetry={(id) => api.retryTask(id)}
                          onReveal={handleReveal}
                          onOpenFile={handleOpenFile}
                          onDelete={(t, del) => handleDelete(t, del ?? false)}
                          onNotify={notify}
                        />
                      </div>
                    {/each}
                  </div>
                </section>
              {/if}

              <!-- Downloading Section (Green Status Dot) -->
              {#if downloadingTasks.length > 0}
                <section>
                  <div class="flex items-center gap-2 mb-2.5">
                    <span class="w-2 h-2 rounded-full bg-[#22c55e] shrink-0"></span>
                    <h2 class="text-[13.5px] font-bold text-[var(--text-primary)]">
                      正在下载
                    </h2>
                  </div>
                  <div class="flex flex-col" style="gap: var(--list-gap);">
                    {#each downloadingTasks as task (task.id)}
                      <div
                        animate:flip={{ duration: 280, easing: cubicOut }}
                        in:fly={{ y: 8, duration: 190, easing: cubicOut }}
                        out:fade={{ duration: 120 }}
                      >
                        <TaskCard
                          {task}
                          selected={selectedTaskId === task.id}
                          onSelect={(id) => (selectedTaskId = selectedTaskId === id ? null : id)}
                          onPause={(id) => api.pauseTask(id)}
                          onResume={(id) => api.resumeTask(id)}
                          onRetry={(id) => api.retryTask(id)}
                          onReveal={handleReveal}
                          onOpenFile={handleOpenFile}
                          onDelete={(t, del) => handleDelete(t, del ?? false)}
                          onNotify={notify}
                        />
                      </div>
                    {/each}
                  </div>
                </section>
              {/if}

              <!-- Completed Section (Green Check Circle) -->
              {#if recentCompletedTasks.length > 0}
                <section>
                  <div class="flex items-center gap-2 mb-2.5">
                    <span class="w-3.5 h-3.5 rounded-full bg-[#22c55e] text-white inline-flex items-center justify-center shrink-0">
                      <Check size={9.5} strokeWidth={3.2} />
                    </span>
                    <h2 class="text-[13.5px] font-bold text-[var(--text-primary)]">
                      已完成
                    </h2>
                  </div>
                  <div class="flex flex-col" style="gap: var(--list-gap);">
                    {#each recentCompletedTasks as task (task.id)}
                      <div
                        animate:flip={{ duration: 280, easing: cubicOut }}
                        in:fly={{ y: 8, duration: 190, easing: cubicOut }}
                        out:fade={{ duration: 120 }}
                      >
                        <TaskCard
                          {task}
                          selected={selectedTaskId === task.id}
                          onSelect={(id) => (selectedTaskId = selectedTaskId === id ? null : id)}
                          onPause={(id) => api.pauseTask(id)}
                          onResume={(id) => api.resumeTask(id)}
                          onRetry={(id) => api.retryTask(id)}
                          onReveal={handleReveal}
                          onOpenFile={handleOpenFile}
                          onDelete={(t, del) => handleDelete(t, del ?? false)}
                          onNotify={notify}
                        />
                      </div>
                    {/each}
                  </div>
                </section>
              {/if}

              <!-- Paused / Download History Section (Gray Dot) -->
              {#if historyTasks.length > 0}
                <section>
                  <div class="flex items-center gap-2 mb-2.5">
                    <span class="w-2 h-2 rounded-full bg-[#9ca3af] shrink-0"></span>
                    <h2 class="text-[13.5px] font-bold text-[var(--text-primary)]">
                      已暂停 / 下载历史
                    </h2>
                  </div>
                  <div class="flex flex-col" style="gap: var(--list-gap);">
                    {#each historyTasks as task (task.id)}
                      <div
                        animate:flip={{ duration: 280, easing: cubicOut }}
                        in:fly={{ y: 8, duration: 190, easing: cubicOut }}
                        out:fade={{ duration: 120 }}
                      >
                        <TaskCard
                          {task}
                          historyMode={true}
                          selected={selectedTaskId === task.id}
                          onSelect={(id) => (selectedTaskId = selectedTaskId === id ? null : id)}
                          onPause={(id) => api.pauseTask(id)}
                          onResume={(id) => api.resumeTask(id)}
                          onRetry={(id) => api.retryTask(id)}
                          onReveal={handleReveal}
                          onOpenFile={handleOpenFile}
                          onDelete={(t, del) => handleDelete(t, del ?? false)}
                          onNotify={notify}
                        />
                      </div>
                    {/each}
                  </div>
                </section>
              {/if}
            </div>
          {/if}
        </main>
      </div>

      {/if}
    </div>
  </div>

  <!-- Floating Top-Layer Task Detail Card (does NOT squeeze main UI or cover top-right window controls) -->
  {#if selectedTask}
    {#key selectedTask.id}
      <TaskDetailDrawer
        task={selectedTask}
        onClose={() => (selectedTaskId = null)}
        onNotify={notify}
        onDelete={handleDelete}
      />
    {/key}
  {/if}

  <!-- Modals -->
  {#if showNewModal}
    <NewTaskModal
      {prefs}
      initialUrl={modalInitialUrl}
      onClose={() => {
        showNewModal = false;
        modalInitialUrl = null;
      }}
      onOpenSettings={() => {
        showNewModal = false;
        modalInitialUrl = null;
        openSettingsTab('general');
      }}
      onCreated={(count) => notify(count > 1 ? `已添加 ${count} 个下载任务` : '已创建下载任务')}
    />
  {/if}

  {#if showSettings}
    <SettingsModal
      {prefs}
      {appInfo}
      initialTab={settingsInitialTab}
      onPreview={(next) => (preview = next)}
      onClose={() => {
        showSettings = false;
        refreshExtensionCount();
        refreshDiskSpace();
      }}
      onSaved={(next) => {
        prefs = next;
        refreshDiskSpace(next.defaultDownloadDir);
      }}
      onNotify={notify}
    />
  {/if}

  <!-- Auto-Shutdown Countdown Banner -->
  {#if shutdownCountdown.active}
    <div
      use:springPop
      class="fixed bottom-5 inset-x-0 mx-auto w-fit z-[65] px-4 py-2.5 rounded-xl border border-[var(--danger-border)] bg-[var(--bg-elevated)] shadow-[var(--shadow-modal)] flex items-center gap-3 text-[12.5px]"
    >
      <Power size={15} class="text-[var(--danger)]" />
      <span class="text-[var(--text-primary)] font-medium tabular-nums">
        所有任务已完成，将在 {shutdownCountdown.remainingSeconds} 秒后自动关机
      </span>
      <Button
        variant="destructive"
        size="xs"
        onclick={handleCancelShutdown}
      >
        取消关机
      </Button>
    </div>
  {/if}

  <!-- Clipboard URL Detected Card -->
  {#if clipboardPrompt && !showNewModal}
    <div
      in:fly={{ x: 360, duration: 320, easing: cubicOut }}
      out:fly={{ x: 360, duration: 200 }}
      class="fixed bottom-5 right-5 z-[55] w-[320px] rounded-[18px] border border-[var(--border-strong)] bg-[var(--bg-elevated)] backdrop-blur-xl shadow-[var(--shadow-modal)] p-4 space-y-2.5"
    >
      <div class="flex items-start justify-between gap-2">
        <div class="flex items-center gap-2 text-[12px] font-medium text-[var(--text-primary)]">
          <Clipboard size={14} class="text-[var(--accent)]" />
          <span>检测到剪贴板下载链接</span>
        </div>
        <Button
          variant="ghost"
          size="icon-xs"
          onclick={() => dismissClipboardPrompt(false)}
          class="w-6 h-6"
          ariaLabel="关闭提示"
        >
          <X size={13} />
        </Button>
      </div>
      <div class="text-[11.5px] text-[var(--text-secondary)] truncate" title={clipboardPrompt.url}>
        {clipboardPrompt.filenameHint}
      </div>
      <div class="flex items-center justify-end gap-2">
        <Button
          variant="ghost"
          size="xs"
          onclick={() => dismissClipboardPrompt(true)}
        >
          忽略
        </Button>
        <Button
          variant="primary"
          size="xs"
          onclick={() => openNewTaskWithUrl(clipboardPrompt?.url ?? null)}
        >
          一键下载
        </Button>
      </div>
    </div>
  {/if}

  <!-- Browser Extension Handoff Confirmation Modal (browser preview only; Tauri uses standalone handoff-dialog window) -->
  {#if !isTauriRuntime() && pendingHandoffs.length > 0}
    <HandoffModal
      handoff={pendingHandoffs[0]}
      {prefs}
      onResolved={(id, action) => {
        pendingHandoffs = pendingHandoffs.filter((p) => p.handoffId !== id);
        notify(
          action === 'accept'
            ? '已接管浏览器下载并开始高速传输'
            : action === 'cancel'
              ? '已取消本次下载请求'
              : prefs.api.extensionCancelCooldown
                ? '已改用浏览器下载，该站点 5 分钟内不再接管'
                : '已改用浏览器下载'
        );
      }}
      onNotify={notify}
    />
  {/if}

  <!-- Close Confirmation Dialog (shown when closeBehavior === 'ask') -->
  {#if showCloseConfirm}
    <Dialog
      open={true}
      onClose={() => (showCloseConfirm = false)}
      maxWidth="max-w-[400px]"
      class="rounded-[18px] overflow-hidden"
    >
      <div class="px-5 py-4 flex items-center justify-between border-b border-[var(--border-subtle)]">
        <h2 class="text-[15px] font-bold text-[var(--text-primary)]">关闭主窗口</h2>
        <CloseDotButton onclick={() => (showCloseConfirm = false)} ariaLabel="取消关闭" title="取消关闭" />
      </div>
      <div class="px-5 py-4 space-y-4">
        <p class="text-[13px] text-[var(--text-secondary)] leading-relaxed">
          请选择关闭窗口后的操作，最小化到托盘后可继续后台下载。
        </p>
        <div class="inline-flex items-center gap-2 text-[12.5px] text-[var(--text-primary)]">
          <Checkbox bind:checked={rememberCloseChoice} ariaLabel="记住我的选择" />
          <button
            type="button"
            onclick={() => (rememberCloseChoice = !rememberCloseChoice)}
            class="cursor-pointer select-none"
          >
            记住我的选择
          </button>
        </div>
      </div>
      <div class="px-5 py-3.5 border-t border-[var(--border-subtle)] bg-[var(--bg-sidebar)]/50 flex items-center justify-end gap-2.5">
        <Button
          variant="outline"
          size="sm"
          onclick={async () => {
            showCloseConfirm = false;
            await api.confirmWindowClose('minimize_to_tray', rememberCloseChoice);
          }}
        >
          最小化到托盘
        </Button>
        <Button
          variant="destructive"
          size="sm"
          onclick={async () => {
            showCloseConfirm = false;
            await api.confirmWindowClose('exit', rememberCloseChoice);
          }}
        >
          结束软件
        </Button>
      </div>
    </Dialog>
  {/if}

  <!-- Sonner Stacked Floating Toasts (Top-Right below window dots so it never covers bottom buttons) -->
  <Toaster
    position="top-right"
    offset={{ top: showSettings ? 36 : 84, right: 24 }}
    duration={3200}
    visibleToasts={3}
    gap={10}
    closeButton
    closeButtonAriaLabel="关闭通知"
    theme={resolvedTheme}
  >
    {#snippet successIcon()}
      <Check size={14} strokeWidth={2.6} />
    {/snippet}
    {#snippet errorIcon()}
      <AlertCircle size={15} strokeWidth={2.2} />
    {/snippet}
    {#snippet warningIcon()}
      <AlertTriangle size={15} strokeWidth={2.2} />
    {/snippet}
    {#snippet infoIcon()}
      <Info size={15} strokeWidth={2.2} />
    {/snippet}
  </Toaster>
</BitsTooltip.Provider>
