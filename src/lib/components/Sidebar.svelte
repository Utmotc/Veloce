<script lang="ts">
  import type {
    AppInfo,
    CategoryFilter,
    DiskSpaceInfo,
    GlobalSnapshot,
    NavFilter,
    Preferences,
  } from '../types';
  import { formatBytes } from '../format';
  import { Button, Badge, Input, Progress, Separator, Tooltip } from './ui';
  import {
    LayoutGrid,
    ArrowDownToLine,
    CheckCircle2,
    PauseCircle,
    Puzzle,
    SquarePlay,
    Music,
    Archive,
    FileText,
    Share2,
    Settings,
    Search,
    Sun,
    Moon,
    Power,
    ChevronDown,
    X,
  } from 'lucide-svelte';

  interface Props {
    activeView: 'downloads' | 'extensions';
    activeFilter: NavFilter;
    activeCategory: CategoryFilter;
    searchQuery: string;
    snapshot: GlobalSnapshot;
    appInfo: AppInfo | null;
    prefs: Preferences;
    diskSpace: DiskSpaceInfo | null;
    extensionCount: number;
    shutdownArmed: boolean;
    onViewChange: (v: 'downloads' | 'extensions') => void;
    onFilterChange: (f: NavFilter) => void;
    onCategoryChange: (c: CategoryFilter) => void;
    onSearchChange: (q: string) => void;
    onOpenSettings: (tab?: 'general' | 'appearance' | 'network' | 'rules' | 'advanced') => void;
    onToggleTheme: () => void;
    onToggleShutdownArmed: () => void;
    searchInputEl?: HTMLInputElement | null;
  }

  let {
    activeView,
    activeFilter,
    activeCategory,
    searchQuery,
    snapshot,
    appInfo,
    prefs,
    diskSpace,
    extensionCount,
    shutdownArmed,
    onViewChange,
    onFilterChange,
    onCategoryChange,
    onSearchChange,
    onOpenSettings,
    onToggleTheme,
    onToggleShutdownArmed,
    searchInputEl = $bindable(null),
  }: Props = $props();

  let categoriesOpen = $state(true);

  const isDarkTheme = $derived(prefs.theme === 'dark');
  const isExtActive = $derived(activeView === 'extensions');
  const totalCount = $derived(snapshot.tasks.length);
  const activeTotal = $derived(snapshot.activeCount + snapshot.queuedCount);
  const stoppedTotal = $derived(snapshot.pausedCount + snapshot.failedCount);

  const primaryNav = $derived([
    {
      id: 'all' as NavFilter,
      label: '全部任务',
      count: totalCount,
      showCount: totalCount > 0,
      alert: false,
      icon: LayoutGrid,
    },
    {
      id: 'active' as NavFilter,
      label: '正在下载',
      count: activeTotal,
      showCount: activeTotal > 0,
      alert: false,
      icon: ArrowDownToLine,
    },
    {
      id: 'completed' as NavFilter,
      label: '已完成',
      count: snapshot.completedCount,
      showCount: false,
      alert: false,
      icon: CheckCircle2,
    },
    {
      id: 'stopped' as NavFilter,
      label: '已暂停',
      count: stoppedTotal,
      showCount: stoppedTotal > 0,
      alert: snapshot.failedCount > 0,
      icon: PauseCircle,
    },
  ]);

  const categories: { id: CategoryFilter; label: string; icon: typeof SquarePlay }[] = [
    { id: 'video', label: '视频媒体', icon: SquarePlay },
    { id: 'audio_image', label: '音频图片', icon: Music },
    { id: 'archive', label: '压缩镜像', icon: Archive },
    { id: 'doc_app', label: '文档程序', icon: FileText },
    { id: 'bt', label: 'BT 种子', icon: Share2 },
  ];

  const diskUsedPct = $derived.by(() => {
    if (!diskSpace || diskSpace.totalBytes <= 0) return 0;
    return Math.max(0, Math.min(100, (diskSpace.usedBytes / diskSpace.totalBytes) * 100));
  });

  function formatStorageGb(bytes: number): string {
    const gb = bytes / 1024 ** 3;
    if (gb >= 100) return `${Math.round(gb)} GB`;
    if (gb >= 10) return `${gb.toFixed(1)} GB`;
    return formatBytes(bytes);
  }
</script>

<aside
  class="w-[222px] shrink-0 h-full flex flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-sidebar)] select-none"
