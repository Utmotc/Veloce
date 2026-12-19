<script module lang="ts">
  import type { FfmpegStatus as CachedFfmpegStatus } from '../types';
  let cachedFfmpegStatus: CachedFfmpegStatus | null = null;
</script>

<script lang="ts">
  import { onMount } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { api } from '../api';
  import type { FfmpegStatus, InstalledExtension } from '../types';
  import Titlebar from './Titlebar.svelte';
  import { Button, Badge, Switch } from './ui';
  import {
    Puzzle,
    Film,
    Plus,
    Download,
    Trash2,
    Loader2,
    Sparkles,
    ShieldCheck,
    Globe,
    KeyRound,
    Database,
  } from 'lucide-svelte';

  interface Props {
    onNotify: (msg: string, isError?: boolean) => void;
    onCountChange?: (count: number) => void;
  }

  let { onNotify, onCountChange }: Props = $props();

  let extensions = $state<InstalledExtension[]>([]);
  let ffmpegStatus = $state<FfmpegStatus | null>(cachedFfmpegStatus);
  let checkingFfmpeg = $state(cachedFfmpegStatus === null);
  let loading = $state(true);
  let installingFfmpeg = $state(false);
  let uninstallingFfmpeg = $state(false);
  let loadingBuiltin = $state(false);

  async function refresh() {
    if (ffmpegStatus === null) checkingFfmpeg = true;
    try {
      const [exts, ff] = await Promise.all([
        api.listExtensions(),
        api.getFfmpegStatus(),
      ]);
      extensions = exts;
      ffmpegStatus = ff;
      cachedFfmpegStatus = ff;
      onCountChange?.(exts.length);
    } catch (err) {
      onNotify(`加载扩展与工具失败：${err}`, true);
    } finally {
      loading = false;
      checkingFfmpeg = false;
    }
  }

  onMount(() => {
    refresh();
  });

  async function loadBuiltinExts() {
    loadingBuiltin = true;
    try {
      const list = await api.installBuiltinExtensions();
      extensions = list;
      onCountChange?.(list.length);
      onNotify(`已加载 ${list.length} 个内置 JS 扩展`);
    } catch (err) {
      onNotify(`加载内置扩展失败：${err}`, true);
    } finally {
      loadingBuiltin = false;
    }
  }

  async function installExtFromDir() {
    const dir = await api.pickDirectory();
    if (!dir) return;
    try {
      const ext = await api.installExtensionFromDir(dir);
      extensions = await api.listExtensions();
      onCountChange?.(extensions.length);
      onNotify(`已安装扩展：${ext.manifest.name}`);
    } catch (err) {
      onNotify(`安装扩展失败：${err}`, true);
    }
  }

  async function toggleExtension(ext: InstalledExtension) {
    try {
      await api.setExtensionEnabled(ext.manifest.id, !ext.enabled);
      extensions = await api.listExtensions();
      onCountChange?.(extensions.length);
    } catch (err) {
      onNotify(`切换扩展状态失败：${err}`, true);
    }
  }

  async function removeExtension(id: string) {
    try {
      await api.uninstallExtension(id);
      extensions = await api.listExtensions();
      onCountChange?.(extensions.length);
      onNotify('已卸载扩展');
    } catch (err) {
      onNotify(`卸载扩展失败：${err}`, true);
    }
  }

  async function installManagedFfmpeg() {
    installingFfmpeg = true;
    try {
      const next = await api.installManagedFfmpeg();
      ffmpegStatus = next;
      cachedFfmpegStatus = next;
      checkingFfmpeg = false;
      onNotify('托管版 FFmpeg 已就绪，支持 HLS/DASH 无损封装');
    } catch (err) {
      onNotify(`安装 FFmpeg 失败：${err}`, true);
    } finally {
      installingFfmpeg = false;
    }
  }

  async function uninstallManagedFfmpeg() {
    uninstallingFfmpeg = true;
    try {
      const next = await api.uninstallManagedFfmpeg();
      ffmpegStatus = next;
      cachedFfmpegStatus = next;
      checkingFfmpeg = false;
      onNotify('已卸载托管版 FFmpeg');
    } catch (err) {
      onNotify(`卸载 FFmpeg 失败：${err}`, true);
    } finally {
      uninstallingFfmpeg = false;
    }
  }
</script>

