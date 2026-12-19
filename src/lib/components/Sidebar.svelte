<script lang="ts">
  import { onMount } from 'svelte';
  import type {
    AppInfo,
    CategoryFilter,
    DiskSpaceInfo,
    GlobalSnapshot,
    NavFilter,
    Preferences,
    SettingsTab,
  } from '../types';
  import { formatBytes } from '../format';
  import { animateSidebarIconHover, animateSidebarIconLeave } from '../motion';
  import SidebarIcon from './SidebarIcon.svelte';
  import { Button, Badge, Input, Progress, Separator, Tooltip } from './ui';
  import {
    Settings,
    Search,
    Power,
    ChevronDown,
    X,
    Sun,
    Moon,
  } from 'lucide-svelte';

  const CAT_OPEN_KEY = 'veloce.sidebar.categoriesOpen';
  const WIDTH_KEY = 'veloce.sidebar.width';
  const MIN_WIDTH = 68;
  const MAX_WIDTH = 300;
  // Matches the user's open desktop window preference (186px)
  const DEFAULT_WIDTH = 186;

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
    hasUpdate?: boolean;
    onViewChange: (v: 'downloads' | 'extensions') => void;
    onFilterChange: (f: NavFilter) => void;
    onCategoryChange: (c: CategoryFilter) => void;
    onSearchChange: (q: string) => void;
    onOpenSettings: (tab?: SettingsTab) => void;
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
    hasUpdate = false,
    onViewChange,
    onFilterChange,
    onCategoryChange,
    onSearchChange,
    onOpenSettings,
    onToggleTheme,
    onToggleShutdownArmed,
    searchInputEl = $bindable(null),
  }: Props = $props();

  let categoriesOpen = $state(false);
  let sidebarWidth = $state(DEFAULT_WIDTH);
  let resizing = $state(false);
  let iconRefs = $state<Record<string, HTMLSpanElement | null>>({});

  onMount(() => {
    try {
      const savedOpen = localStorage.getItem(CAT_OPEN_KEY);
      if (savedOpen === 'true' || savedOpen === 'false') {
        categoriesOpen = savedOpen === 'true';
      }
      const savedW = Number(localStorage.getItem(WIDTH_KEY));
      if (Number.isFinite(savedW) && savedW >= MIN_WIDTH && savedW <= MAX_WIDTH) {
        sidebarWidth = Math.round(savedW);
      }
    } catch {
      // ignore storage errors
    }
  });

  function toggleCategories() {
    categoriesOpen = !categoriesOpen;
    try {
      localStorage.setItem(CAT_OPEN_KEY, String(categoriesOpen));
    } catch {
      // ignore
    }
  }

  function startResize(e: PointerEvent) {
    e.preventDefault();
    resizing = true;
    const startX = e.clientX;
    const startW = sidebarWidth;

    const onMove = (ev: PointerEvent) => {
      const next = Math.max(MIN_WIDTH, Math.min(MAX_WIDTH, Math.round(startW + (ev.clientX - startX))));
      sidebarWidth = next;
    };
    const onUp = () => {
      resizing = false;
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      try {
        localStorage.setItem(WIDTH_KEY, String(sidebarWidth));
      } catch {
        // ignore
      }
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  }

  function handleIconEnter(key: string) {
    animateSidebarIconHover(iconRefs[key], key);
  }
  function handleIconLeave(key: string) {
    animateSidebarIconLeave(iconRefs[key], key);
  }

  const showCounts = $derived(sidebarWidth >= 176);
  const iconOnly = $derived(sidebarWidth <= 118);
  const showFullDisk = $derived(sidebarWidth >= 176);
  const showShortDisk = $derived(!iconOnly && sidebarWidth < 176);

  const isDarkTheme = $derived(
    prefs.theme === 'dark' ||
      (prefs.theme === 'system' &&
        typeof window !== 'undefined' &&
        window.matchMedia('(prefers-color-scheme: dark)').matches)
  );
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
    },
    {
      id: 'active' as NavFilter,
      label: '正在下载',
      count: activeTotal,
      showCount: activeTotal > 0,
      alert: false,
    },
    {
      id: 'completed' as NavFilter,
      label: '已完成',
      count: snapshot.completedCount,
      showCount: false,
      alert: false,
    },
    {
      id: 'stopped' as NavFilter,
      label: '已暂停',
      count: stoppedTotal,
      showCount: stoppedTotal > 0,
      alert: snapshot.failedCount > 0,
    },
  ]);

  const categories: { id: Exclude<CategoryFilter, 'all'>; label: string }[] = [
    { id: 'video', label: '视频媒体' },
    { id: 'audio_image', label: '音频图片' },
    { id: 'archive', label: '压缩镜像' },
    { id: 'doc_app', label: '文档程序' },
    { id: 'bt', label: 'BT 种子' },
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
  style="width: {sidebarWidth}px;"
  class="veloce-sidebar relative shrink-0 h-full flex flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-sidebar)] select-none {resizing
    ? 'transition-none'
    : 'transition-[width] duration-150 ease-out'}"
