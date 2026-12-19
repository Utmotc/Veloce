<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { api, createDefaultPreferences } from '../api';
  import type { FloatingOrbConfig, GlobalSnapshot } from '../types';

  let snapshot = $state<GlobalSnapshot>({
    tasks: [],
    totalDownloadBps: 0,
    speedHistoryBps: [],
    activeCount: 0,
    queuedCount: 0,
    completedCount: 0,
    failedCount: 0,
    pausedCount: 0,
    effectiveGlobalLimitBps: 0,
    activeScheduleName: null,
  });

  let orbCfg = $state<FloatingOrbConfig>(createDefaultPreferences().floatingOrb);
  let themePref = $state<string>('light');
  const systemTheme = window.matchMedia('(prefers-color-scheme: dark)');
  let systemDark = $state(systemTheme.matches);
  const isDark = $derived(themePref === 'dark' || (themePref === 'system' && systemDark));

  const hasLiveTasks = $derived(snapshot.activeCount + snapshot.queuedCount + snapshot.pausedCount > 0);
  const activeTaskCount = $derived(snapshot.activeCount + snapshot.queuedCount);

  const overallProgress = $derived.by(() => {
    const activeList = snapshot.tasks.filter((t) =>
      ['running', 'queued', 'probing', 'merging', 'paused'].includes(t.status)
    );
    if (activeList.length === 0) return 0;
    let total = 0;
    let done = 0;
    for (const t of activeList) {
      if (t.totalBytes && t.totalBytes > 0) {
        total += t.totalBytes;
        done += Math.min(t.downloadedBytes, t.totalBytes);
      }
    }
    if (total <= 0) return 0;
    return Math.max(0, Math.min(100, Math.round((done / total) * 100)));
  });

  const displayText = $derived(hasLiveTasks ? `${overallProgress}%` : '无任务');

  let lastDownAt = 0;
  let lastDownX = 0;
  let lastDownY = 0;
  let lastOpenAt = 0;
  let dragStart: { x: number; y: number } | null = null;

  onMount(() => {
    document.documentElement.classList.add('floating-orb-window');
    const syncSystemTheme = () => {
      systemDark = systemTheme.matches;
    };
    systemTheme.addEventListener('change', syncSystemTheme);

    const handleMouseMove = (e: MouseEvent) => {
      if (!dragStart) return;
      if ((e.buttons & 1) !== 1) {
        dragStart = null;
        return;
      }
      if (Math.hypot(e.screenX - dragStart.x, e.screenY - dragStart.y) >= 4) {
        dragStart = null;
        lastDownAt = 0;
        void getCurrentWindow()
          .startDragging()
          .catch(() => {});
      }
    };
    const clearDrag = () => {
      dragStart = null;
    };
    window.addEventListener('mousemove', handleMouseMove);
    window.addEventListener('mouseup', clearDrag);
    window.addEventListener('blur', clearDrag);

    let unlistenSnap: (() => void) | null = null;
    let unlistenPrefs: (() => void) | null = null;

    (async () => {
      try {
        const [snap, prefs] = await Promise.all([api.getSnapshot(), api.getPreferences()]);
        snapshot = snap;
        orbCfg = prefs.floatingOrb;
        themePref = prefs.theme;
      } catch {
        // ignore initial fetch error
      }
      unlistenSnap = await api.listenSnapshot((s) => {
        snapshot = s;
      });
      unlistenPrefs = await api.listenPreferencesUpdated((p) => {
        orbCfg = p.floatingOrb;
        themePref = p.theme;
      });
    })();

    return () => {
      systemTheme.removeEventListener('change', syncSystemTheme);
      window.removeEventListener('mousemove', handleMouseMove);
      window.removeEventListener('mouseup', clearDrag);
      window.removeEventListener('blur', clearDrag);
      if (unlistenSnap) unlistenSnap();
      if (unlistenPrefs) unlistenPrefs();
    };
  });

  function handleMouseDown(e: MouseEvent) {
    if (e.button !== 0) return;
    const now = Date.now();
    if (
      now - lastDownAt <= 340 &&
      Math.hypot(e.screenX - lastDownX, e.screenY - lastDownY) <= 8
    ) {
      lastDownAt = 0;
      dragStart = null;
      void openMain();
      return;
    }
    lastDownAt = now;
    lastDownX = e.screenX;
    lastDownY = e.screenY;
    dragStart = { x: e.screenX, y: e.screenY };
  }

  async function openMain() {
    const now = Date.now();
    if (now - lastOpenAt < 300) return;
    lastOpenAt = now;
    try {
      await api.showMainWindow();
    } catch {
      // ignore
    }
  }

  async function openContextMenu(e: MouseEvent) {
    e.preventDefault();
    e.stopPropagation();
    try {
      await api.showFloatingOrbContextMenu();
    } catch {
      // ignore
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="w-screen h-screen flex items-center justify-center bg-transparent select-none overflow-hidden"
  style="opacity: {Math.max(0.5, Math.min(1, orbCfg.opacity / 100))};"
>
  {#if orbCfg.style === 'circle'}
    <!-- Style 2: Xunlei-style circular fishbowl with animated dual-layer water wave -->
    <div
      onmousedown={handleMouseDown}
      ondblclick={openMain}
      oncontextmenu={openContextMenu}
      class="relative w-[70px] h-[70px] rounded-full overflow-hidden border cursor-default flex items-center justify-center {isDark
        ? 'bg-[#121622]/90 border-white/18 text-white shadow-[0_4px_14px_rgba(0,0,0,0.34),0_1px_4px_rgba(0,0,0,0.2)]'
        : 'bg-white/92 border-slate-900/12 text-slate-900 shadow-[0_4px_12px_rgba(15,23,42,0.16),0_1px_3px_rgba(15,23,42,0.08)]'}"
      title="拖拽移动 · 双击打开 Veloce · 右键打开菜单"
    >
      <!-- Water body rising from bottom based on overallProgress -->
      <div
        class="orb-water-level absolute inset-x-0 bottom-0 transition-[height] duration-500 ease-out"
        style="height: {hasLiveTasks ? Math.max(12, overallProgress) : 14}%;"
      >
        <svg
          class="orb-wave orb-wave-back absolute -top-[10px] left-0 w-[200%] h-[14px]"
          viewBox="0 0 240 24"
          preserveAspectRatio="none"
        >
          <path
            d="M0 12 Q30 0 60 12 T120 12 T180 12 T240 12 V24 H0 Z"
            fill={hasLiveTasks ? 'rgba(56, 189, 248, 0.55)' : 'rgba(148, 163, 184, 0.35)'}
          />
        </svg>
        <svg
          class="orb-wave orb-wave-front absolute -top-[8px] left-0 w-[200%] h-[14px]"
          viewBox="0 0 240 24"
          preserveAspectRatio="none"
        >
          <path
            d="M0 12 Q30 22 60 12 T120 12 T180 12 T240 12 V24 H0 Z"
            fill={hasLiveTasks ? 'rgba(37, 99, 235, 0.78)' : 'rgba(148, 163, 184, 0.45)'}
          />
        </svg>
        <div
          class="w-full h-full {hasLiveTasks
            ? 'bg-gradient-to-t from-[#1d4ed8]/90 via-[#2563eb]/82 to-[#38bdf8]/78'
            : 'bg-slate-400/35'}"
        ></div>
      </div>

      <!-- Glass specular highlight -->
      <div class="pointer-events-none absolute top-1.5 left-3 right-3 h-4 rounded-full bg-gradient-to-b from-white/55 to-transparent"></div>

      <!-- Percentage or idle text -->
      <span
        class="relative z-10 text-[13px] font-bold tabular-nums leading-none drop-shadow-[0_1px_2px_rgba(0,0,0,0.28)] {hasLiveTasks &&
        overallProgress >= 50
          ? 'text-white'
          : isDark
            ? 'text-white'
            : 'text-slate-800'}"
      >
        {displayText}
      </span>
    </div>
  {:else}
    <!-- Style 1: Baidu Netdisk-style square-ish horizontal bar with left-to-right progress fill & NO buttons -->
    <div
      onmousedown={handleMouseDown}
      ondblclick={openMain}
      oncontextmenu={openContextMenu}
      class="relative w-[156px] h-[34px] rounded-[10px] overflow-hidden border flex items-center justify-center cursor-default backdrop-blur-md {isDark
        ? 'bg-[#171b26]/92 border-white/14 text-white shadow-[0_4px_14px_rgba(0,0,0,0.34),0_1px_4px_rgba(0,0,0,0.2)]'
        : 'bg-white/94 border-slate-900/12 text-slate-900 shadow-[0_4px_12px_rgba(15,23,42,0.16),0_1px_3px_rgba(15,23,42,0.08)]'}"
      title="拖拽移动 · 双击打开 Veloce · 右键打开菜单"
    >
      <!-- Left-to-right progress fill with subtle animated shimmer -->
      <div
        class="orb-bar-fill absolute inset-y-0 left-0 transition-[width] duration-500 ease-out overflow-hidden {hasLiveTasks
          ? 'bg-gradient-to-r from-[#2563eb] via-[#3b82f6] to-[#38bdf8]'
          : 'bg-transparent'}"
        style="width: {hasLiveTasks ? overallProgress : 0}%;"
      >
        {#if activeTaskCount > 0}
          <div class="orb-bar-sheen absolute inset-0"></div>
        {/if}
      </div>

      <span
        class="relative z-10 text-[12.5px] font-bold tabular-nums leading-none tracking-[0.01em] {hasLiveTasks &&
        overallProgress >= 52
          ? 'text-white drop-shadow-[0_1px_2px_rgba(0,0,0,0.2)]'
          : isDark
            ? 'text-white'
            : 'text-slate-900'}"
      >
        {displayText}
      </span>
    </div>
  {/if}
</div>

<style>
  @keyframes orbWaveScroll {
    0% {
      transform: translateX(0);
    }
    100% {
      transform: translateX(-50%);
    }
  }
  .orb-wave-front {
    animation: orbWaveScroll 2.8s linear infinite;
  }
  .orb-wave-back {
    animation: orbWaveScroll 4.6s linear infinite reverse;
  }
  @keyframes orbBarSheen {
    0% {
      transform: translateX(-120%);
    }
    100% {
      transform: translateX(180%);
    }
  }
  .orb-bar-sheen {
    width: 60%;
    background: linear-gradient(
      90deg,
      transparent 0%,
      rgba(255, 255, 255, 0.35) 50%,
      transparent 100%
    );
    animation: orbBarSheen 1.9s ease-in-out infinite;
  }
</style>