<div class="flex-1 flex flex-col min-w-0 h-full bg-transparent" in:fade={{ duration: 140 }}>
  <!-- Header matching Download Manager geometry -->
  <div data-tauri-drag-region class="shrink-0 px-8 pt-8 pb-5 space-y-4">
    <div data-tauri-drag-region class="flex items-start justify-between gap-4">
      <div class="min-w-0" data-tauri-drag-region>
        <h1 class="text-[23px] font-bold tracking-[-0.025em] text-[var(--text-primary)] leading-tight">
          扩展工具
        </h1>
        <p class="mt-1 text-[12.5px] text-[var(--text-muted)] tracking-[0.01em]">
          纯 Rust 沙箱 JS 解析扩展与原生流媒体封装引擎
        </p>
      </div>

      <div class="pt-1.5">
        <Titlebar />
      </div>
    </div>

    <!-- Action Pills Row -->
    <div class="flex items-center justify-between gap-3">
      <div class="flex items-center gap-2.5">
        <Button variant="primary" size="sm" onclick={installExtFromDir}>
          <Plus size={13.5} strokeWidth={2.2} />
          <span>从目录安装</span>
        </Button>
        <Button variant="outline" size="sm" disabled={loadingBuiltin} onclick={loadBuiltinExts}>
          {#if loadingBuiltin}
            <Loader2 size={13} class="animate-spin" />
          {:else}
            <Sparkles size={13} />
          {/if}
          <span>加载内置示例</span>
        </Button>
      </div>

      <div class="h-[34px] px-3.5 rounded-full bg-[var(--bg-sidebar)] border border-[var(--border-subtle)] inline-flex items-center gap-2 text-[12px] text-[var(--text-secondary)]">
        <ShieldCheck size={13.5} class="text-[#22c55e]" />
        <span>boa_engine 隔离沙箱</span>
      </div>
    </div>
  </div>

  <!-- Scrollable Content -->
  <main class="flex-1 overflow-y-auto veloce-scroll px-8 pt-1 pb-8 space-y-6">
    <!-- Section 1: Managed Media Engine (FFmpeg) -->
    <section class="space-y-2.5">
      <div class="flex items-center gap-2">
        <span class="w-2 h-2 rounded-full {checkingFfmpeg && !ffmpegStatus ? 'bg-[var(--text-muted)]' : ffmpegStatus?.available ? 'bg-[#22c55e]' : 'bg-[#f59e0b]'} shrink-0"></span>
        <h2 class="text-[13.5px] font-bold text-[var(--text-primary)]">流媒体封装组件</h2>
      </div>

      <div class="rounded-[18px] p-5 bg-[var(--bg-surface)] border border-[var(--border-subtle)] shadow-[var(--shadow-card)] flex items-center justify-between gap-4">
        <div class="flex items-center gap-4 min-w-0">
          <div class="w-[44px] h-[44px] rounded-[13px] shrink-0 flex items-center justify-center bg-[#f3e8ff] dark:bg-purple-500/15 text-[#7c3aed] dark:text-purple-400">
            <Film size={20} strokeWidth={1.8} />
          </div>
          <div class="min-w-0">
            <div class="flex items-center gap-2">
              <span class="text-[14.5px] font-semibold text-[var(--text-primary)]">FFmpeg 无损封装引擎</span>
              {#if checkingFfmpeg && !ffmpegStatus}
                <Badge variant="secondary" size="xs">检测中…</Badge>
              {:else if ffmpegStatus?.available}
                <Badge variant="success" size="xs">已就绪</Badge>
              {:else}
                <Badge variant="warning" size="xs">未安装</Badge>
              {/if}
            </div>
            <div class="mt-0.5 text-[12px] text-[var(--text-secondary)] truncate">
              {#if checkingFfmpeg && !ffmpegStatus}
                正在检测 FFmpeg 组件状态…
              {:else if ffmpegStatus?.available}
                来源：{ffmpegStatus.source === 'managed' ? 'Veloce 托管组件' : '系统 PATH'}{ffmpegStatus.version ? ` · ${ffmpegStatus.version}` : ''}
              {:else}
                单流 HLS 可直接输出 .ts，如需双轨音视频混流或无损封装 MP4 / MKV 请安装托管版
              {/if}
            </div>
          </div>
        </div>

        <div class="flex items-center gap-2 shrink-0">
          {#if ffmpegStatus?.available && ffmpegStatus.source === 'managed'}
            <Button
              variant="outline"
              size="sm"
              disabled={uninstallingFfmpeg || installingFfmpeg}
              onclick={uninstallManagedFfmpeg}
              class="text-[var(--text-secondary)] hover:text-[var(--danger)] hover:border-[var(--danger-border)]"
            >
              {#if uninstallingFfmpeg}
                <Loader2 size={13} class="animate-spin" />
                <span>卸载中…</span>
              {:else}
                <Trash2 size={13} />
                <span>卸载</span>
              {/if}
            </Button>
          {/if}
          <Button
            variant={ffmpegStatus?.available ? 'outline' : 'primary'}
            size="sm"
            disabled={installingFfmpeg || uninstallingFfmpeg || (checkingFfmpeg && !ffmpegStatus)}
            onclick={installManagedFfmpeg}
          >
            {#if installingFfmpeg}
              <Loader2 size={13} class="animate-spin" />
              <span>安装中…</span>
            {:else if checkingFfmpeg && !ffmpegStatus}
              <Loader2 size={13} class="animate-spin" />
              <span>检测中…</span>
            {:else}
              <Download size={13} />
              <span>{ffmpegStatus?.available ? '重新下载托管版' : '一键安装 FFmpeg'}</span>
            {/if}
          </Button>
        </div>
      </div>
    </section>

    <!-- Section 2: Sandboxed JS Extensions -->
    <section class="space-y-2.5">
      <div class="flex items-center justify-between">
        <div class="flex items-center gap-2">
          <span class="w-2 h-2 rounded-full bg-[#111111] dark:bg-white shrink-0"></span>
          <h2 class="text-[13.5px] font-bold text-[var(--text-primary)]">
            已安装 JS 扩展 ({extensions.length})
          </h2>
        </div>
      </div>

      {#if loading}
        <div class="rounded-[18px] p-10 bg-[var(--bg-surface)] border border-[var(--border-subtle)] flex items-center justify-center gap-2 text-[12.5px] text-[var(--text-muted)]">
          <Loader2 size={15} class="animate-spin" />
          <span>正在加载扩展列表…</span>
        </div>
      {:else if extensions.length === 0}
        <div class="rounded-[18px] min-h-[200px] p-10 bg-[var(--bg-surface)] border border-dashed border-[var(--border-strong)] flex flex-col items-center justify-center text-center">
          <div class="text-[14px] font-semibold text-[var(--text-primary)]">暂未安装任何解析扩展</div>
          <p class="mt-1.5 text-[12px] text-[var(--text-muted)] max-w-sm leading-relaxed">
            扩展运行于纯 Rust 沙箱，支持解析 GitHub Release、网盘分享口令与自定义站点资源，仅可访问 manifest 声明的权限。
          </p>
        </div>
      {:else}
        <div class="space-y-3">
          {#each extensions as ext (ext.manifest.id)}
            <div
              in:fly={{ y: 6, duration: 180, easing: cubicOut }}
              class="rounded-[18px] p-5 bg-[var(--bg-surface)] border border-[var(--border-subtle)] hover:border-[var(--border-strong)] shadow-[var(--shadow-card)] hover:shadow-[var(--shadow-card-hover)] transition-all flex items-start justify-between gap-4"
            >
              <div class="flex items-start gap-4 min-w-0 flex-1">
                <div class="w-[44px] h-[44px] rounded-[13px] shrink-0 flex items-center justify-center bg-[#f1f2f5] dark:bg-white/10 text-[var(--text-primary)]">
                  <Puzzle size={20} strokeWidth={1.8} />
                </div>
                <div class="min-w-0 flex-1 space-y-1.5">
                  <div class="flex items-center gap-2 flex-wrap">
                    <span class="text-[14.5px] font-semibold text-[var(--text-primary)]">{ext.manifest.name}</span>
                    <Badge variant="default" size="xs">v{ext.manifest.version}</Badge>
                    <Badge variant="secondary" size="xs" class="font-mono text-[10.5px] font-normal text-[var(--text-muted)]">
                      {ext.manifest.id}
                    </Badge>
                  </div>
                  <p class="text-[12.5px] text-[var(--text-secondary)] leading-relaxed">
                    {ext.manifest.description}
                  </p>
                  <div class="flex items-center flex-wrap gap-1.5 pt-1">
                    <Badge variant="secondary" size="xs" class="gap-1 font-normal text-[var(--text-secondary)]">
                      <Globe size={10.5} />
                      <span>域名白名单：{ext.manifest.permissions.hosts.length || '禁止外联'}</span>
                    </Badge>
                    {#if ext.manifest.permissions.vault.length > 0}
                      <Badge variant="soft" size="xs" class="gap-1">
                        <KeyRound size={10.5} />
                        <span>凭据：{ext.manifest.permissions.vault.join(', ')}</span>
                      </Badge>
                    {/if}
                    {#if ext.manifest.permissions.storage}
                      <Badge variant="secondary" size="xs" class="gap-1 font-normal text-[var(--text-secondary)]">
                        <Database size={10.5} />
                        <span>独立键值存储</span>
                      </Badge>
                    {/if}
                  </div>
                </div>
              </div>

              <div class="flex items-center gap-3 shrink-0 pt-1">
                <Switch
                  checked={ext.enabled}
                  onCheckedChange={() => toggleExtension(ext)}
                  ariaLabel={`启用 ${ext.manifest.name}`}
                />
                <Button
                  variant="outline"
                  size="icon-sm"
                  onclick={() => removeExtension(ext.manifest.id)}
                  class="text-[var(--text-secondary)] hover:text-[var(--danger)] hover:border-[var(--danger-border)]"
                  title="卸载扩展"
                  ariaLabel="卸载扩展"
                >
                  <Trash2 size={13.5} />
                </Button>
              </div>
            </div>
          {/each}
        </div>
      {/if}
    </section>
  </main>
</div>
