<script lang="ts">
  import { Slider as BitsSlider } from 'bits-ui';
  import { cn } from './utils';

  interface Props {
    value?: number;
    min?: number;
    max?: number;
    step?: number;
    disabled?: boolean;
    class?: string;
    onValueChange?: (v: number) => void;
  }

  let {
    value = $bindable(1),
    min = 0,
    max = 100,
    step = 1,
    disabled = false,
    class: className = '',
    onValueChange,
  }: Props = $props();
</script>

<BitsSlider.Root
  type="single"
  bind:value
  {min}
  {max}
  {step}
  {disabled}
  onValueChange={(v) => onValueChange?.(v)}
  class={cn(
    'relative flex w-full touch-none select-none items-center py-1.5 cursor-pointer data-[disabled]:opacity-45 data-[disabled]:pointer-events-none',
    className
  )}
>
  {#snippet children({ thumbItems })}
    <span
      class="relative h-[5px] w-full grow overflow-hidden rounded-full bg-[#e5e7eb] dark:bg-white/15"
    >
      <BitsSlider.Range
        class="absolute h-full rounded-full bg-[var(--accent)]"
      />
    </span>
    {#each thumbItems as thumb (thumb.index)}
      <BitsSlider.Thumb
        index={thumb.index}
        class="block h-[15px] w-[15px] rounded-full bg-white border-2 border-[var(--accent)] shadow-[0_1px_4px_rgba(15,23,42,0.22)] transition-transform duration-150 hover:scale-110 focus-visible:outline-none focus-visible:ring-4 focus-visible:ring-[var(--ring-focus)] cursor-grab active:cursor-grabbing active:scale-105"
      />
    {/each}
  {/snippet}
</BitsSlider.Root>
