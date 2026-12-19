<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../api';
  import {
    calcProgress,
    formatBytes,
    formatEta,
    formatSpeed,
    formatTimestamp,
    statusLabel,
  } from '../format';
  import type { HashAlgorithm, HashVerifyResult, TaskView } from '../types';
  import { animateDrawerIn, animateDrawerOut } from '../motion';
  import { Button, Badge, Input, Select, Progress, Separator, CloseDotButton } from './ui';
  import {
    FolderOpen,
    ExternalLink,
    ShieldCheck,
    ShieldAlert,
    Edit3,
    Check,
    Copy,
    Loader2,
    Trash2,
    Pause,
    Play,
    RotateCcw,
    Square,
  } from 'lucide-svelte';

  interface Props {
    task: TaskView;
    onClose: () => void;
    onNotify: (msg: string, isError?: boolean) => void;
    onDelete: (task: TaskView, deleteFiles: boolean) => void;
  }

  let { task, onClose, onNotify, onDelete }: Props = $props();

  // Atomic Rename State
  let editingName = $state(false);
  let draftName = $state('');
  let renaming = $state(false);

  // Hash Verification State
  let hashAlgo = $state<HashAlgorithm>('sha256');
  let expectedHash = $state('');
  let hashing = $state(false);
  let hashResult = $state<HashVerifyResult | null>(null);

  // Per-task speed limit
  let limitKbps = $state(0);

  $effect(() => {
    // Reset local state when switching selected task
    const _id = task.id;
    editingName = false;
    draftName = task.filename;
    hashResult = null;
    expectedHash = '';
    limitKbps = Math.round(task.speedLimitBps / 1024);
  });

  const progress = $derived(calcProgress(task.downloadedBytes, task.totalBytes));
  const isCompleted = $derived(task.status === 'completed');
  const isArchiveFile = $derived(/\.(zip|7z|tar|tar\.gz|tgz)$/i.test(task.filename));
  let extracting = $state(false);

  async function handleExtractArchive() {
    extracting = true;
    try {
      const res = await api.extractTaskArchive(task.id);
      onNotify(`已解压 ${res.filesExtracted} 个文件到 ${res.outputDir}`);
    } catch (err) {
      onNotify(`解压失败：${err}`, true);
    } finally {
      extracting = false;
    }
  }
  const isLiveRecording = $derived(
    task.status === 'running' &&
      (task.liveDurationSeconds ?? 0) > 0 &&
      (task.protocol === 'hls' || task.protocol === 'dash')
  );

  async function saveRename() {
    if (!draftName.trim() || draftName.trim() === task.filename) {
      editingName = false;
      return;
    }
    renaming = true;
    try {
      await api.renameCompletedTask(task.id, draftName.trim());
      editingName = false;
      onNotify('已完成原子安全重命名');
    } catch (err) {
      onNotify(`重命名失败：${err}`, true);
    } finally {
      renaming = false;
    }
  }

  async function runHashVerify() {
    hashing = true;
    try {
      hashResult = await api.verifyTaskHash(task.id, hashAlgo, expectedHash.trim() || null);
      if (hashResult.matched === true) {
        onNotify('文件完整性校验通过，摘要完全一致');
      } else if (hashResult.matched === false) {
        onNotify('警告：计算摘要与预期值不一致！', true);
      }
    } catch (err) {
      onNotify(`校验失败：${err}`, true);
    } finally {
      hashing = false;
    }
  }

  async function applyTaskSpeedLimit() {
    try {
      await api.updateTaskSpeedLimit(task.id, Math.max(0, limitKbps) * 1024);
      onNotify(limitKbps > 0 ? `单任务限速已设为 ${limitKbps} KB/s` : '已取消单任务限速');
    } catch (err) {
      onNotify(`限速设置失败：${err}`, true);
    }
  }

  let drawerEl = $state<HTMLElement | null>(null);
  let closing = $state(false);

  onMount(() => {
    if (drawerEl) animateDrawerIn(drawerEl);
  });

  async function requestClose() {
    if (closing) return;
    closing = true;
    if (drawerEl) {
      await animateDrawerOut(drawerEl);
    }
    onClose();
  }

  async function copyText(text: string, label: string) {
    try {
      if (label.includes('链接') || text.startsWith('http://') || text.startsWith('https://') || text.startsWith('magnet:?')) {
        await api.ignoreClipboardUrl(text);
      }
      await navigator.clipboard.writeText(text);
      onNotify(`已复制${label}`);
    } catch {
      onNotify('复制失败', true);
    }
  }
