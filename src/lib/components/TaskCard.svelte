<script lang="ts">
  import { api } from '../api';
  import type { TaskView } from '../types';
  import {
    calcProgress,
    detectFileKind,
    formatBytes,
    formatEtaZh,
    formatRelativeDate,
  } from '../format';
  import { ContextMenu, DropdownMenu } from 'bits-ui';
  import { Button, Badge, Progress, Tooltip, SpeedNumber } from './ui';
  import {
    Play,
    Pause,
    RotateCcw,
    Folder,
    Trash2,
    Square,
    ExternalLink,
    Check,
    AppWindow,
    Package,
    Disc3,
    Film,
    Music2,
    Image,
    FolderArchive,
    FileText,
    FileCode2,
    File,
    AlertTriangle,
    Magnet,
    Copy,
    Info,
    Globe,
    MoreVertical,
    ArrowDown,
    Clock,
  } from 'lucide-svelte';

  interface Props {
    task: TaskView;
    selected: boolean;
    historyMode?: boolean;
    onSelect: (id: string) => void;
    onPause: (id: string) => void;
    onResume: (id: string) => void;
    onRetry: (id: string) => void;
    onReveal: (task: TaskView) => void;
    onOpenFile: (task: TaskView) => void;
    onDelete: (task: TaskView, deleteFiles?: boolean) => void;
    onNotify?: (msg: string, isError?: boolean) => void;
  }

  let {
    task,
    selected,
    historyMode = false,
    onSelect,
    onPause,
    onResume,
    onRetry,
    onReveal,
    onOpenFile,
    onDelete,
    onNotify,
  }: Props = $props();

  const progress = $derived(calcProgress(task.downloadedBytes, task.totalBytes));
  const kind = $derived(detectFileKind(task.filename));
  const lowerName = $derived(task.filename.toLowerCase());
  const isRunning = $derived(
    task.status === 'running' || task.status === 'probing' || task.status === 'merging'
  );
  const isQueued = $derived(task.status === 'queued');
  const isPaused = $derived(task.status === 'paused');
  const isFailed = $derived(task.status === 'failed');
  const isCompleted = $derived(task.status === 'completed');
  const isLiveRecording = $derived(
    isRunning &&
      (task.liveDurationSeconds ?? 0) > 0 &&
      (task.protocol === 'hls' || task.protocol === 'dash')
  );
  const isIso = $derived(lowerName.endsWith('.iso') || lowerName.endsWith('.img'));
  const isMsi = $derived(lowerName.endsWith('.msi') || lowerName.endsWith('.pkg') || lowerName.endsWith('.dmg'));
  const isMedia = $derived(kind === 'video' || kind === 'audio');

  const fileExtLabel = $derived.by(() => {
    if (task.protocol === 'bt') return 'BT';
    const dot = task.filename.lastIndexOf('.');
    if (dot > 0 && dot < task.filename.length - 1) {
      const ext = task.filename.slice(dot + 1).toUpperCase();
      if (ext.length <= 4) return ext;
    }
    return '';
  });

  const IconComponent = $derived.by(() => {
    if (task.protocol === 'bt') return Magnet;
    if (isIso) return Disc3;
    if (isMsi) return Package;
    switch (kind) {
      case 'video':
        return Film;
      case 'audio':
        return Music2;
      case 'image':
        return Image;
      case 'archive':
        return FolderArchive;
      case 'doc':
        return FileText;
      case 'app':
        return AppWindow;
      case 'code':
        return FileCode2;
      default:
        return File;
    }
  });

  const iconTintClass = $derived.by(() => {
    if (isFailed)
      return 'bg-gradient-to-br from-red-50 to-rose-100/70 dark:from-red-500/20 dark:to-rose-500/10 text-red-500 border-red-200/70 dark:border-red-500/20';
    if (task.protocol === 'bt')
      return 'bg-gradient-to-br from-teal-50 to-emerald-100/70 dark:from-teal-500/20 dark:to-emerald-500/10 text-[#0d9488] dark:text-teal-400 border-teal-200/70 dark:border-teal-500/20';
    if (isIso)
      return 'bg-gradient-to-br from-emerald-50 to-green-100/70 dark:from-emerald-500/20 dark:to-green-500/10 text-[#059669] dark:text-emerald-400 border-emerald-200/70 dark:border-emerald-500/20';
    if (isMsi)
      return 'bg-gradient-to-br from-indigo-50 to-blue-100/70 dark:from-indigo-500/20 dark:to-blue-500/10 text-[#4f46e5] dark:text-indigo-400 border-indigo-200/70 dark:border-indigo-500/20';
    switch (kind) {
      case 'video':
        return 'bg-gradient-to-br from-purple-50 to-violet-100/70 dark:from-purple-500/20 dark:to-violet-500/10 text-[#7c3aed] dark:text-purple-400 border-purple-200/70 dark:border-purple-500/20';
      case 'audio':
        return 'bg-gradient-to-br from-pink-50 to-rose-100/70 dark:from-pink-500/20 dark:to-rose-500/10 text-[#db2777] dark:text-pink-400 border-pink-200/70 dark:border-pink-500/20';
      case 'image':
        return 'bg-gradient-to-br from-sky-50 to-cyan-100/70 dark:from-sky-500/20 dark:to-cyan-500/10 text-[#0284c7] dark:text-sky-400 border-sky-200/70 dark:border-sky-500/20';
      case 'archive':
        return 'bg-gradient-to-br from-amber-50 to-orange-100/70 dark:from-amber-500/20 dark:to-orange-500/10 text-[#ea580c] dark:text-amber-400 border-amber-200/70 dark:border-amber-500/20';
      case 'app':
        return 'bg-gradient-to-br from-slate-100 to-zinc-200/70 dark:from-white/12 dark:to-white/6 text-[#18181b] dark:text-slate-200 border-slate-200/90 dark:border-white/12';
      case 'doc':
        return 'bg-gradient-to-br from-slate-50 to-slate-100 dark:from-white/10 dark:to-white/5 text-[#475569] dark:text-slate-300 border-slate-200/80 dark:border-white/10';
      case 'code':
        return 'bg-gradient-to-br from-cyan-50 to-sky-100/70 dark:from-cyan-500/20 dark:to-sky-500/10 text-[#0891b2] dark:text-cyan-400 border-cyan-200/70 dark:border-cyan-500/20';
      default:
        return 'bg-gradient-to-br from-slate-50 to-slate-100 dark:from-white/10 dark:to-white/5 text-[#4b5563] dark:text-slate-300 border-slate-200/80 dark:border-white/10';
    }
  });

  const protoTag = $derived(task.protocol.toUpperCase());

  async function copyUrl() {
    try {
      await api.ignoreClipboardUrl(task.url);
      await navigator.clipboard.writeText(task.url);
      onNotify?.('已复制下载链接');
    } catch {
      onNotify?.('复制链接失败', true);
    }
  }
