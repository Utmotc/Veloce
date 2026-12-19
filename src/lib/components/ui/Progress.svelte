<script lang="ts">
  import { Progress as BitsProgress } from 'bits-ui';
  import { cn } from './utils';

  export interface ProgressSegment {
    idx: number;
    leftPct: number;
    widthPct: number;
  }

  interface Props {
    value: number;
    max?: number;
    variant?: 'mono' | 'default' | 'success' | 'warning' | 'destructive' | 'muted';
    size?: 'sm' | 'default' | 'lg';
    shimmer?: boolean;
    glow?: boolean;
    segments?: ProgressSegment[];
    title?: string;
    class?: string;
  }

  let {
    value,
    max = 100,
    variant = 'mono',
    size = 'default',
    shimmer = false,
    glow = false,
    segments,
    title,
    class: className = '',
  }: Props = $props();

  const pct = $derived(
    max > 0 ? Math.max(0, Math.min(100, (value / max) * 100)) : 0
  );

  // Strict integer pixel heights so all bars render at 100% identical thickness on every DPI
  const heightClass = $derived(
    size === 'sm' ? 'h-[4px]' : size === 'lg' ? 'h-[7px]' : 'h-[6px]'
  );

  const barClass = $derived.by(() => {
    switch (variant) {
      case 'success':
        return 'bg-[#22c55e]';
      case 'warning':
        return 'bg-[#f59e0b]';
      case 'destructive':
        return 'bg-[#ef4444]';
      case 'muted':
        return 'bg-[#9ca3af] dark:bg-white/35';
      case 'default':
      case 'mono':
      default:
        return glow
          ? 'bg-[var(--accent)] shadow-[0_1px_10px_var(--accent-glow)]'
          : 'bg-[var(--accent)]';
    }
  });
</script>

<BitsProgress.Root
  value={Math.round(pct)}
  max={100}
  {title}
  class={cn(
    'relative w-full overflow-hidden rounded-full bg-[#e8eaee] dark:bg-white/10 shadow-[inset_0_1px_2px_rgba(15,23,42,0.06)]',
    heightClass,
    className
  )}
>
  {#if segments && segments.length > 1}
    {#each segments as seg (seg.idx)}
      <div
        class={cn(
          'absolute top-0 bottom-0 transition-all duration-300 ease-out rounded-full overflow-hidden',
          barClass,
          shimmer && variant !== 'muted' && 'progress-shimmer'
        )}
        style="left: {seg.leftPct.toFixed(3)}%; width: {seg.widthPct.toFixed(3)}%;"
      ></div>
    {/each}
  {:else}
    <div
      class={cn(
        'relative h-full rounded-full transition-all duration-300 ease-out overflow-hidden',
        barClass,
        shimmer && variant !== 'muted' && 'progress-shimmer'
      )}
      style="width: {pct.toFixed(2)}%;"
    >
      {#if glow && pct > 2}
        <span
          aria-hidden="true"
          class="pointer-events-none absolute right-0 top-0 bottom-0 w-3.5 rounded-full bg-gradient-to-r from-transparent to-white/60 blur-[1px]"
        ></span>
      {/if}
    </div>
  {/if}
</BitsProgress.Root>
