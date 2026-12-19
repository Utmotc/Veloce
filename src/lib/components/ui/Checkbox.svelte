<script lang="ts">
  import { Checkbox as BitsCheckbox } from 'bits-ui';
  import { Check } from 'lucide-svelte';
  import { cn } from './utils';

  interface Props {
    checked?: boolean;
    disabled?: boolean;
    ariaLabel?: string;
    class?: string;
    onCheckedChange?: (checked: boolean) => void;
  }

  let {
    checked = $bindable(false),
    disabled = false,
    ariaLabel,
    class: className = '',
    onCheckedChange,
  }: Props = $props();
</script>

<BitsCheckbox.Root
  bind:checked
  {disabled}
  aria-label={ariaLabel}
  onCheckedChange={(v) => onCheckedChange?.(v)}
  class={cn(
    'h-4 w-4 shrink-0 rounded-[5px] border border-[var(--border-strong)] bg-[var(--bg-surface)] shadow-[0_1px_2px_rgba(15,23,42,0.04)] inline-flex items-center justify-center transition-all duration-150 cursor-pointer text-[var(--accent-fg)] data-[state=checked]:bg-[var(--accent)] data-[state=checked]:border-[var(--accent)] focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-[var(--ring-focus)] disabled:opacity-45 disabled:pointer-events-none',
    className
  )}
>
  {#snippet children({ checked: isChecked })}
    {#if isChecked}
      <Check size={11} strokeWidth={3} />
    {/if}
  {/snippet}
</BitsCheckbox.Root>