</script>

<ContextMenu.Root>
  <ContextMenu.Trigger class="block w-full text-left">
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      onclick={() => onSelect(task.id)}
      ondblclick={() => {
        if (isCompleted) onOpenFile(task);
      }}
      style="padding: {isRunning ? 'var(--card-py-active)' : 'var(--card-py)'} var(--card-px);"
      class="veloce-card-surface group rounded-[18px] cursor-pointer transition-all duration-150 border {isFailed
        ? 'bg-[var(--danger-soft)] border-[var(--danger-border)]'
        : selected
          ? 'bg-[var(--bg-surface-hover)] border-[var(--accent-border)] shadow-[var(--shadow-card-hover)]'
          : 'bg-[var(--bg-surface)] border-[var(--border-subtle)] hover:border-[var(--border-strong)] shadow-[var(--shadow-card)] hover:shadow-[var(--shadow-card-hover)]'}"
    >
      <div class="flex items-start gap-4">
        <!-- Left Column: Unified 44x44 Icon Tile + Percentage Directly Below when Downloading -->
        <div class="w-[44px] shrink-0 flex flex-col items-center">
          <div
            class="relative w-[44px] h-[44px] rounded-[14px] shrink-0 flex items-center justify-center border shadow-[inset_0_1px_0_rgba(255,255,255,0.75)] dark:shadow-none {iconTintClass}"
          >
            {#if isFailed}
              <AlertTriangle size={20} strokeWidth={1.9} />
            {:else}
              <IconComponent size={20} strokeWidth={1.85} />
            {/if}
            {#if fileExtLabel && !isFailed}
              <span
                class="absolute -bottom-1 -right-1 h-[15px] px-1 rounded-[5px] inline-flex items-center justify-center bg-white dark:bg-[#1b1e28] border border-black/10 dark:border-white/15 text-[8.5px] font-bold tracking-[0.03em] text-[var(--text-primary)] leading-none shadow-[0_1px_2px_rgba(15,23,42,0.08)]"
              >
                {fileExtLabel}
              </span>
            {/if}
          </div>

          {#if isRunning}
            <div class="mt-3.5 leading-none tabular-nums flex items-center justify-center">
              {#if task.totalBytes}
                <SpeedNumber
                  percent={progress}
                  mode="percent"
                  class="text-[12.5px] font-bold text-[var(--text-primary)] leading-none"
                />
              {:else}
                <span class="text-[11px] font-semibold text-[var(--text-secondary)] leading-none">进行中</span>
              {/if}
            </div>
          {/if}
        </div>

        <!-- Center Content + Structured Telemetry -->
        <div class="flex-1 min-w-0">
          <!-- Row 1: Title + Size/Status + Action Controls -->
          <div class="flex items-center justify-between gap-4">
            <div class="min-w-0 flex-1">
              <div class="flex items-center gap-2 min-w-0">
                <span
                  class="text-[14.5px] font-semibold tracking-[-0.01em] text-[var(--text-primary)] truncate leading-snug"
                  title={task.filename}
                >
                  {task.filename}
                </span>
                {#if task.protocol !== 'http'}
                  <Badge variant="secondary" size="xs" class="h-[18px] px-1.5 text-[10px]">
                    {protoTag}
                  </Badge>
                {/if}
              </div>

              <!-- Secondary Line: Clean, Calm Metadata (Size / Status) -->
              <div
                class="mt-0.5 text-[12px] tabular-nums truncate flex items-center gap-1.5 {isFailed
                  ? 'text-[var(--danger)]'
                  : 'text-[var(--text-secondary)]'}"
              >
                <Globe size={12} strokeWidth={1.8} class="shrink-0 text-[var(--text-muted)]" />
                {#if isFailed}
                  <span class="truncate">{task.errorMessage ?? '下载失败，请检查链接或重试'}</span>
                {:else if isCompleted}
                  <span>已完成 · {formatBytes(task.totalBytes ?? task.downloadedBytes)} · {formatRelativeDate(task.completedAt ?? task.updatedAt)}</span>
                {:else if isQueued}
                  <span>{protoTag} · 排队等待中 · {task.totalBytes ? `共 ${formatBytes(task.totalBytes)}` : '准备调度'}</span>
                {:else if isPaused}
                  <span>已暂停 · {formatBytes(task.downloadedBytes)}{task.totalBytes ? ` / ${formatBytes(task.totalBytes)}` : ''} · {formatRelativeDate(task.updatedAt)}</span>
                {:else if isLiveRecording && task.liveDurationSeconds}
                  {@const mm = Math.floor(task.liveDurationSeconds / 60)}
                  {@const ss = String(Math.floor(task.liveDurationSeconds % 60)).padStart(2, '0')}
                  <span>LIVE 直播录制中 · 已录 {mm}:{ss} · {formatBytes(task.downloadedBytes)}</span>
                {:else if task.status === 'merging'}
                  <span>{protoTag} · 正在校验并落盘 · {formatBytes(task.downloadedBytes)}</span>
                {:else if task.status === 'probing'}
                  <span>{protoTag} · 正在探测资源元数据...</span>
                {:else}
                  <span>{protoTag}</span>
                  <span>·</span>
                  <span>
                    {formatBytes(task.downloadedBytes)}{task.totalBytes ? ` / ${formatBytes(task.totalBytes)}` : ''}
                  </span>
                  {#if task.btStats}
                    <span>· Peer {task.btStats.peersConnected}/{task.btStats.peersSeen}</span>
                  {/if}
                {/if}
              </div>
            </div>

            <!-- Right Circular / Pill Controls Cluster -->
            <div
              class="flex items-center shrink-0 gap-2"
              onclick={(e) => e.stopPropagation()}
            >
              {#if isRunning}
                {#if isLiveRecording}
                  <Tooltip text="结束直播录制并保存">
                    <Button
                      variant="destructive-outline"
                      size="xs"
                      onclick={() => api.finishLiveRecording(task.id).catch(() => {})}
                    >
                      <Square size={10} fill="currentColor" />
                      <span>结束保存</span>
                    </Button>
                  </Tooltip>
                {:else}
                  <Tooltip text="暂停">
                    <Button
                      variant="outline"
                      size="icon-sm"
                      onclick={() => onPause(task.id)}
                      ariaLabel="暂停"
                    >
                      <Pause size={12.5} fill="currentColor" />
                    </Button>
                  </Tooltip>
                {/if}
                <Tooltip text="停止并移除">
                  <Button
                    variant="outline"
                    size="icon-sm"
                    onclick={() => onDelete(task, false)}
                    class="hover:text-[var(--danger)] hover:border-[var(--danger-border)]"
                    ariaLabel="停止并移除"
                  >
                    <Square size={10} fill="currentColor" />
                  </Button>
                </Tooltip>
                <Tooltip text="打开下载目录">
                  <Button
                    variant="outline"
                    size="icon-sm"
                    onclick={() => onReveal(task)}
                    ariaLabel="打开下载目录"
                  >
                    <Folder size={13.5} />
                  </Button>
                </Tooltip>
              {:else if isQueued}
                <Tooltip text="暂停">
                  <Button
                    variant="outline"
                    size="icon-sm"
                    onclick={() => onPause(task.id)}
                    ariaLabel="暂停"
                  >
                    <Pause size={12.5} fill="currentColor" />
                  </Button>
                </Tooltip>
                <Tooltip text="移除任务">
                  <Button
                    variant="outline"
                    size="icon-sm"
                    onclick={() => onDelete(task, false)}
                    class="hover:text-[var(--danger)] hover:border-[var(--danger-border)]"
                    ariaLabel="移除任务"
                  >
                    <Trash2 size={13} />
                  </Button>
                </Tooltip>
              {:else if isFailed}
                <Button
                  variant="destructive"
                  size="xs"
                  onclick={() => onRetry(task.id)}
                >
                  <RotateCcw size={12} />
                  <span>重试</span>
                </Button>
                <Tooltip text="删除任务">
                  <Button
                    variant="outline"
                    size="icon-sm"
                    onclick={() => onDelete(task, false)}
                    class="hover:text-[var(--danger)] hover:border-[var(--danger-border)]"
                    ariaLabel="删除任务"
                  >
                    <Trash2 size={13} />
                  </Button>
                </Tooltip>
              {:else if isPaused}
                <Tooltip text="继续下载">
                  <Button
                    variant="outline"
                    size="icon-sm"
                    onclick={() => onResume(task.id)}
                    ariaLabel="继续下载"
                  >
                    <Play size={12.5} fill="currentColor" class="ml-0.5" />
                  </Button>
                </Tooltip>
                <Button
                  variant="outline"
                  size="xs"
                  onclick={() => onReveal(task)}
                  class="h-8 px-4 text-[12.5px]"
                >
                  打开
                </Button>
              {:else if isCompleted}
                {#if historyMode}
                  <span
                    class="w-[22px] h-[22px] rounded-full shrink-0 inline-flex items-center justify-center bg-[var(--accent)] text-[var(--accent-fg)]"
                    title={task.checksumSha256 ? `已完成 · SHA-256: ${task.checksumSha256}` : '已完成'}
                  >
                    <Check size={12.5} strokeWidth={3} />
                  </span>
                  <Button
                    variant="outline"
                    size="xs"
                    onclick={() => onOpenFile(task)}
                    class="h-8 px-4 text-[12.5px]"
                  >
                    打开
                  </Button>
                {:else}
                  <Tooltip text={isMedia ? '播放文件' : '打开文件'}>
                    <Button
                      variant="outline"
                      size="icon-sm"
                      onclick={() => onOpenFile(task)}
                      ariaLabel="打开文件"
                    >
                      {#if isMedia}
                        <Play size={12.5} fill="currentColor" class="ml-0.5" />
                      {:else}
                        <ExternalLink size={13} />
                      {/if}
                    </Button>
                  </Tooltip>
                  <Tooltip text="在文件夹中定位">
                    <Button
                      variant="outline"
                      size="icon-sm"
                      onclick={() => onReveal(task)}
                      ariaLabel="在文件夹中定位"
                    >
                      <Folder size={13.5} />
                    </Button>
                  </Tooltip>
                {/if}
              {/if}

              <!-- ⋮ Three-Dot Action Menu (bits-ui DropdownMenu) on ALL cards -->
              <DropdownMenu.Root>
                <DropdownMenu.Trigger
                  class="w-7 h-8 rounded-full inline-flex items-center justify-center text-[var(--text-secondary)] hover:text-[var(--text-primary)] hover:bg-[var(--bg-nav-active)] transition-colors cursor-pointer outline-none"
                  aria-label="更多操作"
                >
                  <MoreVertical size={15} />
                </DropdownMenu.Trigger>
                <DropdownMenu.Portal>
                  <DropdownMenu.Content
                    sideOffset={8}
                    align="end"
                    class="bits-popover-content z-[85] min-w-[200px] rounded-[18px] border border-[var(--border-strong)] bg-[var(--bg-elevated)] backdrop-blur-xl p-2 shadow-[0_18px_44px_-10px_rgba(15,23,42,0.22)] text-[12.5px] text-[var(--text-primary)] space-y-1 outline-none"
                  >
                    {#if isRunning || isQueued}
                      <DropdownMenu.Item
                        onSelect={() => onPause(task.id)}
                        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
                      >
                        <Pause size={14} class="text-[var(--text-secondary)]" />
                        <span>暂停任务</span>
                      </DropdownMenu.Item>
                    {:else if isCompleted}
                      <DropdownMenu.Item
                        onSelect={() => onOpenFile(task)}
                        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
                      >
                        <ExternalLink size={14} class="text-[var(--text-secondary)]" />
                        <span>打开文件</span>
                      </DropdownMenu.Item>
                    {:else if isPaused}
                      <DropdownMenu.Item
                        onSelect={() => onResume(task.id)}
                        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
                      >
                        <Play size={14} class="text-[var(--accent)]" />
                        <span>继续下载</span>
                      </DropdownMenu.Item>
                    {:else if isFailed}
                      <DropdownMenu.Item
                        onSelect={() => onRetry(task.id)}
                        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
                      >
                        <RotateCcw size={14} class="text-[var(--accent)]" />
                        <span>重试下载</span>
                      </DropdownMenu.Item>
                    {/if}
                    <DropdownMenu.Item
                      onSelect={() => onReveal(task)}
                      class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
                    >
                      <Folder size={14} class="text-[var(--text-secondary)]" />
                      <span>在文件夹中定位</span>
                    </DropdownMenu.Item>
                    <DropdownMenu.Item
                      onSelect={() => onSelect(task.id)}
                      class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
                    >
                      <Info size={14} class="text-[var(--text-secondary)]" />
                      <span>查看任务详情</span>
                    </DropdownMenu.Item>
                    <DropdownMenu.Item
                      onSelect={copyUrl}
                      class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
                    >
                      <Copy size={14} class="text-[var(--text-secondary)]" />
                      <span>复制下载链接</span>
                    </DropdownMenu.Item>
                    <DropdownMenu.Separator class="my-1.5 h-px bg-[var(--border-subtle)]" />
                    <DropdownMenu.Item
                      onSelect={() => onDelete(task, false)}
                      class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
                    >
                      <Trash2 size={14} class="text-[var(--text-secondary)]" />
                      <span>仅删除记录</span>
                    </DropdownMenu.Item>
                    {#if task.protocol !== 'bt'}
                      <DropdownMenu.Item
                        onSelect={() => onDelete(task, true)}
                        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors text-[var(--danger)] data-[highlighted]:bg-[var(--danger-soft)]"
                      >
                        <Trash2 size={14} />
                        <span>删除并移入回收站</span>
                      </DropdownMenu.Item>
                    {/if}
                  </DropdownMenu.Content>
                </DropdownMenu.Portal>
              </DropdownMenu.Root>
            </div>
          </div>

          <!-- Active Download Section: Uniform 7px Luminous Progress Bar + Lead ETA & Right Speed -->
          {#if isRunning}
            <div class="mt-3 space-y-2">
              <Progress
                value={progress}
                variant="mono"
                size="lg"
                glow={true}
                shimmer={true}
              />

              <!-- Structured Telemetry Footer: Left (Remaining ETA shifted forward) | Right (Bold Live Speed) -->
              <div class="flex items-center justify-between gap-4 tabular-nums">
                <div class="flex items-center gap-2 min-w-0">
                  {#if task.etaSeconds && task.etaSeconds > 0}
                    <span class="inline-flex items-center gap-1.5 text-[12px] text-[var(--text-secondary)]">
                      <Clock size={12} class="shrink-0 text-[var(--text-muted)]" />
                      <span>剩余 {formatEtaZh(task.etaSeconds)}</span>
                    </span>
                  {:else}
                    <span class="text-[12px] text-[var(--text-muted)]">正在高速传输…</span>
                  {/if}
                </div>

                <div class="inline-flex items-center justify-center gap-1.5 shrink-0 h-[24px] px-3 rounded-full bg-[var(--bg-pill)]/85 text-[var(--text-primary)] leading-none">
                  <ArrowDown size={11.5} strokeWidth={2.5} class="text-[#22c55e] shrink-0 block" />
                  <SpeedNumber
                    bps={task.speedBps}
                    mode="speed"
                    class="text-[12px] font-bold leading-none"
                  />
                </div>
              </div>
            </div>
          {/if}
        </div>
      </div>
    </div>
  </ContextMenu.Trigger>

  <!-- Right-Click Context Menu (bits-ui, generous padding & spacing) -->
  <ContextMenu.Portal>
    <ContextMenu.Content
      class="bits-popover-content z-[80] min-w-[200px] rounded-[18px] border border-[var(--border-strong)] bg-[var(--bg-elevated)] backdrop-blur-xl p-2 shadow-[0_18px_44px_-10px_rgba(15,23,42,0.22)] text-[12.5px] text-[var(--text-primary)] space-y-1 outline-none"
    >
      {#if isRunning || isQueued}
        <ContextMenu.Item
          onSelect={() => onPause(task.id)}
          class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
        >
          <Pause size={14} class="text-[var(--text-secondary)]" />
          <span>暂停任务</span>
        </ContextMenu.Item>
      {:else if isPaused}
        <ContextMenu.Item
          onSelect={() => onResume(task.id)}
          class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
        >
          <Play size={14} class="text-[var(--accent)]" />
          <span>继续下载</span>
        </ContextMenu.Item>
      {:else if isFailed}
        <ContextMenu.Item
          onSelect={() => onRetry(task.id)}
          class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
        >
          <RotateCcw size={14} class="text-[var(--accent)]" />
          <span>重试下载</span>
        </ContextMenu.Item>
      {:else if isCompleted}
        <ContextMenu.Item
          onSelect={() => onOpenFile(task)}
          class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
        >
          <ExternalLink size={14} class="text-[var(--text-secondary)]" />
          <span>打开文件</span>
        </ContextMenu.Item>
      {/if}

      <ContextMenu.Item
        onSelect={() => onReveal(task)}
        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
      >
        <Folder size={14} class="text-[var(--text-secondary)]" />
        <span>在文件夹中定位</span>
      </ContextMenu.Item>

      <ContextMenu.Item
        onSelect={() => onSelect(task.id)}
        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
      >
        <Info size={14} class="text-[var(--text-secondary)]" />
        <span>查看任务详情</span>
      </ContextMenu.Item>

      <ContextMenu.Item
        onSelect={copyUrl}
        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
      >
        <Copy size={14} class="text-[var(--text-secondary)]" />
        <span>复制下载链接</span>
      </ContextMenu.Item>

      <ContextMenu.Separator class="my-1.5 h-px bg-[var(--border-subtle)]" />

      <ContextMenu.Item
        onSelect={() => onDelete(task, false)}
        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors data-[highlighted]:bg-[var(--bg-nav-active)]"
      >
        <Trash2 size={14} class="text-[var(--text-secondary)]" />
        <span>仅删除记录</span>
      </ContextMenu.Item>

      {#if task.protocol !== 'bt'}
      <ContextMenu.Item
        onSelect={() => onDelete(task, true)}
        class="flex items-center gap-2.5 rounded-[10px] px-3 py-2.5 cursor-pointer outline-none transition-colors text-[var(--danger)] data-[highlighted]:bg-[var(--danger-soft)]"
      >
        <Trash2 size={14} />
        <span>删除并移入回收站</span>
      </ContextMenu.Item>
      {/if}
    </ContextMenu.Content>
  </ContextMenu.Portal>
</ContextMenu.Root>
