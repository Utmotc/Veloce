<script lang="ts">
  import { api } from '../api';
  import { formatBytes } from '../format';
  import type {
    BatchPreviewItem,
    Preferences,
    ProbeResult,
    ResolvedResource,
  } from '../types';
  import { Tabs } from 'bits-ui';
  import { animatePillPop } from '../motion';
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
    Tooltip,
    CloseDotButton,
  } from './ui';
  import {
    Link,
    Folder,
    FolderOpen,
    Clipboard,
    Info,
    Download,
    Loader2,
    CheckCircle2,
    AlertCircle,
    ChevronDown,
    Sparkles,
    RefreshCw,
    Tag,
    Pencil,
    SlidersHorizontal,
  } from 'lucide-svelte';

  interface Props {
    prefs: Preferences;
    initialUrl?: string | null;
    onClose: () => void;
    onOpenSettings?: () => void;
    onCreated: (count: number) => void;
  }

  let { prefs, initialUrl = null, onClose, onOpenSettings, onCreated }: Props = $props();

  let mode = $state<'single' | 'batch'>('single');
  let urlInput = $state('');
  let initialApplied = false;
  $effect(() => {
    if (initialUrl && !initialApplied) {
      initialApplied = true;
      urlInput = initialUrl;
      mode = 'single';
    }
  });
  let batchInput = $state('');
  let customFilename = $state('');
  let renameTemplate = $state('');
  let saveDir = $state('');
  let autoCategorize = $state(false);
  let maxConnections = $state(8);
  let speedLimitKbps = $state(0);
  let referer = $state('');
  let showAdvanced = $state(false);

  let initializedDefaults = false;
  let presetBtnRefs = $state<Record<string, HTMLButtonElement | null>>({});

  // Sync defaults from prefs once on open so user choices (like preset pills) are never overwritten
  $effect(() => {
    if (!initializedDefaults) {
      saveDir = prefs.defaultDownloadDir;
      maxConnections = prefs.defaultConnections;
      autoCategorize = prefs.autoCategorize;
      btStopSeeding = prefs.bt.stopSeedingOnComplete;
      btMaxSeedRatio = prefs.bt.maxSeedRatio;
      initializedDefaults = true;
    }
  });

  function selectDirectoryPreset(presetId: string, presetPath: string) {
    saveDir = presetPath;
    autoCategorize = false;
    animatePillPop(presetBtnRefs[presetId]);
  }

  let urlInputEl = $state<HTMLInputElement | null>(null);
  $effect(() => {
    if (mode === 'single') urlInputEl?.focus();
  });

  // Live debounced URL probe / smart resolve state
  let probing = $state(false);
  let probeResult = $state<ProbeResult | null>(null);
  let resolvedResource = $state<ResolvedResource | null>(null);
  let selectedItemUrls = $state<string[]>([]);
  let selectedBtFiles = $state<number[]>([]);
  let btStopSeeding = $state(true);
  let btMaxSeedRatio = $state(1.0);
  let selectedVideoTrackUrl = $state('');
  let selectedAudioTrackUrl = $state('');
  let mediaContainer = $state<'mp4' | 'mkv' | 'ts'>('mp4');
  let probeError = $state<string | null>(null);
  let submitting = $state(false);
  let submitError = $state<string | null>(null);

  // Live batch preview
  let batchPreviews = $state<BatchPreviewItem[]>([]);

  let probeTimer: ReturnType<typeof setTimeout> | null = null;
  let probeSeq = 0;

  async function runProbe(raw: string) {
    const trimmed = raw.trim();
    if (!trimmed || trimmed.length < 4) {
      probeResult = null;
      resolvedResource = null;
      selectedItemUrls = [];
      probeError = null;
      probing = false;
      return;
    }

    const seq = ++probeSeq;
    probing = true;
    probeError = null;
    try {
      const res = await api.resolveInput(trimmed, null, referer.trim() || null);
      if (seq !== probeSeq) return;
      resolvedResource = res;
      if (res.source === 'bt' && res.bt) {
        selectedBtFiles = res.bt.files.map((f) => f.index);
        probeResult = null;
      } else if (res.source === 'extension' && res.items.length > 0) {
        const defaults = res.items
          .filter((i) => i.selectedByDefault !== false)
          .map((i) => i.url);
        selectedItemUrls = defaults.length > 0 ? defaults : [res.items[0].url];
        probeResult = null;
      } else if (res.source === 'media' && res.media) {
        const videos = res.media.tracks.filter((t) => t.kind !== 'audio');
        const audios = res.media.tracks.filter((t) => t.kind === 'audio');
        selectedVideoTrackUrl = videos[0]?.url ?? res.media.finalUrl;
        selectedAudioTrackUrl = audios[0]?.url ?? '';
        mediaContainer = res.media.ffmpegAvailable ? 'mp4' : 'ts';
        probeResult = null;
      } else if (res.items.length > 0) {
        const first = res.items[0];
        probeResult = {
          originalUrl: trimmed,
          finalUrl: first.url,
          filename: first.name,
          totalBytes: first.size ?? null,
          resumable: true,
          contentType: first.mimeType ?? null,
          etag: null,
          lastModified: null,
          suggestedDir: saveDir,
          matchedCategory: null,
        };
      }
    } catch (err) {
      if (seq !== probeSeq) return;
      probeResult = null;
      resolvedResource = null;
      probeError = String(err);
    } finally {
      if (seq === probeSeq) probing = false;
    }
  }

  function toggleExtItem(url: string) {
    if (selectedItemUrls.includes(url)) {
      selectedItemUrls = selectedItemUrls.filter((u) => u !== url);
    } else {
      selectedItemUrls = [...selectedItemUrls, url];
    }
  }

  function toggleBtFile(idx: number) {
    if (selectedBtFiles.includes(idx)) {
      selectedBtFiles = selectedBtFiles.filter((i) => i !== idx);
    } else {
      selectedBtFiles = [...selectedBtFiles, idx];
    }
  }

  async function pickTorrentFile() {
    const picked = await api.pickFile([{ name: 'BitTorrent Seed', extensions: ['torrent'] }]);
    if (!picked) return;
    urlInput = picked;
    await runProbe(picked);
  }

  async function pasteClipboardUrl() {
    const text = await api.readClipboardText();
    if (!text) return;
    const trimmed = text.trim();
    if (!trimmed) return;
    urlInput = trimmed;
    await runProbe(trimmed);
  }

  $effect(() => {
    if (mode !== 'single') return;
    const val = urlInput;
    if (probeTimer) clearTimeout(probeTimer);
    if (!val.trim()) {
      probeResult = null;
      probeError = null;
      probing = false;
      return;
    }
    probeTimer = setTimeout(() => {
      runProbe(val);
    }, 420);
    return () => {
      if (probeTimer) clearTimeout(probeTimer);
    };
  });

  // Live batch preview update
  $effect(() => {
    if (mode !== 'batch') return;
    const lines = batchInput
      .split(/\r?\n/)
      .map((s) => s.trim())
      .filter((s) => s.startsWith('http://') || s.startsWith('https://'));
    if (lines.length === 0) {
      batchPreviews = [];
      return;
    }
    const tpl = renameTemplate;
    const dir = saveDir;
    const autoCat = autoCategorize;
    api
      .previewBatchNames(lines, tpl || null, autoCat ? null : dir, autoCat)
      .then((items) => {
        batchPreviews = items;
      })
      .catch(() => {
        batchPreviews = [];
      });
  });

  async function chooseDir() {
    const picked = await api.pickDirectory(saveDir || prefs.defaultDownloadDir);
    if (picked) {
      saveDir = picked;
      autoCategorize = false;
    }
  }

  async function handleSubmit(e: SubmitEvent) {
    e.preventDefault();
    submitError = null;
    submitting = true;
    try {
      if (mode === 'single') {
        const trimmed = urlInput.trim();
        if (!trimmed) {
          submitError = '请输入有效的下载链接或分享口令文本';
          return;
        }
        if (resolvedResource?.source === 'bt' && resolvedResource.bt) {
          const bt = resolvedResource.bt;
          if (bt.files.length > 0 && selectedBtFiles.length === 0) {
            submitError = '请至少勾选一个 BT 种子中的文件';
            return;
          }
          await api.createTask({
            url: trimmed,
            filename: customFilename.trim() || bt.name,
            saveDir: saveDir.trim() || prefs.defaultDownloadDir,
            maxConnections: prefs.defaultConnections,
            speedLimitBps: 0,
            autoCategorize: false,
            startImmediately: true,
            protocol: 'bt',
            btOptions: {
              selectedFiles: selectedBtFiles,
              trackers: bt.trackers,
              stopSeedingOnComplete: btStopSeeding,
              maxSeedRatio: btMaxSeedRatio,
            },
          });
          onCreated(1);
        } else if (resolvedResource?.source === 'extension' && resolvedResource.items.length > 0) {
          const picked = resolvedResource.items.filter((i) => selectedItemUrls.includes(i.url));
          if (picked.length === 0) {
            submitError = '请至少勾选一个要下载的资源文件';
            return;
          }
          for (const item of picked) {
            await api.createTask({
              url: item.url,
              filename: item.name,
              saveDir: autoCategorize ? null : saveDir.trim() || null,
              maxConnections,
              speedLimitBps: speedLimitKbps > 0 ? speedLimitKbps * 1024 : 0,
              headers: Object.keys(item.headers).length > 0 ? item.headers : null,
              referer: item.referer ?? (referer.trim() || null),
              autoCategorize,
              startImmediately: true,
              protocol: item.protocol ?? null,
            });
          }
          onCreated(picked.length);
        } else if (resolvedResource?.source === 'media' && resolvedResource.media) {
          const m = resolvedResource.media;
          const baseName = (customFilename.trim() || m.suggestedFilename).replace(/\.(mp4|mkv|ts)$/i, '');
          const chosenExt = m.ffmpegAvailable ? mediaContainer : 'ts';
          const selectedTrack = m.tracks.find((t) => t.url === selectedVideoTrackUrl);
          await api.createTask({
            url: m.finalUrl,
            filename: `${baseName}.${chosenExt}`,
            saveDir: autoCategorize ? null : saveDir.trim() || null,
            maxConnections: Math.min(maxConnections, 8),
            speedLimitBps: speedLimitKbps > 0 ? speedLimitKbps * 1024 : 0,
            referer: referer.trim() || null,
            autoCategorize,
            startImmediately: true,
            protocol: m.protocol,
            mediaOptions: {
              videoTrackUrl: selectedVideoTrackUrl || m.finalUrl,
              audioTrackUrl: selectedAudioTrackUrl || null,
              isLive: m.isLive,
              container: chosenExt,
              selectedLabel: selectedTrack?.label ?? null,
            },
          });
          onCreated(1);
        } else {
          const effectiveFilename =
            customFilename.trim() || probeResult?.filename || null;
          await api.createTask({
            url: trimmed,
            filename: effectiveFilename,
            saveDir: autoCategorize ? null : saveDir.trim() || null,
            maxConnections,
            speedLimitBps: speedLimitKbps > 0 ? speedLimitKbps * 1024 : 0,
            referer: referer.trim() || null,
            autoCategorize,
            startImmediately: true,
          });
          onCreated(1);
        }
      } else {
        const urls = batchInput
          .split(/\r?\n/)
          .map((s) => s.trim())
          .filter((s) => s.startsWith('http://') || s.startsWith('https://'));
        if (urls.length === 0) {
          submitError = '请至少输入一条有效的 HTTP / HTTPS 链接';
          return;
        }
        await api.createBatchTasks({
          urls,
          saveDir: autoCategorize ? null : saveDir.trim() || null,
          renameTemplate: renameTemplate.trim() || null,
          maxConnections,
          speedLimitBps: speedLimitKbps > 0 ? speedLimitKbps * 1024 : 0,
          referer: referer.trim() || null,
          autoCategorize,
        });
        onCreated(urls.length);
      }
      onClose();
    } catch (err) {
      submitError = String(err);
    } finally {
      submitting = false;
    }
  }
