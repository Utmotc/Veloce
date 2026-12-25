<script lang="ts">
  import { onMount } from 'svelte';
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { animate } from 'animejs';
  import { api, createDefaultPreferences } from '../api';
  import { formatBytes } from '../format';
  import type {
    ClipboardDetectedPayload,
    PendingHandoffPayload,
    Preferences,
  } from '../types';
  import {
    ArrowDownToLine,
    Clipboard,
    CornerUpLeft,
    FolderOpen,
    Globe,
    Loader2,
    Tag,
  } from 'lucide-svelte';
  import { Badge, Button, CloseDotButton, Input, Separator, Slider } from './ui';

  let prefs = $state<Preferences>(createDefaultPreferences());
  let pendingHandoffs = $state<PendingHandoffPayload[]>([]);
  let clipboardItem = $state<ClipboardDetectedPayload | null>(null);
  let themePref = $state<string>('light');
  let cardEl = $state<HTMLDivElement | null>(null);

  const systemTheme = window.matchMedia('(prefers-color-scheme: dark)');
  let systemDark = $state(systemTheme.matches);
  const isDark = $derived(themePref === 'dark' || (themePref === 'system' && systemDark));

  // Form state for active browser handoff or clipboard download
  let filename = $state('');
  let urlInput = $state('');
  let saveDir = $state('');
  let maxConnections = $state(8);
  let busy = $state(false);
  let errorMsg = $state('');

  const activeHandoff = $derived(pendingHandoffs[0] ?? null);

  let lastKey = '';
  $effect(() => {
    const h = activeHandoff;
    if (h) {
      const key = `handoff:${h.handoffId}`;
      if (key !== lastKey) {
        lastKey = key;
        filename = h.filenameHint ?? '';
        urlInput = h.url;
        saveDir = h.suggestedDir;
        maxConnections = h.defaultConnections || 8;
        errorMsg = '';
        queueMicrotask(playEnterAnim);
      }
      return;
    }
    const c = clipboardItem;
    if (c) {
      const key = `clip:${c.url}`;
      if (key !== lastKey) {
        lastKey = key;
        filename = c.filenameHint ?? '';
        urlInput = c.url;
        saveDir = prefs.defaultDownloadDir;
        maxConnections = prefs.defaultConnections || 8;
        errorMsg = '';
        queueMicrotask(playEnterAnim);
      }
    }
  });

  $effect(() => {
    document.documentElement.classList.toggle('dark', isDark);
  });

  const sourceDomain = $derived.by(() => {
    const raw = activeHandoff?.pageUrl || activeHandoff?.url || urlInput;
    try {
      return new URL(raw).hostname;
    } catch {
      return '';
    }
  });

  function playEnterAnim() {
    if (!cardEl) return;
    animate(cardEl, {
      opacity: [0, 1],
      scale: [0.96, 1],
      translateY: [8, 0],
      duration: 240,
      ease: 'outExpo',
    });
  }

  async function startDrag(e: MouseEvent) {
    if (e.button !== 0) return;
    if (e.target instanceof Element && e.target.closest('button, input, a')) return;
    try {
      await getCurrentWindow().startDragging();
    } catch {
      // ignore
    }
  }

  async function pickFolder() {
    const picked = await api.pickDirectory(saveDir);
    if (picked) saveDir = picked;
  }

  async function closeOrHideIfEmpty() {
    if (pendingHandoffs.length === 0 && !clipboardItem) {
      lastKey = '';
      await api.hideHandoffWindow();
    }
  }

  function isExpiredHandoffError(err: unknown): boolean {
    return /not found|expired|disconnected/i.test(String(err));
  }

  async function resolveActiveHandoff(action: 'accept' | 'return_to_browser' | 'cancel') {
    const current = activeHandoff;
    if (!current) {
      await closeOrHideIfEmpty();
      return;
    }
    if (action !== 'cancel' && busy) return;
    busy = true;
    errorMsg = '';
    try {
      if (action === 'cancel') {
        await api
          .resolveExtensionHandoff({
            handoffId: current.handoffId,
            action: 'cancel',
            filename: null,
            saveDir: null,
            maxConnections: null,
          })
          .catch(() => {});
        pendingHandoffs = pendingHandoffs.filter((p) => p.handoffId !== current.handoffId);
        await closeOrHideIfEmpty();
        return;
      }

      try {
        await api.resolveExtensionHandoff({
          handoffId: current.handoffId,
          action,
          filename: action === 'accept' ? filename.trim() || null : null,
          saveDir: action === 'accept' ? saveDir.trim() || null : null,
          maxConnections: action === 'accept' ? maxConnections : null,
        });
      } catch (err) {
        if (!isExpiredHandoffError(err)) {
          throw err;
        }
        if (action === 'accept') {
          await api.createTask({
            url: current.url || urlInput.trim(),
            filename: filename.trim() || null,
            browserFilenameHint: current.filenameHint ?? null,
            saveDir: saveDir.trim() || current.suggestedDir || null,
            maxConnections: maxConnections || current.defaultConnections || null,
            referer: current.referer ?? null,
            autoCategorize: false,
            startImmediately: true,
          });
        }
      }
      pendingHandoffs = pendingHandoffs.filter((p) => p.handoffId !== current.handoffId);
      await closeOrHideIfEmpty();
    } catch (err) {
      errorMsg = `处理失败：${err}`;
    } finally {
      busy = false;
    }
  }

  async function submitClipboardDownload() {
    const targetUrl = urlInput.trim();
    if (!targetUrl || busy) return;
    const displayedClipboardUrl = clipboardItem?.url ?? targetUrl;
    busy = true;
    errorMsg = '';
    try {
      await api.createTask({
        url: targetUrl,
        filename: filename.trim() || null,
        saveDir: saveDir.trim() || null,
        maxConnections,
        autoCategorize: !prefs.directoryPresets.some(
          (p) => p.path.trim() === saveDir.trim()
        ),
        startImmediately: true,
      });
      // Starting a download counts as handling the clipboard prompt. Clear any
      // matching pending item so opening the main window later never asks again.
      void api.consumeClipboardUrl(displayedClipboardUrl);
      clipboardItem = null;
      await closeOrHideIfEmpty();
    } catch (err) {
      errorMsg = `创建下载失败：${err}`;
    } finally {
      busy = false;
    }
  }

  async function dismissCurrent() {
    if (activeHandoff) {
      await resolveActiveHandoff('cancel');
      return;
    }
    if (clipboardItem) {
      const raw = clipboardItem.url;
      clipboardItem = null;
      void api.ignoreClipboardUrl(raw);
    }
    await closeOrHideIfEmpty();
    if (pendingHandoffs.length === 0 && !clipboardItem) {
      await api.hideHandoffWindow().catch(() => {});
    }
  }

  onMount(() => {
    document.documentElement.classList.add('handoff-window');
    const syncSystemTheme = () => {
      systemDark = systemTheme.matches;
    };
    systemTheme.addEventListener('change', syncSystemTheme);

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void dismissCurrent();
      }
    };
    window.addEventListener('keydown', onKeyDown);

    let unlistenHandoff: (() => void) | null = null;
    let unlistenClip: (() => void) | null = null;
    let unlistenPrefs: (() => void) | null = null;
    let unlistenClose: (() => void) | null = null;

    (async () => {
      try {
        unlistenClose = await getCurrentWindow().onCloseRequested((event) => {
          event.preventDefault();
          void dismissCurrent();
        });
      } catch {
        // ignore outside Tauri
      }
      try {
        const [loadedPrefs, handoffs, clip] = await Promise.all([
          api.getPreferences(),
          api.listPendingHandoffs(),
          api.takePendingClipboardUrl(),
        ]);
        prefs = loadedPrefs;
        themePref = loadedPrefs.theme;
        if (handoffs.length > 0) pendingHandoffs = handoffs;
        if (clip) {
          clipboardItem = clip;
          void api.consumeClipboardUrl(clip.url);
        }
      } catch {
        // ignore initial load error
      }

      unlistenHandoff = await api.listenExtensionHandoff((payload) => {
        if (!pendingHandoffs.some((p) => p.handoffId === payload.handoffId)) {
          pendingHandoffs = [...pendingHandoffs, payload];
        }
      });
      unlistenClip = await api.listenClipboardDetected((payload) => {
        clipboardItem = payload;
        // A reused hidden handoff window receives events without remounting; consume
        // the backend pending item here so the main window cannot re-prompt with it.
        void api.consumeClipboardUrl(payload.url);
      }, 'handoff-dialog');
      unlistenPrefs = await api.listenPreferencesUpdated((next) => {
        prefs = next;
        themePref = next.theme;
      });
    })();

    return () => {
      systemTheme.removeEventListener('change', syncSystemTheme);
      window.removeEventListener('keydown', onKeyDown);
      if (unlistenHandoff) unlistenHandoff();
      if (unlistenClip) unlistenClip();
      if (unlistenPrefs) unlistenPrefs();
      if (unlistenClose) unlistenClose();
    };
  });
