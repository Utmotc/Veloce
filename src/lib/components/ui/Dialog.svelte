<script lang="ts">
  import type { Snippet } from 'svelte';
  import { Dialog as BitsDialog } from 'bits-ui';
  import { cn } from './utils';

  interface Props {
    open?: boolean;
    onClose: () => void;
    maxWidth?: string;
    class?: string;
    children?: Snippet;
  }

  let {
    open = true,
    onClose,
    maxWidth = 'max-w-[540px]',
    class: className = '',
    children,
  }: Props = $props();
</script>

<BitsDialog.Root
  {open}
  onOpenChange={(next) => {
    if (!next) onClose();
  }}
>
  <BitsDialog.Portal>
    <BitsDialog.Overlay
      class="bits-dialog-overlay fixed inset-0 z-[90] bg-slate-950/35 dark:bg-black/60 backdrop-blur-[3px]"
    />
    <BitsDialog.Content
      onInteractOutside={(event) => {
        if (event.target instanceof Element && event.target.closest('[data-sonner-toast]')) {
          event.preventDefault();
        }
      }}
      class={cn(
        'bits-dialog-content fixed inset-0 m-auto z-[95] h-fit max-h-[calc(100vh-2.5rem)] w-[calc(100vw-2rem)] rounded-2xl border border-black/[0.06] dark:border-white/[0.08] bg-[var(--bg-elevated)] shadow-[var(--shadow-modal)] overflow-hidden outline-none',
        maxWidth,
        className
      )}
    >
      {@render children?.()}
    </BitsDialog.Content>
  </BitsDialog.Portal>
</BitsDialog.Root>