</script>

<Dialog open={true} {onClose} maxWidth="max-w-[492px]" class="rounded-[18px] overflow-hidden">
  <form onsubmit={handleSubmit} class="flex flex-col">
    <!-- Compact Header without top-left icon box, red close dot matching main window -->
    <div class="px-5 py-4 flex items-center justify-between gap-3 border-b border-[var(--border-subtle)] bg-[var(--bg-elevated)]">
      <div class="min-w-0">
        <h2 class="text-[16px] font-bold text-[var(--text-primary)] leading-snug">新增下载任务</h2>
        <p class="text-[11.5px] text-[var(--text-muted)] truncate mt-0.5">支持 HTTP / HTTPS / magnet:? 等多种协议</p>
      </div>

      <div class="flex items-center gap-3 shrink-0">
        <Tabs.Root
          value={mode}
          onValueChange={(v) => (mode = v as 'single' | 'batch')}
        >
          <Tabs.List class="inline-flex p-[2px] rounded-full bg-[var(--bg-pill)] border border-[var(--border-subtle)]">
            <Tabs.Trigger
              value="single"
              class="px-3 h-[26px] rounded-full text-[11.5px] inline-flex items-center gap-1 transition-all cursor-pointer outline-none text-[var(--text-secondary)] hover:text-[var(--text-primary)] data-[state=active]:bg-[var(--bg-surface)] data-[state=active]:text-[var(--text-primary)] data-[state=active]:font-medium data-[state=active]:shadow-[0_1px_2px_rgba(15,23,42,0.08)]"
            >
              <span>单个</span>
            </Tabs.Trigger>
            <Tabs.Trigger
              value="batch"
              class="px-3 h-[26px] rounded-full text-[11.5px] inline-flex items-center gap-1 transition-all cursor-pointer outline-none text-[var(--text-secondary)] hover:text-[var(--text-primary)] data-[state=active]:bg-[var(--bg-surface)] data-[state=active]:text-[var(--text-primary)] data-[state=active]:font-medium data-[state=active]:shadow-[0_1px_2px_rgba(15,23,42,0.08)]"
            >
              <span>批量</span>
            </Tabs.Trigger>
          </Tabs.List>
        </Tabs.Root>

        <CloseDotButton onclick={onClose} ariaLabel="关闭弹窗" title="关闭弹窗" />
      </div>
    </div>

    <!-- Body -->
    <div class="px-5 py-4.5 space-y-4 max-h-[70vh] overflow-y-auto veloce-scroll bg-[var(--bg-elevated)]">
      {#if mode === 'single'}
        <div class="space-y-2">
          <div class="flex items-center justify-between gap-2">
            <label for="single-url" class="inline-flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
              <Link size={13.5} class="text-[var(--text-secondary)]" />
              <span>下载链接</span>
            </label>
            <Button
              variant="ghost"
              size="xs"
              onclick={pickTorrentFile}
              class="h-6 px-2 text-[11.5px] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              title="选择本地 .torrent 种子文件"
            >
              选择 .torrent
            </Button>
          </div>
          <div class="flex items-center gap-2.5">
            <div class="relative flex-1 min-w-0">
              <Input
                bind:el={urlInputEl}
                id="single-url"
                type="text"
                bind:value={urlInput}
                placeholder="粘贴 HTTP / HTTPS / DASH / magnet:? / torrent 或分享口令…"
                class="h-[42px] rounded-full px-4 pr-10 text-[13px]"
              />
              {#if urlInput.trim()}
                <Button
                  variant="ghost"
                  size="icon-xs"
                  onclick={() => runProbe(urlInput)}
                  class="absolute right-2 top-1/2 -translate-y-1/2 w-7 h-7"
                  title="重新探测"
                  ariaLabel="重新探测"
                >
                  <RefreshCw size={13} class={probing ? 'animate-spin text-[var(--accent)]' : ''} />
                </Button>
              {/if}
            </div>
            <Button
              variant="outline"
              size="default"
              onclick={pasteClipboardUrl}
              class="h-[42px] px-4 rounded-full text-[12.5px]"
              title="从剪贴板粘贴链接"
            >
              <Clipboard size={14} />
              <span>粘贴</span>
            </Button>
          </div>

          <!-- Live Probe / Extension / Media Status Strip -->
          {#if probing}
            <div class="flex items-center gap-2 text-[11.5px] text-[var(--text-secondary)] px-1 pt-0.5">
              <Loader2 size={12.5} class="animate-spin text-[var(--accent)]" />
              <span>正在智能解析链接 / 扩展 / 流媒体清单…</span>
            </div>
          {:else if resolvedResource?.source === 'bt' && resolvedResource.bt}
            {@const bt = resolvedResource.bt}
            <div class="rounded-[14px] p-3 bg-[var(--accent-soft)]/50 border border-[var(--accent-border)] space-y-2.5 text-[11.5px]">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-1.5 min-w-0 flex-1">
                  <Pencil size={12} class="shrink-0 text-[var(--accent)]" />
                  <input
                    type="text"
                    value={customFilename || bt.name}
                    oninput={(e) => (customFilename = e.currentTarget.value)}
                    aria-label="编辑文件名"
                    title="直接修改保存文件名"
                    class="w-full min-w-0 bg-transparent border-b border-transparent hover:border-[var(--accent-border)] focus:border-[var(--accent)] outline-none font-medium text-[var(--text-primary)] truncate text-[12px] py-0.5"
                  />
                </div>
                <Badge variant="default" size="xs" class="shrink-0">
                  {formatBytes(bt.totalBytes)} · {bt.files.length} 个文件
                </Badge>
              </div>
              <div class="text-[10.5px] text-[var(--text-muted)] font-mono truncate">
                InfoHash: {bt.infoHash}
              </div>
              <div class="max-h-36 overflow-y-auto veloce-scroll space-y-1">
                {#each bt.files as f (f.index)}
                  <div
                    class="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)]"
                  >
                    <div class="flex items-center gap-2 min-w-0">
                      <Checkbox
                        checked={selectedBtFiles.includes(f.index)}
                        onCheckedChange={() => toggleBtFile(f.index)}
                        ariaLabel={f.path}
                      />
                      <span class="truncate text-[var(--text-primary)]" title={f.path}>{f.path}</span>
                    </div>
                    <span class="shrink-0 tabular-nums text-[var(--text-muted)]">{formatBytes(f.size)}</span>
                  </div>
                {/each}
              </div>
              <div class="flex items-center justify-between pt-1">
                <div class="inline-flex items-center gap-2 text-[11.5px] text-[var(--text-secondary)]">
                  <Switch bind:checked={btStopSeeding} ariaLabel="完成后自动停止做种" />
                  <span>完成后自动停止做种</span>
                </div>
                <div class="flex items-center gap-1.5 text-[11px] text-[var(--text-secondary)]">
                  <span>最大分享率</span>
                  <Input type="number" min="0" step="0.1" bind:value={btMaxSeedRatio} disabled={btStopSeeding} class="w-16 h-7 px-2 rounded-md text-[11px] tabular-nums" />
                </div>
              </div>
            </div>
          {:else if resolvedResource?.source === 'extension' && resolvedResource.items.length > 0}
            <div class="rounded-xl p-3 bg-[var(--accent-soft)]/50 border border-[var(--accent-border)] space-y-2">
              <div class="flex items-center justify-between gap-2 text-[12px]">
                <span class="font-medium text-[var(--text-primary)] truncate">
                  扩展解析：{resolvedResource.title}
                </span>
                <Badge variant="default" size="xs">
                  已选 {selectedItemUrls.length}/{resolvedResource.items.length}
                </Badge>
              </div>
              {#if resolvedResource.note}
                <div class="text-[11px] text-[var(--text-secondary)]">{resolvedResource.note}</div>
              {/if}
              <div class="max-h-36 overflow-y-auto veloce-scroll space-y-1">
                {#each resolvedResource.items as item (item.url)}
                  <div class="flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg bg-[var(--bg-surface)] border border-[var(--border-subtle)] text-[11.5px]">
                    <div class="flex items-center gap-2 min-w-0">
                      <Checkbox
                        checked={selectedItemUrls.includes(item.url)}
                        onCheckedChange={() => toggleExtItem(item.url)}
                        ariaLabel={item.name}
                      />
                      <span class="truncate text-[var(--text-primary)]">{item.name}</span>
                    </div>
                    <span class="shrink-0 tabular-nums text-[var(--text-muted)]">{formatBytes(item.size ?? null)}</span>
                  </div>
                {/each}
              </div>
            </div>
          {:else if resolvedResource?.source === 'media' && resolvedResource.media}
            {@const m = resolvedResource.media}
            {@const videoTracks = m.tracks.filter((t) => t.kind !== 'audio')}
            {@const audioTracks = m.tracks.filter((t) => t.kind === 'audio')}
            <div class="rounded-[14px] p-3 bg-[var(--accent-soft)]/50 border border-[var(--accent-border)] space-y-2.5 text-[11.5px]">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-1.5 min-w-0 flex-1">
                  <Pencil size={12} class="shrink-0 text-[var(--accent)]" />
                  <input
                    type="text"
                    value={customFilename || m.suggestedFilename}
                    oninput={(e) => (customFilename = e.currentTarget.value)}
                    aria-label="编辑文件名"
                    title="直接修改保存文件名"
                    class="w-full min-w-0 bg-transparent border-b border-transparent hover:border-[var(--accent-border)] focus:border-[var(--accent)] outline-none font-medium text-[var(--text-primary)] truncate text-[12px] py-0.5"
                  />
                </div>
                <div class="flex items-center gap-1.5 shrink-0">
                  {#if m.encrypted}
                    <Badge variant="default" size="xs">AES-128</Badge>
                  {/if}
                  <Badge variant={m.ffmpegAvailable ? 'success' : 'secondary'} size="xs">
                    {m.ffmpegAvailable ? 'FFmpeg' : 'TS'}
                  </Badge>
                </div>
              </div>
              <div class="grid grid-cols-2 gap-2.5">
                <div class="space-y-1">
                  <span class="text-[11px] text-[var(--text-secondary)]">视频画质轨道</span>
                  <Select
                    size="sm"
                    bind:value={selectedVideoTrackUrl}
                    options={videoTracks.map((vt) => ({ value: vt.url, label: vt.label }))}
                  />
                </div>
                <div class="space-y-1">
                  <span class="text-[11px] text-[var(--text-secondary)]">输出封装容器</span>
                  <Select
                    size="sm"
                    disabled={!m.ffmpegAvailable}
                    bind:value={mediaContainer}
                    options={[
                      { value: 'mp4', label: 'MP4 (faststart)' },
                      { value: 'mkv', label: 'MKV' },
                      { value: 'ts', label: 'TS (原始流)' },
                    ]}
                  />
                </div>
              </div>
              {#if audioTracks.length > 0}
                <div class="space-y-1">
                  <span class="text-[11px] text-[var(--text-secondary)]">独立音轨（需 FFmpeg 混流）</span>
                  <Select
                    size="sm"
                    bind:value={selectedAudioTrackUrl}
                    options={[
                      { value: '', label: '不单独合并音轨' },
                      ...audioTracks.map((at) => ({ value: at.url, label: at.label })),
                    ]}
                  />
                </div>
              {/if}
            </div>
          {:else if probeResult}
            <div class="rounded-[14px] px-3 py-2 bg-[var(--accent-soft)]/60 border border-[var(--accent-border)] flex items-center justify-between gap-2.5 text-[11.5px]">
              <div class="flex items-center gap-2 min-w-0 flex-1">
                <CheckCircle2 size={13.5} class="text-[var(--accent)] shrink-0" />
                <input
                  type="text"
                  value={customFilename || probeResult.filename}
                  oninput={(e) => (customFilename = e.currentTarget.value)}
                  aria-label="编辑文件名"
                  title="点击直接修改文件名，不修改则使用默认文件名"
                  class="w-full min-w-0 bg-transparent border-b border-transparent hover:border-[var(--accent-border)] focus:border-[var(--accent)] outline-none font-medium text-[var(--text-primary)] text-[12px] py-0.5"
                />
                <Pencil size={11} class="shrink-0 text-[var(--text-muted)]" />
              </div>
              <div class="flex items-center gap-1.5 shrink-0 tabular-nums text-[var(--text-secondary)]">
                <span>{formatBytes(probeResult.totalBytes)}</span>
                <Badge variant="default" size="xs">
                  {probeResult.resumable ? '续传' : '单流'}
                </Badge>
              </div>
            </div>
          {:else if probeError}
            <div class="rounded-[14px] px-3 py-2 bg-[var(--danger-soft)] border border-[var(--danger-border)] space-y-1.5 text-[11.5px] text-[var(--danger)]">
              <div class="flex items-center gap-2">
                <AlertCircle size={13.5} class="shrink-0" />
                <span class="truncate" title={probeError}>预探测未成功（仍可直接下载）：{probeError}</span>
              </div>
              <div class="flex items-center gap-1.5 text-[var(--text-primary)]">
                <Pencil size={11} class="shrink-0 text-[var(--text-muted)]" />
                <input
                  type="text"
                  bind:value={customFilename}
                  placeholder="可选：手动指定保存文件名"
                  aria-label="编辑文件名"
                  class="w-full min-w-0 bg-transparent border-b border-[var(--border-strong)] focus:border-[var(--accent)] outline-none text-[12px] py-0.5"
                />
              </div>
            </div>
          {/if}
        </div>
      {:else}
        <div class="space-y-1.5">
          <label for="batch-urls" class="text-[12px] font-medium text-[var(--text-secondary)]">
            批量链接 <span class="text-[var(--text-muted)] font-normal">（每行一条 HTTP / HTTPS 链接）</span>
          </label>
          <Textarea
            id="batch-urls"
            rows={4}
            bind:value={batchInput}
            placeholder={"https://example.com/file_01.zip\nhttps://example.com/file_02.zip"}
            class="font-mono"
          />
        </div>

        <div class="space-y-1.5">
          <label for="rename-tpl" class="text-[12px] font-medium text-[var(--text-secondary)] flex items-center gap-1.5">
            <Sparkles size={12.5} class="text-[var(--accent)]" />
            <span>批量重命名模板</span>
            <span class="text-[var(--text-muted)] font-normal">支持 &#123;name&#125; &#123;ext&#125; &#123;date&#125; (01+1)</span>
          </label>
          <Input
            id="rename-tpl"
            type="text"
            bind:value={renameTemplate}
            placeholder={'例如：素材_(01+1)_{name}.{ext}'}
          />
        </div>

        {#if batchPreviews.length > 0}
          <div class="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-sidebar)] p-2.5 space-y-1 max-h-32 overflow-y-auto veloce-scroll">
            <div class="text-[11px] text-[var(--text-muted)] mb-1">
              命名预览（共 {batchPreviews.length} 项）
            </div>
            {#each batchPreviews.slice(0, 8) as item, i (item.url + i)}
              <div class="flex items-center justify-between gap-2 text-[11.5px]">
                <span class="text-[var(--text-primary)] font-medium truncate">{item.resolvedName}</span>
                <span class="text-[var(--text-muted)] truncate max-w-[180px] text-[10.5px]">{item.targetDir}</span>
              </div>
            {/each}
            {#if batchPreviews.length > 8}
              <div class="text-[11px] text-[var(--text-muted)] pt-0.5">
                …以及另外 {batchPreviews.length - 8} 项
              </div>
            {/if}
          </div>
        {/if}
      {/if}

      <!-- Quick Directory Preset Tags (merged cleanly with Auto-Categorize) -->
      {#if prefs.directoryPresets && prefs.directoryPresets.length > 0}
        <div class="space-y-1.5">
          <div class="flex items-center gap-1.5 text-[11.5px] text-[var(--text-muted)]">
            <Tag size={12} />
            <span>快捷目录标签</span>
            {#if autoCategorize}
              <span class="text-[11px] opacity-80">（点击后将关闭本任务自动归类）</span>
            {/if}
          </div>
          <div class="flex flex-wrap gap-1.5">
            {#each prefs.directoryPresets as preset (preset.id)}
              {@const selectedPreset = !autoCategorize && saveDir.trim() === preset.path.trim()}
              <button
                bind:this={presetBtnRefs[preset.id]}
                type="button"
                onclick={() => selectDirectoryPreset(preset.id, preset.path)}
                title={preset.path}
                class="h-[28px] px-3 rounded-full text-[12px] font-medium border transition-colors cursor-pointer inline-flex items-center gap-1 {selectedPreset
                  ? 'bg-[var(--accent)] text-[var(--accent-fg)] border-[var(--accent)] shadow-[0_2px_8px_-2px_var(--accent-glow)]'
                  : 'bg-[var(--bg-pill)] text-[var(--text-primary)] border-[var(--border-subtle)] hover:border-[var(--border-strong)] hover:bg-[var(--bg-surface-hover)]'}"
              >
                <span>{preset.name}</span>
              </button>
            {/each}
          </div>
        </div>
      {/if}

      <!-- Destination Folder + Auto Categorize -->
      <div class="space-y-2">
        <div class="flex items-center justify-between gap-2">
          <label for="save-dir" class="inline-flex items-center gap-1.5 text-[12.5px] font-medium text-[var(--text-primary)]">
            <Folder size={13.5} class="text-[var(--text-secondary)]" />
            <span>保存到目录</span>
          </label>
          <div class="inline-flex items-center gap-2 text-[12px] text-[var(--text-secondary)]">
            <Switch bind:checked={autoCategorize} ariaLabel="按文件类型自动归类" />
            <span>自动归类</span>
            <Tooltip text="开启后按文件扩展名规则自动存放；点击上方快捷标签会覆盖为指定目录">
              <Info size={13.5} class="text-[var(--text-muted)] cursor-help" />
            </Tooltip>
          </div>
        </div>
        <div class="flex items-center gap-2.5">
          <Input
            id="save-dir"
            type="text"
            bind:value={saveDir}
            disabled={autoCategorize}
            class="flex-1 h-[42px] rounded-full px-4 text-[13px]"
          />
          <Button
            variant="outline"
            size="default"
            onclick={chooseDir}
            class="h-[42px] px-4 rounded-full text-[12.5px]"
          >
            <FolderOpen size={14} />
            <span>选择</span>
          </Button>
        </div>
      </div>

      <!-- Expandable Advanced Options Panel (toggled from bottom-left footer button) -->
      {#if showAdvanced}
        <div class="rounded-[18px] p-4 bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] grid grid-cols-2 gap-3.5 animate-fade">
          <div class="space-y-1.5">
            <div class="text-[11.5px] text-[var(--text-secondary)] flex justify-between items-center">
              <span>动态分片连接数</span>
              <Badge variant="soft" size="xs">{maxConnections}</Badge>
            </div>
            <Slider min={1} max={32} bind:value={maxConnections} />
          </div>

          <div class="space-y-1.5">
            <label for="speed-limit" class="block text-[11.5px] text-[var(--text-secondary)]">
              单任务限速 (KB/s，0 为不限)
            </label>
            <Input
              id="speed-limit"
              type="number"
              min="0"
              step="128"
              bind:value={speedLimitKbps}
              class="h-8 text-[12px] tabular-nums bg-[var(--bg-surface)]"
            />
          </div>

          <div class="col-span-2 space-y-1.5">
            <label for="referer-input" class="block text-[11.5px] text-[var(--text-secondary)]">
              Referer（可选，部分防盗链站点需要）
            </label>
            <Input
              id="referer-input"
              type="text"
              bind:value={referer}
              placeholder="https://..."
              class="h-8 text-[12px] bg-[var(--bg-surface)]"
            />
          </div>
        </div>
      {/if}

      {#if submitError}
        <div class="rounded-[14px] px-3 py-2 bg-[var(--danger-soft)] border border-[var(--danger-border)] text-[12px] text-[var(--danger)]">
          {submitError}
        </div>
      {/if}
    </div>

    <!-- Compact Footer: Advanced toggle on left, Start Download on right (no Settings or Cancel buttons) -->
    <div class="px-5 py-3.5 flex items-center justify-between gap-2.5 border-t border-[var(--border-subtle)] bg-[var(--bg-elevated)]">
      <Button
        variant={showAdvanced ? 'secondary' : 'outline'}
        size="default"
        onclick={() => (showAdvanced = !showAdvanced)}
        class="h-[38px] px-4 rounded-full text-[12.5px]"
      >
        <SlidersHorizontal size={13.5} />
        <span>高级参数</span>
        <ChevronDown
          size={13.5}
          class="transition-transform duration-150 {showAdvanced ? 'rotate-180' : ''}"
        />
      </Button>

      <Button
        type="submit"
        variant="primary"
        size="default"
        disabled={submitting || (mode === 'single' ? !urlInput.trim() : batchPreviews.length === 0)}
        class="h-[38px] px-6 rounded-full text-[12.5px]"
      >
        {#if submitting}
          <Loader2 size={14} class="animate-spin" />
        {:else}
          <Download size={14} />
        {/if}
        <span>{mode === 'single' ? '开始下载' : `批量加入 (${batchPreviews.length})`}</span>
      </Button>
    </div>
  </form>
</Dialog>
