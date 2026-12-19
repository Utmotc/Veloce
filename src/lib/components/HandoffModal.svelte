<script lang="ts">
  import { api } from '../api';
  import { formatBytes } from '../format';
  import type { PendingHandoffPayload } from '../types';
  import { Globe, FolderOpen, ArrowDownToLine, CornerUpLeft, X } from 'lucide-svelte';
  import { Dialog, Button, Input, Slider, Badge, Separator } from './ui';

  interface Props {
    handoff: PendingHandoffPayload;
    onResolved: (handoffId: string, action: 'accept' | 'return_to_browser') => void;
    onNotify: (msg: string, isError?: boolean) => void;
  }

  let { handoff, onResolved, onNotify }: Props = $props();

  let filename = $state('');
  let saveDir = $state('');
  let maxConnections = $state(8);
  let busy = $state(false);

  $effect(() => {
    const _id = handoff.handoffId;
    filename = handoff.filenameHint ?? '';
    saveDir = handoff.suggestedDir;
    maxConnections = handoff.defaultConnections || 8;
  });

  const sourceDomain = $derived.by(() => {
    try {
      return new URL(handoff.pageUrl || handoff.url).hostname;
    } catch {
      return '';
    }
  });

  async function pickFolder() {
    const picked = await api.pickDirectory(saveDir);
    if (picked) saveDir = picked;
  }

  async function decide(action: 'accept' | 'return_to_browser') {
    busy = true;
    try {
      await api.resolveExtensionHandoff({
        handoffId: handoff.handoffId,
        action,
        filename: action === 'accept' ? filename.trim() || null : null,
        saveDir: action === 'accept' ? saveDir.trim() || null : null,
        maxConnections: action === 'accept' ? maxConnections : null,
      });
      onResolved(handoff.handoffId, action);
    } catch (err) {
      onNotify(`处理浏览器接管失败：${err}`, true);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog open={true} onClose={() => decide('return_to_browser')} maxWidth="max-w-[520px]">
  <div class="px-5 py-3.5 flex items-center justify-between border-b border-[var(--border-subtle)]">
    <div class="flex items-center gap-2 text-[13.5px] font-semibold text-[var(--text-primary)]">
      <Globe size={15} class="text-[var(--accent)]" />
      <span>来自浏览器的下载请求</span>
    </div>
    <Button
      variant="ghost"
      size="icon-xs"
      disabled={busy}
      onclick={() => decide('return_to_browser')}
      title="归还给浏览器"
      ariaLabel="归还给浏览器"
    >
      <X size={14} />
    </Button>
  </div>

  <div class="p-5 space-y-4">
    <div class="rounded-xl p-3 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] text-[11.5px] space-y-1.5">
      <div class="flex items-center justify-between gap-2 text-[var(--text-secondary)]">
        <span class="flex items-center gap-1.5">
          <span>来源站点：</span>
          <Badge variant="default" size="xs">{sourceDomain || '未知'}</Badge>
        </span>
        <span class="tabular-nums flex items-center gap-1">
          <Badge variant="secondary" size="xs">{handoff.fileSize ? formatBytes(handoff.fileSize) : '未知大小'}</Badge>
          {#if handoff.mimeType}
            <Badge variant="soft" size="xs">{handoff.mimeType}</Badge>
          {/if}
        </span>
      </div>
      <div class="text-[var(--text-muted)] font-mono truncate text-[11px]" title={handoff.url}>{handoff.url}</div>
    </div>

    <div class="space-y-1.5">
      <label for="hf-name" class="text-[12px] font-medium text-[var(--text-secondary)]">文件名</label>
      <Input
        id="hf-name"
        type="text"
        bind:value={filename}
        placeholder="留空自动解析"
      />
    </div>

    <div class="space-y-1.5">
      <label for="hf-dir" class="text-[12px] font-medium text-[var(--text-secondary)]">保存目录</label>
      <div class="flex items-center gap-2">
        <Input
          id="hf-dir"
          type="text"
          bind:value={saveDir}
          class="flex-1"
        />
        <Button
          variant="outline"
          size="default"
          onclick={pickFolder}
        >
          <FolderOpen size={13.5} />
          <span>选择</span>
        </Button>
      </div>
    </div>

    <div class="space-y-1.5">
      <div class="text-[11.5px] text-[var(--text-secondary)] flex justify-between">
        <span>并发分片连接数</span>
        <Badge variant="soft" size="xs">{maxConnections}</Badge>
      </div>
      <Slider min={1} max={32} bind:value={maxConnections} />
    </div>
  </div>

  <Separator />

  <div class="px-5 py-3.5 bg-[var(--bg-sidebar)]/60 flex items-center justify-between gap-2">
    <Button
      variant="outline"
      size="sm"
      disabled={busy}
      onclick={() => decide('return_to_browser')}
      title="恢复浏览器原生下载，且该站点 5 分钟内不再弹窗接管"
    >
      <CornerUpLeft size={13} />
      <span>归还浏览器下载（冷却 5 分钟）</span>
    </Button>

    <Button
      variant="primary"
      size="sm"
      disabled={busy}
      onclick={() => decide('accept')}
    >
      <ArrowDownToLine size={13.5} />
      <span>高速下载</span>
    </Button>
  </div>
</Dialog>
