<script lang="ts">
  import { onMount } from 'svelte';
  import { animate } from 'animejs';
  import { api } from '../api';
  import type { ContextMenuItem, ContextMenuPayload } from '../types';
  import {
    Check,
    Circle,
    ExternalLink,
    EyeOff,
    Minus,
    PanelBottom,
    Pause,
    PictureInPicture2,
    Play,
    Power,
    Trash2,
  } from 'lucide-svelte';

  let payload = $state<ContextMenuPayload | null>(null);
  let themePref = $state<string>('light');
  let menuEl = $state<HTMLDivElement | null>(null);
  const systemTheme = window.matchMedia('(prefers-color-scheme: dark)');
  let systemDark = $state(systemTheme.matches);
  const isDark = $derived(themePref === 'dark' || (themePref === 'system' && systemDark));

  function playOpenAnim() {
    if (!menuEl) return;
    animate(menuEl, {
      opacity: [0, 1],
      scale: [0.95, 1],
      translateY: [-4, 0],
      duration: 180,
      ease: 'outExpo',
    });
  }

  onMount(() => {
    document.documentElement.classList.add('context-menu-window');
    const syncSystemTheme = () => {
      systemDark = systemTheme.matches;
    };
    systemTheme.addEventListener('change', syncSystemTheme);

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        void api.hideContextMenu();
      }
    };
    const refreshPayload = async () => {
      try {
        const latest = await api.getContextMenuPayload();
        if (latest) {
          payload = latest;
        }
      } catch {
        // ignore
      }
    };
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('focus', refreshPayload);

    let unlistenOpen: (() => void) | null = null;
    let unlistenPrefs: (() => void) | null = null;

    (async () => {
      try {
        const [initialPayload, prefs] = await Promise.all([
          api.getContextMenuPayload(),
          api.getPreferences(),
        ]);
        themePref = prefs.theme;
        if (initialPayload) {
          payload = initialPayload;
          queueMicrotask(playOpenAnim);
        }
      } catch {
        // ignore initial fetch errors
      }
      unlistenOpen = await api.listenContextMenuOpen((next) => {
        payload = next;
        queueMicrotask(playOpenAnim);
      });
      unlistenPrefs = await api.listenPreferencesUpdated((p) => {
        themePref = p.theme;
      });
    })();

    return () => {
      systemTheme.removeEventListener('change', syncSystemTheme);
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('focus', refreshPayload);
      if (unlistenOpen) unlistenOpen();
      if (unlistenPrefs) unlistenPrefs();
    };
  });

  async function pickItem(item: ContextMenuItem) {
    if (!item.enabled || item.separator) return;
    try {
      await api.executeContextMenuAction(item.id);
    } catch {
      void api.hideContextMenu();
    }
  }
</script>

<div class="w-screen h-screen p-2.5 bg-transparent overflow-hidden select-none">
  {#if payload}
    <div
      bind:this={menuEl}
      role="menu"
      class="w-full h-full p-1.5 rounded-[18px] border backdrop-blur-2xl flex flex-col justify-start shadow-[0_4px_12px_rgba(15,23,42,0.18),0_1px_3px_rgba(15,23,42,0.08)] {isDark
        ? 'bg-[#141720]/90 border-white/14 text-slate-100'
        : 'bg-white/92 border-slate-900/12 text-slate-900'}"
    >
      {#each payload.items as entry, idx (entry.separator ? `sep-${idx}` : entry.id)}
        {#if entry.separator}
          <div
            class="my-[5px] mx-2.5 h-px shrink-0 {isDark ? 'bg-white/10' : 'bg-slate-900/8'}"
            role="separator"
          ></div>
        {:else}
          <button
            type="button"
            role="menuitem"
            disabled={!entry.enabled}
            onclick={() => pickItem(entry)}
            class="w-full h-[36px] px-2.5 rounded-[12px] flex items-center justify-between gap-2 text-[12.5px] font-medium transition-colors shrink-0 {entry.enabled
              ? entry.danger
                ? isDark
                  ? 'text-rose-400 hover:bg-rose-500/16 cursor-pointer'
                  : 'text-rose-600 hover:bg-rose-500/10 cursor-pointer'
                : isDark
                  ? 'text-slate-100 hover:bg-white/10 cursor-pointer'
                  : 'text-slate-800 hover:bg-slate-900/6 cursor-pointer'
              : 'opacity-40 cursor-not-allowed'}"
          >
            <span class="flex items-center gap-2 min-w-0">
              <span class="w-4 h-4 inline-flex items-center justify-center shrink-0 opacity-80">
                {#if entry.icon === 'external'}
                  <ExternalLink size={13.5} strokeWidth={1.85} />
                {:else if entry.icon === 'pause'}
                  <Pause size={13.5} strokeWidth={1.85} />
                {:else if entry.icon === 'play'}
                  <Play size={13.5} strokeWidth={1.85} />
                {:else if entry.icon === 'trash'}
                  <Trash2 size={13.5} strokeWidth={1.85} />
                {:else if entry.icon === 'orb'}
                  <PictureInPicture2 size={13.5} strokeWidth={1.85} />
                {:else if entry.icon === 'bar'}
                  <Minus size={14} strokeWidth={2.2} />
                {:else if entry.icon === 'circle'}
                  <Circle size={13} strokeWidth={1.9} />
                {:else if entry.icon === 'taskbar'}
                  <PanelBottom size={13.5} strokeWidth={1.85} />
                {:else if entry.icon === 'eyeoff'}
                  <EyeOff size={13.5} strokeWidth={1.85} />
                {:else if entry.icon === 'power'}
                  <Power size={13.5} strokeWidth={1.9} />
                {/if}
              </span>
              <span class="truncate">{entry.label}</span>
            </span>
            {#if entry.checked}
              <Check size={13.5} strokeWidth={2.5} class="shrink-0 text-[#2563eb]" />
            {/if}
          </button>
        {/if}
      {/each}
    </div>
  {/if}
</div>