>
  <!-- Brand Logo + Name + Spaced Version (clickable to check updates) -->
  <div
    data-tauri-drag-region
    class="pt-8 pb-5 flex items-center justify-center {iconOnly ? 'px-2' : 'px-3.5'}"
  >
    <div class="flex items-center gap-2 min-w-0" data-tauri-drag-region>
      <img
        src={isDarkTheme ? '/icons/Veloce_mark_dark.png' : '/icons/Veloce_mark_light.png'}
        alt="Veloce"
        class="w-[28px] h-[28px] object-contain shrink-0 pointer-events-none select-none"
      />
      {#if !iconOnly}
        <div class="flex items-baseline gap-1.5 min-w-0" data-tauri-drag-region>
          <span class="text-[20px] font-bold tracking-[-0.025em] text-[var(--text-primary)] leading-none truncate">
            Veloce
          </span>
          {#if sidebarWidth >= 176}
            <button
              type="button"
              onclick={() => onOpenSettings('updates')}
              title="查看更新与版本日志"
              class="relative inline-flex items-center gap-1 text-[10.5px] font-medium text-[var(--text-muted)] hover:text-[var(--text-primary)] tracking-[0.02em] leading-none whitespace-nowrap shrink-0 transition-colors cursor-pointer"
            >
              <span>v {appInfo?.version ?? '0.10.0'}</span>
              {#if hasUpdate}
                <span class="w-1.5 h-1.5 rounded-full bg-[var(--danger)]" aria-hidden="true"></span>
              {/if}
            </button>
          {/if}
        </div>
      {/if}
    </div>
  </div>

  <!-- Search Input (hidden completely in shortest icon-only mode) -->
  {#if !iconOnly}
    <div class="pb-5 px-3">
      <div class="relative">
        <Search
          size={14}
          strokeWidth={2}
          class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--text-muted)]"
        />
        <Input
          bind:el={searchInputEl}
          type="text"
          value={searchQuery}
          oninput={(e) => {
            if (activeView !== 'downloads') onViewChange('downloads');
            onSearchChange(e.currentTarget.value);
          }}
          placeholder={sidebarWidth >= 165 ? '搜索任务...' : '搜索'}
          class="h-[36px] pl-8 pr-7 rounded-full text-[12.5px] bg-[var(--bg-input)] border-[var(--border-subtle)]"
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
  {/if}

  <!-- Navigation Stream -->
  <div class="flex-1 overflow-y-auto overflow-x-hidden veloce-scroll">
    <nav class={iconOnly ? 'space-y-1' : 'space-y-1'}>
      {#each primaryNav as item (item.id)}
        {@const isActive = activeView === 'downloads' && activeFilter === item.id && activeCategory === 'all'}
        <div class="relative {iconOnly ? 'px-2' : 'px-2.5'}">
          {#if isActive}
            <span
              aria-hidden="true"
              class="absolute left-0 top-1/2 -translate-y-1/2 w-[3.5px] h-[24px] rounded-r-full bg-[var(--accent)]"
            ></span>
          {/if}
          <button
            type="button"
            title={iconOnly ? item.label : undefined}
            aria-label={item.label}
            aria-current={isActive ? 'page' : undefined}
            onmouseenter={() => handleIconEnter(item.id)}
            onmouseleave={() => handleIconLeave(item.id)}
            onclick={() => {
              onViewChange('downloads');
              onCategoryChange('all');
              onFilterChange(item.id);
            }}
            class="w-full h-[var(--nav-item-h)] rounded-[12px] flex items-center text-[13.5px] transition-colors cursor-pointer {iconOnly
              ? 'justify-center px-0'
              : 'justify-between px-2.5'} {isActive
              ? 'bg-[var(--bg-nav-active)] text-[var(--accent-ink)] font-semibold'
              : 'text-[var(--text-nav)] font-normal hover:bg-[var(--bg-nav-active)]/60 hover:text-[var(--text-primary)]'}"
          >
            <span class="flex items-center min-w-0 {iconOnly ? 'justify-center' : 'gap-2.5'}">
              <span
                bind:this={iconRefs[item.id]}
                class="inline-flex items-center justify-center shrink-0 will-change-transform {isActive
                  ? 'text-[var(--accent-ink)]'
                  : 'text-[var(--text-nav)]'}"
              >
                <SidebarIcon name={item.id} active={isActive} size={17.5} />
              </span>
              {#if !iconOnly}
                <span class="truncate">{item.label}</span>
              {/if}
            </span>
            {#if !iconOnly && showCounts && item.showCount}
              <Badge
                variant={item.alert ? 'destructive' : isActive ? 'default' : 'secondary'}
                size="xs"
                class="w-[21px] h-[21px] p-0 text-[11px] shrink-0"
              >
                {item.count}
              </Badge>
            {/if}
          </button>
        </div>
      {/each}

      <!-- Extensions & Tools Tab -->
      <div class="relative {iconOnly ? 'px-2' : 'px-2.5'}">
        {#if isExtActive}
          <span
            aria-hidden="true"
            class="absolute left-0 top-1/2 -translate-y-1/2 w-[3.5px] h-[24px] rounded-r-full bg-[var(--accent)]"
          ></span>
        {/if}
        <button
          type="button"
          title={iconOnly ? '扩展工具' : undefined}
          aria-label="扩展工具"
          aria-current={isExtActive ? 'page' : undefined}
          onmouseenter={() => handleIconEnter('extensions')}
          onmouseleave={() => handleIconLeave('extensions')}
          onclick={() => onViewChange('extensions')}
          class="w-full h-[var(--nav-item-h)] rounded-[12px] flex items-center text-[13.5px] transition-colors cursor-pointer {iconOnly
            ? 'justify-center px-0'
            : 'justify-between px-2.5'} {isExtActive
            ? 'bg-[var(--bg-nav-active)] text-[var(--accent-ink)] font-semibold'
            : 'text-[var(--text-nav)] font-normal hover:bg-[var(--bg-nav-active)]/60 hover:text-[var(--text-primary)]'}"
        >
          <span class="flex items-center min-w-0 {iconOnly ? 'justify-center' : 'gap-2.5'}">
            <span
              bind:this={iconRefs['extensions']}
              class="inline-flex items-center justify-center shrink-0 will-change-transform {isExtActive
                ? 'text-[var(--accent-ink)]'
                : 'text-[var(--text-nav)]'}"
            >
              <SidebarIcon name="extensions" active={isExtActive} size={17.5} />
            </span>
            {#if !iconOnly}
              <span class="truncate">扩展工具</span>
            {/if}
          </span>
          {#if !iconOnly && showCounts && extensionCount > 0}
            <Badge
              variant={isExtActive ? 'default' : 'secondary'}
              size="xs"
              class="w-[21px] h-[21px] p-0 text-[11px] shrink-0"
            >
              {extensionCount}
            </Badge>
          {/if}
        </button>
      </div>
    </nav>

    <!-- Collapsible Categories Section: in shortest icon-only mode, ONLY show category icons if categoriesOpen is true -->
    {#if !iconOnly || categoriesOpen}
      <div class="mt-5">
        {#if iconOnly}
          <div class="px-3 mb-2">
            <Separator />
          </div>
        {:else}
          <div class="flex items-center gap-2 px-4 mb-1.5">
            <Button
              variant="ghost"
              size="xs"
              onclick={toggleCategories}
              class="h-6 px-0 hover:bg-transparent text-[12px] font-normal text-[var(--text-secondary)] hover:text-[var(--text-primary)] gap-1 shrink-0"
            >
              <span>分类</span>
              <ChevronDown
                size={12}
                class="transition-transform duration-200 {categoriesOpen ? '' : '-rotate-90'}"
              />
            </Button>
            <Separator class="flex-1" />
          </div>
        {/if}

        {#if categoriesOpen}
          <div class={iconOnly ? 'space-y-0.5' : 'space-y-1'}>
            {#each categories as cat (cat.id)}
              {@const isSelected = activeView === 'downloads' && activeCategory === cat.id}
              <div class="relative {iconOnly ? 'px-2' : 'px-2.5'}">
                {#if isSelected}
                  <span
                    aria-hidden="true"
                    class="absolute left-0 top-1/2 -translate-y-1/2 w-[3.5px] h-[24px] rounded-r-full bg-[var(--accent)]"
                  ></span>
                {/if}
                <button
                  type="button"
                  title={iconOnly ? cat.label : undefined}
                  aria-label={cat.label}
                  aria-current={isSelected ? 'page' : undefined}
                  onmouseenter={() => handleIconEnter(`cat-${cat.id}`)}
                  onmouseleave={() => handleIconLeave(`cat-${cat.id}`)}
                  onclick={() => {
                    onViewChange('downloads');
                    onCategoryChange(isSelected ? 'all' : cat.id);
                    onFilterChange('all');
                  }}
                  class="w-full h-[var(--nav-item-h)] rounded-[12px] flex items-center text-[13.5px] transition-colors cursor-pointer {iconOnly
                    ? 'justify-center px-0'
                    : 'justify-start gap-2.5 px-2.5'} {isSelected
                    ? 'bg-[var(--bg-nav-active)] text-[var(--accent-ink)] font-semibold'
                    : 'text-[var(--text-nav)] font-normal hover:bg-[var(--bg-nav-active)]/60 hover:text-[var(--text-primary)]'}"
                >
                  <span
                    bind:this={iconRefs[`cat-${cat.id}`]}
                    class="inline-flex items-center justify-center shrink-0 will-change-transform {isSelected
                      ? 'text-[var(--accent-ink)]'
                      : 'text-[var(--text-nav)]'}"
                  >
                    <SidebarIcon name={cat.id} active={isSelected} size={17.5} />
                  </span>
                  {#if !iconOnly}
                    <span class="truncate">{cat.label}</span>
                  {/if}
                </button>
              </div>
            {/each}
          </div>
        {/if}
      </div>
    {/if}
  </div>

  <!-- Adaptive Storage Space Bar: full -> free-only -> hidden -->
  {#if showFullDisk || showShortDisk}
    <div class="px-3.5 pt-3 pb-3.5 space-y-2">
      <div class="text-[11px] font-medium text-[var(--text-primary)] tabular-nums truncate">
        {#if diskSpace && diskSpace.totalBytes > 0}
          {#if showFullDisk}
            可用 {formatStorageGb(diskSpace.freeBytes)} / {formatStorageGb(diskSpace.totalBytes)}
          {:else}
            可用 {formatStorageGb(diskSpace.freeBytes)}
          {/if}
        {:else}
          读取中…
        {/if}
      </div>
      <Progress value={diskUsedPct} variant="mono" size="sm" />
    </div>
  {/if}

  <Separator />

  <!-- Bottom Row: in iconOnly mode, theme toggle is on top and Settings is at the very bottom -->
  <div
    class="shrink-0 flex items-center {iconOnly
      ? 'flex-col-reverse py-2.5 gap-1.5 px-1'
      : 'h-[52px] px-2.5 justify-between gap-1'}"
  >
    <button
      type="button"
      title={iconOnly ? '设置' : undefined}
      aria-label="设置"
      onmouseenter={() => handleIconEnter('settings')}
      onmouseleave={() => handleIconLeave('settings')}
      onclick={() => onOpenSettings('general')}
      class="h-9 rounded-[10px] flex items-center text-[13.5px] font-medium text-[var(--text-primary)] hover:bg-[var(--bg-nav-active)]/70 transition-colors cursor-pointer {iconOnly
        ? 'w-9 justify-center'
        : 'flex-1 px-2 gap-2 justify-start min-w-0'}"
    >
      <span
        bind:this={iconRefs['settings']}
        class="inline-flex items-center justify-center shrink-0 will-change-transform"
      >
        <Settings size={16} strokeWidth={1.85} />
      </span>
      {#if !iconOnly}
        <span class="truncate">设置</span>
      {/if}
    </button>

    <div class="flex items-center gap-0.5 shrink-0 {iconOnly ? 'flex-col' : ''}">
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
      <Tooltip text={isDarkTheme ? '切换到浅色模式' : '切换到深色模式'}>
        <button
          type="button"
          onmouseenter={() => handleIconEnter('theme')}
          onmouseleave={() => handleIconLeave('theme')}
          onclick={onToggleTheme}
          aria-label="切换主题"
          class="w-9 h-9 rounded-[10px] inline-flex items-center justify-center text-[var(--text-primary)] hover:bg-[var(--bg-nav-active)]/70 transition-colors cursor-pointer"
        >
          <span
            bind:this={iconRefs['theme']}
            class="inline-flex items-center justify-center shrink-0 will-change-transform"
          >
            {#if isDarkTheme}
              <Sun size={16} strokeWidth={1.75} />
            {:else}
              <Moon size={16} strokeWidth={1.75} />
            {/if}
          </span>
        </button>
      </Tooltip>
    </div>
  </div>

  <!-- Drag Resize Handle on Right Edge -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    onpointerdown={startResize}
    title="拖动调整侧边栏宽度"
    class="group absolute top-0 -right-[3px] bottom-0 w-[6px] cursor-col-resize z-30 flex items-center justify-center"
  >
    <span
      class="w-[2px] h-16 rounded-full transition-colors duration-150 {resizing
        ? 'bg-[var(--accent)] opacity-80'
        : 'bg-[var(--accent)] opacity-0 group-hover:opacity-45'}"
    ></span>
  </div>
</aside>