>
  <!-- Centered Pure Transparent Cutout Veloce Logo + Larger Brand Name + Spaced Light Version -->
  <div data-tauri-drag-region class="px-5 pt-9 pb-6 flex items-center justify-center">
    <div class="flex items-center gap-2.5" data-tauri-drag-region>
      <img
        src={isDarkTheme ? '/icons/Veloce_mark_dark.png' : '/icons/Veloce_mark_light.png'}
        alt="Veloce"
        class="w-[28px] h-[28px] object-contain shrink-0 pointer-events-none select-none"
      />
      <div class="flex items-baseline gap-2.5" data-tauri-drag-region>
        <span class="text-[22px] font-bold tracking-[-0.025em] text-[var(--text-primary)] leading-none">
          Veloce
        </span>
        <span class="text-[11px] font-medium text-[var(--text-muted)] tracking-[0.02em] leading-none">
          v{appInfo?.version ?? '0.1.0'}
        </span>
      </div>
    </div>
  </div>

  <!-- Full-Pill Search Input -->
  <div class="px-4 pt-1 pb-6">
    <div class="relative">
      <Search
        size={14}
        strokeWidth={2}
        class="pointer-events-none absolute left-3.5 top-1/2 -translate-y-1/2 text-[var(--text-muted)]"
      />
      <Input
        bind:el={searchInputEl}
        type="text"
        value={searchQuery}
        oninput={(e) => {
          if (activeView !== 'downloads') onViewChange('downloads');
          onSearchChange(e.currentTarget.value);
        }}
        placeholder="搜索任务、链接..."
        class="h-[38px] pl-9 pr-7 rounded-full text-[12.5px] bg-[var(--bg-input)] border-[#e9ebef] dark:border-[var(--border-subtle)]"
      />
      {#if searchQuery}
        <Button
          variant="ghost"
          size="icon-xs"
          onclick={() => onSearchChange('')}
          class="absolute right-1.5 top-1/2 -translate-y-1/2 w-6 h-6 text-[var(--text-muted)] hover:text-[var(--text-primary)]"
          ariaLabel="清空搜索"
        >
          <X size={12.5} />
        </Button>
      {/if}
    </div>
  </div>

  <!-- Navigation Stream (unified h-[44px] across ALL primary & category buttons) -->
  <div class="flex-1 overflow-y-auto veloce-scroll">
    <nav class="space-y-1.5">
      {#each primaryNav as item (item.id)}
        {@const Icon = item.icon}
        {@const isActive = activeView === 'downloads' && activeFilter === item.id && activeCategory === 'all'}
        <div class="relative px-3">
          {#if isActive}
            <span
              aria-hidden="true"
              class="absolute left-0 top-1/2 -translate-y-1/2 w-[3.5px] h-[26px] rounded-r-full bg-[var(--accent)]"
            ></span>
          {/if}
          <Button
            variant="ghost"
            size="sm"
            onclick={() => {
              onViewChange('downloads');
              onCategoryChange('all');
              onFilterChange(item.id);
            }}
            class="w-full h-[var(--nav-item-h)] px-3.5 rounded-[12px] justify-between text-[13.5px] {isActive
              ? 'bg-[var(--bg-nav-active)] text-[var(--text-primary)] font-semibold hover:bg-[var(--bg-nav-active)]'
              : 'text-[var(--text-nav)] font-normal hover:bg-[var(--bg-nav-active)]/60 hover:text-[var(--text-primary)]'}"
          >
            <span class="flex items-center gap-3">
              <Icon
                size={16.5}
                strokeWidth={isActive ? 2.2 : 1.75}
                fill={isActive && item.id === 'all' ? 'currentColor' : 'none'}
                class={isActive ? 'text-[var(--text-primary)]' : 'text-[var(--text-nav)]'}
              />
              <span>{item.label}</span>
            </span>
            {#if item.showCount}
              <Badge
                variant={item.alert ? 'destructive' : isActive ? 'default' : 'secondary'}
                size="xs"
                class="w-[22px] h-[22px] p-0 text-[11px]"
              >
                {item.count}
              </Badge>
            {/if}
          </Button>
        </div>
      {/each}

      <!-- Standalone Extensions & Tools Workspace Tab -->
      <div class="relative px-3">
        {#if isExtActive}
          <span
            aria-hidden="true"
            class="absolute left-0 top-1/2 -translate-y-1/2 w-[3.5px] h-[26px] rounded-r-full bg-[var(--accent)]"
          ></span>
        {/if}
        <Button
          variant="ghost"
          size="sm"
          onclick={() => onViewChange('extensions')}
          class="w-full h-[var(--nav-item-h)] px-3.5 rounded-[12px] justify-between text-[13.5px] {isExtActive
            ? 'bg-[var(--bg-nav-active)] text-[var(--text-primary)] font-semibold hover:bg-[var(--bg-nav-active)]'
            : 'text-[var(--text-nav)] font-normal hover:bg-[var(--bg-nav-active)]/60 hover:text-[var(--text-primary)]'}"
        >
          <span class="flex items-center gap-3">
            <Puzzle
              size={16.5}
              strokeWidth={isExtActive ? 2.2 : 1.75}
              class={isExtActive ? 'text-[var(--text-primary)]' : 'text-[var(--text-nav)]'}
            />
            <span>扩展工具</span>
          </span>
          {#if extensionCount > 0}
            <Badge
              variant={isExtActive ? 'default' : 'secondary'}
              size="xs"
              class="w-[22px] h-[22px] p-0 text-[11px]"
            >
              {extensionCount}
            </Badge>
          {/if}
        </Button>
      </div>
    </nav>

    <!-- Collapsible Categories Section (same h-[44px] height as primary nav) -->
    <div class="mt-6">
      <div class="flex items-center gap-2 px-6 mb-2">
        <Button
          variant="ghost"
          size="xs"
          onclick={() => (categoriesOpen = !categoriesOpen)}
          class="h-6 px-0 hover:bg-transparent text-[12px] font-normal text-[var(--text-secondary)] hover:text-[var(--text-primary)] gap-1"
        >
          <span>分类</span>
          <ChevronDown
            size={12}
            class="transition-transform duration-200 {categoriesOpen ? '' : '-rotate-90'}"
          />
        </Button>
        <Separator class="flex-1" />
      </div>

      {#if categoriesOpen}
        <div class="space-y-1.5">
          {#each categories as cat (cat.id)}
            {@const Icon = cat.icon}
            {@const isSelected = activeView === 'downloads' && activeCategory === cat.id}
            <div class="relative px-3">
              {#if isSelected}
                <span
                  aria-hidden="true"
                  class="absolute left-0 top-1/2 -translate-y-1/2 w-[3.5px] h-[26px] rounded-r-full bg-[var(--accent)]"
                ></span>
              {/if}
              <Button
                variant="ghost"
                size="sm"
                onclick={() => {
                  onViewChange('downloads');
                  onCategoryChange(isSelected ? 'all' : cat.id);
                  onFilterChange('all');
                }}
                class="w-full h-[var(--nav-item-h)] px-3.5 rounded-[12px] justify-start gap-3 text-[13.5px] {isSelected
                  ? 'bg-[var(--bg-nav-active)] text-[var(--text-primary)] font-semibold hover:bg-[var(--bg-nav-active)]'
                  : 'text-[var(--text-nav)] font-normal hover:bg-[var(--bg-nav-active)]/60 hover:text-[var(--text-primary)]'}"
              >
                <Icon
                  size={16.5}
                  strokeWidth={isSelected ? 2.2 : 1.75}
                  class={isSelected ? 'text-[var(--text-primary)]' : 'text-[var(--text-nav)]'}
                />
                <span>{cat.label}</span>
              </Button>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <!-- Storage Space Bar -->
  <div class="px-5 pt-3 pb-4 space-y-2">
    <div class="text-[11.5px] font-medium text-[var(--text-primary)] tabular-nums truncate">
      {#if diskSpace && diskSpace.totalBytes > 0}
        存储空间 {formatStorageGb(diskSpace.totalBytes)} 中剩余 {formatStorageGb(diskSpace.freeBytes)}
      {:else}
        存储空间 读取中…
      {/if}
    </div>
    <Progress value={diskUsedPct} variant="mono" size="sm" />
  </div>

  <Separator />

  <!-- Bottom Settings + Theme Toggle Row -->
  <div class="px-3.5 h-[52px] shrink-0 flex items-center justify-between gap-1">
    <Button
      variant="ghost"
      size="sm"
      onclick={() => onOpenSettings('general')}
      class="flex-1 h-9 px-2 rounded-[10px] justify-start gap-2.5 text-[13.5px] font-medium text-[var(--text-primary)]"
    >
      <Settings size={17} strokeWidth={1.8} />
      <span>设置</span>
    </Button>

    <div class="flex items-center gap-0.5 shrink-0">
      {#if shutdownArmed}
        <Tooltip text="已开启：全部完成后自动关机（点击取消）">
          <Button
            variant="ghost"
            size="icon-xs"
            onclick={onToggleShutdownArmed}
            class="bg-[var(--danger-soft)] text-[var(--danger)] hover:bg-[var(--danger-soft)]"
            ariaLabel="取消完成后自动关机"
          >
            <Power size={14} />
          </Button>
        </Tooltip>
      {/if}
      <Tooltip text={prefs.theme === 'dark' ? '切换到浅色模式' : '切换到深色模式'}>
        <Button
          variant="ghost"
          size="icon-sm"
          onclick={onToggleTheme}
          class="text-[var(--text-primary)]"
          ariaLabel="切换主题"
        >
          {#if prefs.theme === 'dark'}
            <Sun size={17} strokeWidth={1.8} />
          {:else}
            <Moon size={17} strokeWidth={1.8} />
          {/if}
        </Button>
      </Tooltip>
    </div>
  </div>
</aside>
