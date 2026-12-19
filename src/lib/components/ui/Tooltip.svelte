<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Tooltip as BitsTooltip } from 'bits-ui';

  interface Props {
    text: string;
    side?: 'top' | 'bottom' | 'left' | 'right';
    children: Snippet;
  }

  let { text, side = 'top', children }: Props = $props();
</script>

<BitsTooltip.Root>
  <BitsTooltip.Trigger>
    {#snippet child({ props })}
      <span {...props} class="inline-flex">
        {@render children()}
      </span>
    {/snippet}
  </BitsTooltip.Trigger>
  <BitsTooltip.Portal>
    <BitsTooltip.Content
      {side}
      sideOffset={6}
      class="bits-popover-content z-[120] rounded-lg px-2.5 py-1 text-[11px] font-medium bg-slate-900 text-white dark:bg-slate-100 dark:text-slate-900 shadow-lg pointer-events-none"
    >
      {text}
    </BitsTooltip.Content>
  </BitsTooltip.Portal>
</BitsTooltip.Root>
