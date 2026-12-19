<script lang="ts">
  import { Select as BitsSelect } from 'bits-ui';
  import { ChevronDown, Check } from 'lucide-svelte';
  import { cn } from './utils';

  export interface SelectOption {
    value: string;
    label: string;
    disabled?: boolean;
  }

  interface Props {
    value?: string;
    options: SelectOption[];
    placeholder?: string;
    disabled?: boolean;
    size?: 'xs' | 'sm' | 'default';
    class?: string;
    onValueChange?: (val: string) => void;
  }

  let {
    value = $bindable(''),
    options,
    placeholder = '请选择…',
    disabled = false,
    size = 'default',
    class: className = '',
    onValueChange,
  }: Props = $props();

  const selectedLabel = $derived(
    options.find((o) => o.value === value)?.label ?? ''
  );

  const heightClass = $derived(
    size === 'xs'
      ? 'h-7 px-2 rounded-[7px] text-[11.5px]'
      : size === 'sm'
        ? 'h-8 px-2.5 rounded-[8px] text-[12px]'
        : 'h-9 px-3 rounded-[9px] text-[12.5px]'
  );
</script>

<BitsSelect.Root
  type="single"
  {value}
  items={options}
  {disabled}
  onValueChange={(v) => {
    value = v;
    onValueChange?.(v);
  }}
>
  <BitsSelect.Trigger
    class={cn(
      'inline-flex w-full items-center justify-between gap-2 border border-[var(--border-btn)] bg-[var(--bg-input)] text-[var(--text-primary)] transition-all cursor-pointer focus-visible:outline-none focus-visible:border-[#111111] dark:focus-visible:border-white/50 focus-visible:ring-[3px] focus-visible:ring-[var(--ring-focus)] hover:border-[var(--border-strong)] disabled:opacity-50 disabled:cursor-not-allowed',
      heightClass,
      className
    )}
  >
    <span class={cn('truncate text-left', !selectedLabel && 'text-[var(--text-muted)]')}>
      {selectedLabel || placeholder}
    </span>
    <ChevronDown size={13.5} class="shrink-0 text-[var(--text-muted)]" />
  </BitsSelect.Trigger>

  <BitsSelect.Portal>
    <BitsSelect.Content
      sideOffset={6}
      class="bits-popover-content z-[110] min-w-[var(--bits-select-anchor-width)] max-h-[280px] overflow-hidden rounded-2xl border border-black/[0.08] dark:border-white/[0.12] bg-[var(--bg-elevated)] p-2 shadow-[0_18px_44px_-10px_rgba(15,23,42,0.2)] dark:shadow-[0_18px_44px_-10px_rgba(0,0,0,0.65)] outline-none"
    >
      <BitsSelect.Viewport class="max-h-[260px] overflow-y-auto veloce-scroll space-y-1">
        {#each options as opt (opt.value)}
          <BitsSelect.Item
            value={opt.value}
            label={opt.label}
            disabled={opt.disabled}
            class="flex items-center justify-between gap-3 rounded-[10px] px-3 py-2.5 text-[12.5px] text-[var(--text-primary)] outline-none cursor-pointer transition-colors data-[highlighted]:bg-[var(--bg-nav-active)] data-[selected]:font-semibold data-[selected]:text-[var(--accent)] data-[disabled]:opacity-45 data-[disabled]:pointer-events-none"
          >
            {#snippet children({ selected })}
              <span class="truncate">{opt.label}</span>
              {#if selected}
                <Check size={13} strokeWidth={2.5} class="shrink-0 text-[var(--accent)]" />
              {/if}
            {/snippet}
          </BitsSelect.Item>
        {/each}
      </BitsSelect.Viewport>
    </BitsSelect.Content>
  </BitsSelect.Portal>
</BitsSelect.Root>
