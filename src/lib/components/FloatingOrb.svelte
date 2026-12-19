<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { api } from '../api';
  import { formatSpeed } from '../format';
  import type { GlobalSnapshot } from '../types';
  import { ArrowDownToLine, X } from 'lucide-svelte';
  import { Badge, Button } from './ui';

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

  onMount(() => {
    let unlisten: (() => void) | null = null;
    (async () => {
      try {
        snapshot = await api.getSnapshot();
      } catch {
        // ignore initial fetch error
      }
      unlisten = await api.listenSnapshot((s) => {
        snapshot = s;
      });
    })();
    return () => {
      if (unlisten) unlisten();
    };
  });

  async function startDrag() {
    try {
      await getCurrentWindow().startDragging();
    } catch {
      // ignore
    }
  }

  async function openMain() {
    try {
      await api.showMainWindow();
    } catch {
      // ignore
    }
  }

  async function hideOrb(e: MouseEvent) {
    e.stopPropagation();
    try {
      await api.toggleFloatingOrb(false);
    } catch {
      // ignore
    }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="w-screen h-screen flex items-center justify-center bg-transparent select-none overflow-hidden"
  onmousedown={startDrag}
  ondblclick={openMain}
>
  <div
    class="w-[154px] h-[38px] px-2.5 rounded-full bg-white/95 border border-[#eaecf0] text-[#111827] shadow-[0_6px_20px_-4px_rgba(15,23,42,0.18)] flex items-center justify-between gap-2 cursor-move backdrop-blur-md"
    title="拖拽移动，双击打开 Veloce 主窗口"
  >
    <div class="flex items-center gap-1.5 min-w-0">
      <div
        class="w-5 h-5 rounded-full flex items-center justify-center shrink-0 {snapshot.activeCount > 0
          ? 'bg-blue-500/15 text-blue-500'
          : 'bg-slate-100 text-slate-500'}"
      >
        <ArrowDownToLine size={11} />
      </div>
      <span class="text-[11.5px] font-medium tabular-nums truncate">
        {#if snapshot.activeCount > 0 || snapshot.totalDownloadBps > 0}
          {formatSpeed(snapshot.totalDownloadBps)}
        {:else}
          Veloce
        {/if}
      </span>
    </div>

    <div class="flex items-center gap-1 shrink-0">
      {#if snapshot.activeCount > 0}
        <Badge variant="primary" size="xs" class="px-1">
          {snapshot.activeCount}
        </Badge>
      {/if}
      <Button
        variant="ghost"
        size="icon-xs"
        onmousedown={(e) => e.stopPropagation()}
        onclick={hideOrb}
        class="w-4 h-4 rounded-full text-slate-400 hover:text-slate-700 hover:bg-slate-100"
        ariaLabel="关闭悬浮球"
      >
        <X size={10} />
      </Button>
    </div>
  </div>
</div>