</script>

<!-- Floating overlay card anchored from top-[68px] so top-right window controls stay completely unobstructed -->
<aside
  bind:this={drawerEl}
  class="veloce-drawer-card fixed top-[68px] right-4 bottom-4 z-[45] w-[392px] max-w-[calc(100vw-2rem)] rounded-[18px] flex flex-col border border-[var(--border-strong)] bg-[var(--bg-elevated)] shadow-[var(--shadow-drawer)] overflow-hidden"
>
  <!-- Drawer Header -->
  <div class="h-12 px-5 flex items-center justify-between border-b border-[var(--border-subtle)] shrink-0">
    <span class="text-[13px] font-semibold text-[var(--text-primary)]">任务详情</span>
    <CloseDotButton onclick={requestClose} ariaLabel="关闭详情" title="关闭详情" />
  </div>

  <!-- Body -->
  <div class="flex-1 overflow-y-auto veloce-scroll p-4 space-y-4">
    <!-- Filename & Inline Atomic Rename -->
    <div class="space-y-2">
      {#if editingName}
        <div class="flex items-center gap-1.5">
          <Input
            type="text"
            bind:value={draftName}
            onkeydown={(e) => {
              if (e.key === 'Enter') saveRename();
              if (e.key === 'Escape') editingName = false;
            }}
            class="flex-1 h-8 px-2.5 text-[12.5px]"
          />
          <Button
            variant="primary"
            size="icon"
            disabled={renaming}
            onclick={saveRename}
            title="确认重命名"
            ariaLabel="确认重命名"
          >
            {#if renaming}
              <Loader2 size={13} class="animate-spin" />
            {:else}
              <Check size={13} />
            {/if}
          </Button>
        </div>
      {:else}
        <div class="flex items-start justify-between gap-2">
          <h3 class="text-[13.5px] font-semibold text-[var(--text-primary)] break-all leading-snug">
            {task.filename}
          </h3>
          {#if isCompleted}
            <Button
              variant="ghost"
              size="icon-xs"
              onclick={() => {
                draftName = task.filename;
                editingName = true;
              }}
              title="安全原子重命名"
              ariaLabel="安全原子重命名"
            >
              <Edit3 size={13} />
            </Button>
          {/if}
        </div>
      {/if}

      <div class="flex items-center gap-2 text-[11.5px]">
        <Badge
          variant={task.status === 'completed'
            ? 'success'
            : task.status === 'failed'
              ? 'destructive'
              : task.status === 'running'
                ? 'soft'
                : 'default'}
          size="sm"
        >
          {statusLabel(task.status)}
        </Badge>
        <Badge variant="secondary" size="sm" class="uppercase">
          {task.protocol}
        </Badge>
        <span class="tabular-nums text-[var(--text-secondary)]">
          {formatBytes(task.downloadedBytes)}
          {#if task.totalBytes}
            / {formatBytes(task.totalBytes)}
          {/if}
        </span>
      </div>
    </div>

    <!-- Primary Controls -->
    <div class="flex items-center gap-2">
      {#if isLiveRecording}
        <Button
          variant="destructive"
          size="sm"
          onclick={async () => {
            try {
              await api.finishLiveRecording(task.id);
              onNotify('正在结束直播录制并封装保存…');
            } catch (err) {
              onNotify(`操作失败：${err}`, true);
            }
          }}
          class="flex-1"
        >
          <Square size={12} />
          <span>结束录制并保存</span>
        </Button>
      {:else if task.status === 'running' || task.status === 'queued' || task.status === 'probing'}
        <Button
          variant="outline"
          size="sm"
          onclick={() => api.pauseTask(task.id)}
          class="flex-1"
        >
          <Pause size={13} />
          <span>暂停</span>
        </Button>
      {:else if task.status === 'paused'}
        <Button
          variant="primary"
          size="sm"
          onclick={() => api.resumeTask(task.id)}
          class="flex-1"
        >
          <Play size={13} />
          <span>继续</span>
        </Button>
      {:else if task.status === 'failed'}
        <Button
          variant="primary"
          size="sm"
          onclick={() => api.retryTask(task.id)}
          class="flex-1"
        >
          <RotateCcw size={13} />
          <span>重试</span>
        </Button>
      {:else if isCompleted}
        <Button
          variant="primary"
          size="sm"
          onclick={() => api.openTaskFile(task.saveDir, task.filename)}
          class="flex-1"
        >
          <ExternalLink size={13} />
          <span>打开文件</span>
        </Button>
      {/if}

      <Button
        variant="outline"
        size="sm"
        onclick={() => api.revealInFolder(task.saveDir, isCompleted ? task.filename : null)}
      >
        <FolderOpen size={13} />
        <span>定位目录</span>
      </Button>
    </div>

    {#if task.errorMessage}
      <div class="rounded-xl p-3 bg-[var(--danger-soft)] border border-[var(--danger-border)] text-[12px] text-[var(--danger)] break-all">
        {task.errorMessage}
      </div>
    {/if}

    <!-- Multi-Segment Visualization Card -->
    {#if task.segments.length > 0 && task.totalBytes}
      <div class="rounded-xl p-3 bg-[var(--bg-surface)] border border-[var(--border-subtle)] shadow-[var(--shadow-xs)] space-y-2.5">
        <div class="flex items-center justify-between text-[11.5px]">
          <span class="font-medium text-[var(--text-primary)]">动态分片状态 ({task.segments.length})</span>
          <Badge variant="soft" size="xs">{progress.toFixed(1)}%</Badge>
        </div>

        <div class="grid grid-cols-2 gap-1.5">
          {#each task.segments as seg (seg.idx)}
            {@const segTotal = Math.max(1, seg.end - seg.start + 1)}
            {@const segDone = Math.min(segTotal, Math.max(0, seg.current - seg.start))}
            {@const segPct = (segDone / segTotal) * 100}
            <div class="rounded-lg p-1.5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-1.5">
              <div class="flex items-center justify-between text-[10px] tabular-nums text-[var(--text-muted)]">
                <span>#{seg.idx + 1}</span>
                <span class={seg.state === 'done' ? 'text-[var(--success)] font-medium' : 'text-[var(--text-secondary)]'}>
                  {segPct.toFixed(0)}%
                </span>
              </div>
              <Progress
                value={segPct}
                size="sm"
                variant={seg.state === 'done' ? 'success' : 'default'}
                class="h-1.5"
              />
            </div>
          {/each}
        </div>
      </div>
    {/if}

    <!-- Metadata Details -->
    <div class="rounded-xl p-3 bg-[var(--bg-surface)] border border-[var(--border-subtle)] shadow-[var(--shadow-xs)] space-y-2 text-[11.5px]">
      <div class="text-[11px] font-medium uppercase tracking-wider text-[var(--text-muted)]">
        传输信息
      </div>
      <Separator />
      <div class="grid grid-cols-[72px_1fr] gap-y-1.5 gap-x-2">
        <span class="text-[var(--text-muted)]">实时速率</span>
        <span class="tabular-nums text-[var(--text-primary)]">
          {formatSpeed(task.speedBps)} {task.etaSeconds ? `· 剩余 ${formatEta(task.etaSeconds)}` : ''}
        </span>

        <span class="text-[var(--text-muted)]">活跃线程</span>
        <span class="tabular-nums text-[var(--text-primary)]">
          {task.activeConnections} / {task.maxConnections}
        </span>

        <span class="text-[var(--text-muted)]">协议</span>
        <span class="uppercase text-[var(--text-primary)]">{task.protocol}</span>

        {#if task.btStats}
          <span class="text-[var(--text-muted)]">BT 统计</span>
          <span class="tabular-nums text-[var(--text-primary)]">
            Peer {task.btStats.peersConnected}/{task.btStats.peersSeen} · ↑ {formatSpeed(task.btStats.uploadBps)} · 分享率 {task.btStats.seedRatio.toFixed(2)}
          </span>
        {/if}

        {#if task.liveDurationSeconds && task.liveDurationSeconds > 0}
          <span class="text-[var(--text-muted)]">已录制</span>
          <span class="tabular-nums text-[var(--danger)] font-medium">
            {Math.floor(task.liveDurationSeconds / 60)}:{String(Math.floor(task.liveDurationSeconds % 60)).padStart(2, '0')}
          </span>
        {/if}

        <span class="text-[var(--text-muted)]">断点续传</span>
        <span class="text-[var(--text-primary)]">{task.resumable ? '支持 (Range 206)' : '单流'}</span>

        <span class="text-[var(--text-muted)]">创建时间</span>
        <span class="tabular-nums text-[var(--text-secondary)]">{formatTimestamp(task.createdAt)}</span>

        <span class="text-[var(--text-muted)]">保存目录</span>
        <span class="text-[var(--text-secondary)] break-all">{task.saveDir}</span>

        <span class="text-[var(--text-muted)]">原始链接</span>
        <div class="flex items-start gap-1 min-w-0">
          <span class="text-[var(--text-secondary)] break-all line-clamp-2 flex-1">{task.url}</span>
          <Button
            variant="ghost"
            size="icon-xs"
            onclick={() => copyText(task.url, '下载链接')}
            class="w-6 h-6 text-[var(--text-muted)]"
            title="复制链接"
            ariaLabel="复制链接"
          >
            <Copy size={11.5} />
          </Button>
        </div>
      </div>
    </div>

    <!-- Per-Task Speed Limit (for non-completed tasks) -->
    {#if !isCompleted}
      <div class="rounded-xl p-3 bg-[var(--bg-surface)] border border-[var(--border-subtle)] shadow-[var(--shadow-xs)] space-y-2">
        <div class="text-[11.5px] font-medium text-[var(--text-primary)]">单任务独立限速</div>
        <div class="flex items-center gap-2">
          <Input
            type="number"
            min="0"
            step="128"
            bind:value={limitKbps}
            class="flex-1 h-8 px-2.5 text-[12px] tabular-nums"
          />
          <span class="text-[11.5px] text-[var(--text-muted)]">KB/s</span>
          <Button
            variant="outline"
            size="sm"
            onclick={applyTaskSpeedLimit}
          >
            应用
          </Button>
        </div>
      </div>
    {/if}

    <!-- Hash Verification (for completed tasks) -->
    {#if isCompleted}
      {#if isArchiveFile}
        <Button
          variant="outline"
          size="sm"
          disabled={extracting}
          onclick={handleExtractArchive}
          class="w-full"
        >
          {#if extracting}
            <Loader2 size={13} class="animate-spin text-[var(--accent)]" />
            <span>正在安全解压…</span>
          {:else}
            <span>立即解压此压缩包</span>
          {/if}
        </Button>
      {/if}
      <div class="rounded-xl p-3 bg-[var(--bg-surface)] border border-[var(--border-subtle)] shadow-[var(--shadow-xs)] space-y-2.5">
        <div class="flex items-center justify-between gap-2">
          <span class="text-[12px] font-medium text-[var(--text-primary)] flex items-center gap-1.5">
            <ShieldCheck size={13.5} class="text-[var(--accent)]" />
            <span>文件完整性校验</span>
          </span>
          <Select
            size="xs"
            bind:value={hashAlgo}
            class="w-[96px]"
            options={[
              { value: 'sha256', label: 'SHA-256' },
              { value: 'sha512', label: 'SHA-512' },
              { value: 'sha1', label: 'SHA-1' },
              { value: 'md5', label: 'MD5' },
            ]}
          />
        </div>

        {#if task.checksumSha256 && !hashResult}
          <div class="rounded-lg p-2 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] space-y-1">
            <div class="flex items-center justify-between text-[10.5px] text-[var(--text-muted)]">
              <span>落盘自动校验 SHA-256</span>
              <Button
                variant="ghost"
                size="xs"
                onclick={() => copyText(task.checksumSha256 ?? '', 'SHA-256')}
                class="h-5 px-1.5 text-[10.5px] text-[var(--accent)]"
              >
                复制
              </Button>
            </div>
            <div class="font-mono text-[10.5px] text-[var(--text-secondary)] break-all select-text">
              {task.checksumSha256}
            </div>
          </div>
        {/if}

        <Input
          type="text"
          bind:value={expectedHash}
          placeholder="可选：粘贴官方校验值进行自动比对…"
          class="h-8 px-2.5 text-[11.5px] font-mono"
        />

        <Button
          variant="outline"
          size="sm"
          disabled={hashing}
          onclick={runHashVerify}
          class="w-full"
        >
          {#if hashing}
            <Loader2 size={13} class="animate-spin text-[var(--accent)]" />
            <span>后台计算中…</span>
          {:else}
            <span>计算并比对 {hashAlgo.toUpperCase()}</span>
          {/if}
        </Button>

        {#if hashResult}
          <div
            class="rounded-lg p-2.5 border space-y-1.5 {hashResult.matched === false
              ? 'bg-[var(--danger-soft)] border-[var(--danger-border)]'
              : hashResult.matched === true
                ? 'bg-[var(--success-soft)] border-[var(--success)]/30'
                : 'bg-[var(--bg-sidebar)] border-[var(--border-subtle)]'}"
          >
            <div class="flex items-center justify-between text-[11px]">
              <span class="font-medium flex items-center gap-1">
                {#if hashResult.matched === true}
                  <ShieldCheck size={13} class="text-[var(--success)]" />
                  <span class="text-[var(--success)]">校验匹配 ({hashResult.durationMs}ms)</span>
                {:else if hashResult.matched === false}
                  <ShieldAlert size={13} class="text-[var(--danger)]" />
                  <span class="text-[var(--danger)]">摘要不匹配</span>
                {:else}
                  <span class="text-[var(--text-secondary)]">{hashResult.algorithm.toUpperCase()} ({hashResult.durationMs}ms)</span>
                {/if}
              </span>
              <Button
                variant="ghost"
                size="xs"
                onclick={() => copyText(hashResult?.digest ?? '', '摘要')}
                class="h-5 px-1.5 text-[10.5px] text-[var(--accent)]"
              >
                复制
              </Button>
            </div>
            <div class="font-mono text-[10.5px] break-all text-[var(--text-primary)] select-text">
              {hashResult.digest}
            </div>
          </div>
        {/if}
      </div>
    {/if}
  </div>

  <Separator />

  <!-- Danger Footer -->
  <div class="p-3 flex items-center gap-2">
    <Button
      variant="ghost"
      size="sm"
      onclick={() => onDelete(task, false)}
      class="flex-1"
    >
      <Trash2 size={13} />
      <span>仅删记录</span>
    </Button>
    {#if task.protocol !== 'bt'}
    <Button
      variant="destructive-outline"
      size="sm"
      onclick={() => onDelete(task, true)}
      class="flex-1"
    >
      <Trash2 size={13} />
      <span>删除并移入回收站</span>
    </Button>
    {/if}
  </div>
</aside>
