<script lang="ts">
  import { Switch as BitsSwitch } from 'bits-ui';

  interface Props {
    checked?: boolean;
    disabled?: boolean;
    ariaLabel?: string;
    onCheckedChange?: (checked: boolean) => void;
  }

  let {
    checked = $bindable(false),
    disabled = false,
    ariaLabel,
    onCheckedChange,
  }: Props = $props();
</script>

<BitsSwitch.Root
  bind:checked
  {disabled}
  aria-label={ariaLabel}
  onCheckedChange={(v) => onCheckedChange?.(v)}
  class="peer inline-flex h-[21px] w-[36px] shrink-0 cursor-pointer items-center rounded-full border border-black/5 dark:border-white/10 shadow-[inset_0_1px_2px_rgba(15,23,42,0.1)] transition-all duration-200 focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-[var(--ring-focus)] disabled:cursor-not-allowed disabled:opacity-45 bg-[#dfe2e7] dark:bg-white/15 data-[state=checked]:bg-[var(--accent)]"
>
  <BitsSwitch.Thumb
    class="pointer-events-none block h-[16px] w-[16px] rounded-full bg-[var(--accent-fg)] shadow-[0_1px_3px_rgba(15,23,42,0.28)] transition-transform duration-200 ease-[cubic-bezier(0.22,1.18,0.36,1)] translate-x-[2px] data-[state=checked]:translate-x-[17px]"
  />
</BitsSwitch.Root>
