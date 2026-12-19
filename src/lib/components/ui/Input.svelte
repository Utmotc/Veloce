<script lang="ts">
  import type { HTMLInputAttributes } from 'svelte/elements';
  import { cn } from './utils';

  interface Props extends Omit<HTMLInputAttributes, 'class' | 'value'> {
    value?: string | number;
    el?: HTMLInputElement | null;
    class?: string;
  }

  let {
    value = $bindable(''),
    el = $bindable<HTMLInputElement | null>(null),
    type = 'text',
    class: className = '',
    ...rest
  }: Props = $props();
</script>

<input
  bind:this={el}
  bind:value
  {type}
  class={cn(
    'h-9 w-full rounded-[10px] border border-[var(--border-btn)] bg-[var(--bg-input)] px-3 text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] transition-all select-text focus-visible:outline-none focus-visible:border-[#111111] dark:focus-visible:border-white/50 focus-visible:ring-[3px] focus-visible:ring-[var(--ring-focus)] disabled:opacity-50 disabled:cursor-not-allowed',
    className
  )}
  {...rest}
/>
