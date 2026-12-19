<script lang="ts">
  import type { HTMLTextareaAttributes } from 'svelte/elements';
  import { cn } from './utils';

  interface Props extends Omit<HTMLTextareaAttributes, 'class' | 'value'> {
    value?: string;
    class?: string;
  }

  let {
    value = $bindable(''),
    rows = 3,
    class: className = '',
    ...rest
  }: Props = $props();
</script>

<textarea
  bind:value
  {rows}
  class={cn(
    'w-full rounded-[10px] border border-[var(--border-btn)] bg-[var(--bg-input)] px-3 py-2 text-[12.5px] text-[var(--text-primary)] placeholder:text-[var(--text-muted)] shadow-[0_1px_2px_rgba(15,23,42,0.03)] transition-all select-text focus-visible:outline-none focus-visible:border-[#3b82f6] focus-visible:ring-[3px] focus-visible:ring-[var(--ring-focus)] disabled:opacity-50 disabled:cursor-not-allowed resize-none dark:shadow-[inset_0_1px_2px_rgba(0,0,0,0.2)]',
    className
  )}
  {...rest}
></textarea>
