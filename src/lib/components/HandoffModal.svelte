<script lang="ts">
  import { api } from '../api';
  import { formatBytes } from '../format';
  import type { PendingHandoffPayload, Preferences } from '../types';
  import { Globe, FolderOpen, ArrowDownToLine, CornerUpLeft, Tag } from 'lucide-svelte';
  import { Dialog, Button, Input, Slider, Badge, Separator, CloseDotButton } from './ui';

  interface Props {
    handoff: PendingHandoffPayload;
    prefs?: Preferences;
    onResolved: (handoffId: string, action: 'accept' | 'return_to_browser' | 'cancel') => void;
    onNotify: (msg: string, isError?: boolean) => void;
  }

  let { handoff, prefs, onResolved, onNotify }: Props = $props();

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

  function isExpiredHandoffError(err: unknown): boolean {
    return /not found|expired|disconnected/i.test(String(err));
  }

  async function decide(action: 'accept' | 'return_to_browser' | 'cancel') {
    if (action === 'cancel') {
      busy = true;
      await api
        .resolveExtensionHandoff({
          handoffId: handoff.handoffId,
          action: 'cancel',
          filename: null,
          saveDir: null,
          maxConnections: null,
        })
        .catch(() => {});
      busy = false;
      onResolved(handoff.handoffId, 'cancel');
      return;
    }
    busy = true;
    try {
      try {
        await api.resolveExtensionHandoff({
          handoffId: handoff.handoffId,
          action,
          filename: action === 'accept' ? filename.trim() || null : null,
          saveDir: action === 'accept' ? saveDir.trim() || null : null,
          maxConnections: action === 'accept' ? maxConnections : null,
        });
      } catch (err) {
        if (!isExpiredHandoffError(err)) throw err;
        if (action === 'accept') {
          await api.createTask({
            url: handoff.url,
            filename: filename.trim() || null,
            browserFilenameHint: handoff.filenameHint ?? null,
            saveDir: saveDir.trim() || handoff.suggestedDir || null,
            maxConnections: maxConnections || handoff.defaultConnections || null,
            referer: handoff.referer ?? null,
            autoCategorize: false,
            startImmediately: true,
          });
        }
      }
      onResolved(handoff.handoffId, action);
    } catch (err) {
      onNotify(`处理浏览器接管失败：${err}`, true);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog open={true} onClose={() => decide('cancel')} maxWidth="max-w-[520px]">
  <div class="px-5 py-3.5 flex items-center justify-between border-b border-[var(--border-subtle)]">
    <div class="flex items-center gap-2 text-[13.5px] font-semibold text-[var(--text-primary)]">
      <Globe size={15} class="text-[var(--accent)]" />
      <span>来自浏览器的下载请求</span>
    </div>
    <CloseDotButton
      disabled={busy}
      onclick={() => decide('cancel')}
      title="取消下载并关闭"
      ariaLabel="取消下载并关闭"
    />
  </div>

  <div class="p-5 space-y-4">
    <div class="rounded-[18px] p-3.5 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] text-[11.5px] space-y-1.5">
      <div class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5 text-[var(--text-secondary)]">
        <span class="flex items-center gap-1.5 min-w-0 max-w-full">
          <span class="shrink-0">来源站点：</span>
          <Badge
            variant="default"
            size="xs"
            class="min-w-0 max-w-full shrink overflow-hidden"
            title={sourceDomain || '未知'}
          >
            <span class="truncate">{sourceDomain || '未知'}</span>
          </Badge>
        </span>
        <span class="tabular-nums flex items-center gap-1 min-w-0 max-w-full shrink-0">
          <Badge variant="secondary" size="xs" class="shrink-0">
            {handoff.fileSize ? formatBytes(handoff.fileSize) : '未知大小'}
          </Badge>
          {#if handoff.mimeType}
            {@const cleanMime = handoff.mimeType.split(';')[0].trim()}
            <Badge
              variant="soft"
              size="xs"
              class="min-w-0 max-w-[180px] shrink overflow-hidden"
              title={cleanMime}
            >
              <span class="truncate">{cleanMime}</span>
            </Badge>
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

    {#if prefs?.directoryPresets && prefs.directoryPresets.length > 0}
      <div class="space-y-1.5">
        <div class="flex items-center gap-1.5 text-[11.5px] text-[var(--text-muted)]">
          <Tag size={12} />
          <span>快捷目录标签</span>
        </div>
        <div class="flex flex-wrap gap-1.5">
          {#each prefs.directoryPresets as preset (preset.id)}
            <button
              type="button"
              onclick={() => (saveDir = preset.path)}
              title={preset.path}
              class="h-[26px] px-2.5 rounded-full text-[11.5px] font-medium border transition-colors cursor-pointer {saveDir.trim() === preset.path.trim()
                ? 'bg-[var(--accent)] text-[var(--accent-fg)] border-[var(--accent)]'
                : 'bg-[var(--bg-pill)] text-[var(--text-primary)] border-[var(--border-subtle)] hover:border-[var(--border-strong)]'}"
            >
              {preset.name}
            </button>
          {/each}
        </div>
      </div>
    {/if}

    <div class="space-y-1.5">
      <label for="hf-dir" class="block text-[12px] font-medium text-[var(--text-secondary)]">保存目录</label>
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
      title={prefs?.api?.extensionCancelCooldown
        ? '恢复浏览器原生下载，且该站点 5 分钟内不再弹窗接管'
        : '将本次下载交还给浏览器原生下载'}
    >
      <CornerUpLeft size={13} />
      <span>{prefs?.api?.extensionCancelCooldown ? '改用浏览器下载（冷却 5 分钟）' : '改用浏览器下载'}</span>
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