</script>

<div class="w-screen h-screen p-4 bg-transparent overflow-hidden select-none flex items-center justify-center">
  {#if activeHandoff || clipboardItem}
    <div
      bind:this={cardEl}
      class="w-full h-full rounded-[18px] border border-[var(--border-strong)] bg-[var(--bg-elevated)]/95 backdrop-blur-2xl shadow-[0_10px_28px_-6px_rgba(15,23,42,0.28)] flex flex-col overflow-hidden"
    >
      <!-- Draggable Titlebar -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div
        data-tauri-drag-region
        onmousedown={startDrag}
        class="px-5 py-3.5 flex items-center justify-between border-b border-[var(--border-subtle)] cursor-default shrink-0"
      >
        <div class="flex items-center gap-2 text-[13.5px] font-semibold text-[var(--text-primary)] pointer-events-none">
          {#if activeHandoff}
            <Globe size={15} class="text-[var(--accent)]" />
            <span>来自浏览器的下载请求</span>
            {#if pendingHandoffs.length > 1}
              <Badge variant="soft" size="xs">1 / {pendingHandoffs.length}</Badge>
            {/if}
          {:else}
            <Clipboard size={15} class="text-[var(--accent)]" />
            <span>新建下载任务</span>
          {/if}
        </div>
        <CloseDotButton
          disabled={busy}
          onclick={dismissCurrent}
          title={activeHandoff ? '取消下载并关闭' : '关闭面板'}
          ariaLabel={activeHandoff ? '取消下载并关闭' : '关闭面板'}
        />
      </div>

      <!-- Body -->
      <div class="flex-1 overflow-y-auto veloce-scroll p-5 space-y-3.5 min-h-0">
        <div class="rounded-[14px] p-3 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] text-[11.5px] space-y-1.5">
          <div class="flex flex-wrap items-center justify-between gap-x-2 gap-y-1.5 text-[var(--text-secondary)]">
            <span class="flex items-center gap-1.5 min-w-0 max-w-full">
              <span class="shrink-0">来源站点：</span>
              <Badge
                variant="default"
                size="xs"
                class="min-w-0 max-w-full shrink overflow-hidden"
                title={sourceDomain || '直链下载'}
              >
                <span class="truncate">{sourceDomain || '直链下载'}</span>
              </Badge>
            </span>
            {#if activeHandoff}
              <span class="tabular-nums flex items-center gap-1 min-w-0 max-w-full shrink-0">
                <Badge variant="secondary" size="xs" class="shrink-0">
                  {activeHandoff.fileSize ? formatBytes(activeHandoff.fileSize) : '未知大小'}
                </Badge>
                {#if activeHandoff.mimeType}
                  {@const cleanMime = activeHandoff.mimeType.split(';')[0].trim()}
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
            {/if}
          </div>
          <div class="text-[var(--text-muted)] font-mono truncate text-[11px]" title={urlInput}>
            {urlInput}
          </div>
        </div>

        <div class="space-y-1.5">
          <label for="hw-name" class="text-[12px] font-medium text-[var(--text-secondary)]">文件名</label>
          <Input
            id="hw-name"
            type="text"
            bind:value={filename}
            placeholder="留空自动解析"
          />
        </div>

        {#if prefs.directoryPresets && prefs.directoryPresets.length > 0}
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
          <label for="hw-dir" class="block text-[12px] font-medium text-[var(--text-secondary)]">保存目录</label>
          <div class="flex items-center gap-2">
            <Input
              id="hw-dir"
              type="text"
              bind:value={saveDir}
              class="flex-1 min-w-0"
            />
            <Button variant="outline" size="default" onclick={pickFolder}>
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

        {#if errorMsg}
          <div class="text-[11.5px] text-[var(--danger)]">{errorMsg}</div>
        {/if}
      </div>

      <Separator />

      <!-- Footer -->
      <div class="px-5 py-3.5 bg-[var(--bg-sidebar)]/60 flex items-center justify-between gap-2 shrink-0">
        {#if activeHandoff}
          <Button
            variant="outline"
            size="sm"
            disabled={busy}
            onclick={() => resolveActiveHandoff('return_to_browser')}
            title={prefs.api.extensionCancelCooldown
              ? '恢复浏览器原生下载，且该站点 5 分钟内不再弹窗接管'
              : '将本次下载交还给浏览器原生下载'}
          >
            <CornerUpLeft size={13} />
            <span>{prefs.api.extensionCancelCooldown ? '改用浏览器下载（冷却 5 分钟）' : '改用浏览器下载'}</span>
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={busy}
            onclick={() => resolveActiveHandoff('accept')}
          >
            {#if busy}
              <Loader2 size={13.5} class="animate-spin" />
            {:else}
              <ArrowDownToLine size={13.5} />
            {/if}
            <span>高速下载</span>
          </Button>
        {:else}
          <Button variant="ghost" size="sm" disabled={busy} onclick={dismissCurrent}>
            取消
          </Button>
          <Button
            variant="primary"
            size="sm"
            disabled={busy || !urlInput.trim()}
            onclick={submitClipboardDownload}
          >
            {#if busy}
              <Loader2 size={13.5} class="animate-spin" />
            {:else}
              <ArrowDownToLine size={13.5} />
            {/if}
            <span>开始下载</span>
          </Button>
        {/if}
      </div>
    </div>
  {/if}
</div>
