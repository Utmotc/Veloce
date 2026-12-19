<script lang="ts">
  import { Check, Sun, Moon, Monitor } from 'lucide-svelte';
  import { accents, type UiAppearance } from '../appearance.svelte';

  let { theme = $bindable(), accent = $bindable(), look = $bindable() }:
    { theme: string; accent: string; look: UiAppearance } = $props();

  const modes = [
    { id: 'light', label: '浅色', icon: Sun },
    { id: 'dark', label: '深色', icon: Moon },
    { id: 'system', label: '跟随系统', icon: Monitor },
  ];
  const choices = [
    { key: 'density', label: '布局密度', options: [['compact', '紧凑'], ['normal', '正常'], ['relaxed', '宽松']] },
    { key: 'fontScale', label: '文字大小', options: [['sm', '小'], ['md', '标准'], ['lg', '大']] },
    { key: 'surfaceStyle', label: '界面质感', options: [['solid', '纯色'], ['glass', '毛玻璃']] },
  ] as const;
</script>

<div class="mode-grid" role="group" aria-label="明暗模式">
  {#each modes as mode}
    {@const Icon = mode.icon}
    <button class="mode" aria-pressed={theme === mode.id} onclick={() => theme = mode.id}>
      <span class="picture {mode.id}" aria-hidden="true">
        <span class="rail"></span>
        <span class="mock-task"></span>
      </span>
      <span class="mode-name"><Icon size={14} />{mode.label}
        {#if theme === mode.id}<Check size={14} strokeWidth={2.6} class="ml-auto" />{/if}
      </span>
    </button>
  {/each}
</div>
<div class="option colors">
  <span>主题色<small>{accents.find(a => a.id === accent)?.label}</small></span>
  <div class="swatches" role="group" aria-label="主题色">
    {#each accents as color}
      <button class="swatch" style:--chip={color.color} aria-label={color.label}
        aria-pressed={accent === color.id} title={color.label} onclick={() => accent = color.id}>
        {#if accent === color.id}<Check size={14} strokeWidth={2.8} />{/if}
      </button>
    {/each}
  </div>
</div>
<div>
  {#each choices as choice}
    <div class="option">
      {choice.label}
      <div class="segments" role="group" aria-label={choice.label}>
        {#each choice.options as opt}
          <button aria-pressed={look[choice.key] === opt[0]}
            onclick={() => look = { ...look, [choice.key]: opt[0] }}>{opt[1]}</button>
        {/each}
      </div>
    </div>
  {/each}
</div>

<style>
  button {cursor:pointer; transition:background 160ms, color 160ms, border-color 160ms, box-shadow 160ms}
  .mode-grid {display:grid; grid-template-columns:repeat(3, minmax(0, 1fr)); gap:12px}
  .mode {padding:5px; border:1px solid var(--border-strong); border-radius:13px; background:var(--bg-surface)}
  .mode:hover {border-color:var(--accent)}
  .mode[aria-pressed=true] {border-color:var(--accent); box-shadow:0 0 0 2px var(--accent-border); color:var(--accent-ink)}
  .mode-name {display:flex; align-items:center; gap:7px; padding:9px 6px 4px; font-size:.96rem; font-weight:600}
  .picture {display:block; position:relative; height:67px; border-radius:8px; overflow:hidden; background:#edf0f5; color:#222630}
  .dark {background:#212431; color:#eef2fc}
  .system {background:linear-gradient(105deg,#edf0f5 49.5%,#212431 50%); color:#6b7280}
  .rail {position:absolute; inset:0 72% 0 0; background:currentColor; opacity:.065}
  .rail:before,.mock-task:before,.mock-task:after {content:''; position:absolute; height:4px; border-radius:4px}
  .rail:before {top:14px; left:18%; width:62%; background:currentColor; box-shadow:0 10px currentColor,0 20px currentColor}
  .mock-task {position:absolute; left:34%; right:6%; top:14%; height:47%; border-radius:6px; background:#ffffffdb; box-shadow:0 38px #ffffff9e}
  .dark .mock-task {background:#383d4c; box-shadow:0 38px #383d4c}
  .system .mock-task {background:linear-gradient(105deg,#fff 24%,#383d4c 25%); box-shadow:none}
  .mock-task:before {top:26%; left:9%; width:46%; background:currentColor; opacity:.65}
  .mock-task:after {top:61%; left:9%; width:82%; background:linear-gradient(90deg,var(--accent) 65%,#9196a44d 65%)}
  :global([data-accent="zinc"]) .dark .mock-task:after {background:linear-gradient(90deg,#eee 65%,#9196a44d 65%)}
  :global([data-accent="zinc"]) .light .mock-task:after {background:linear-gradient(90deg,#222 65%,#9196a44d 65%)}
  @media (max-height:645px) {
    .picture {height:52px}
    div.option {min-height:48px}
  }
  .option {display:flex; justify-content:space-between; align-items:center; min-height:57px; font-size:1rem; font-weight:500}
  .option + .option {border-top:1px solid var(--border-subtle)}
  .colors {border-bottom:1px solid var(--border-subtle); padding-bottom:9px}
  small {color:var(--text-secondary); margin-left:10px; font-size:.9rem}
  .swatches {display:flex; gap:14px; padding-right:4px}
  .swatch {display:grid; place-items:center; border-radius:50%; width:24px; height:24px; color:white; background:var(--chip); box-shadow:inset 0 0 0 1px #ffffff2e}
  .swatch[aria-pressed=true],.swatch:hover {outline:2px solid var(--chip); outline-offset:3px}
  :global(.dark) .swatch[aria-pressed=true] {outline-color:var(--accent-ink)}
  .segments {display:flex; width:262px; background:var(--bg-pill); border-radius:10px; padding:3px}
  .segments button {flex:1; font-size:.95rem; border-radius:8px; color:var(--text-secondary); height:29px}
  .segments button:hover {color:var(--text-primary)}
  .segments button[aria-pressed=true] {background:var(--bg-surface); color:var(--accent-ink); box-shadow:0 1px 4px #10162a21; font-weight:700}
</style>
