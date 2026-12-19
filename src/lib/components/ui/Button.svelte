<script lang="ts">
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import { Button as BitsButton } from 'bits-ui';
  import { tv, type VariantProps } from 'tailwind-variants';
  import { cn } from './utils';

  const buttonVariants = tv({
    base: 'inline-flex items-center justify-center font-medium whitespace-nowrap transition-all duration-150 cursor-pointer active:scale-[0.97] focus-visible:outline-none focus-visible:ring-[3px] focus-visible:ring-[var(--ring-focus)] disabled:opacity-45 disabled:pointer-events-none select-none shrink-0',
    variants: {
      variant: {
        primary:
          'bg-[var(--accent)] text-[var(--accent-fg)] border border-[var(--accent)] shadow-[0_1px_2px_rgba(0,0,0,0.12)] hover:bg-[var(--accent-hover)] hover:border-[var(--accent-hover)]',
        outline:
          'bg-[var(--bg-surface)] text-[var(--text-primary)] border border-[var(--border-btn)] shadow-[0_1px_2px_rgba(15,23,42,0.03)] hover:bg-[#f6f7f9] hover:border-[#d1d5db] dark:hover:bg-white/8 dark:hover:border-white/20',
        secondary:
          'bg-[var(--bg-pill)] text-[var(--text-nav)] border border-transparent hover:bg-[#e8eaef] hover:text-[var(--text-primary)] dark:hover:bg-white/12',
        ghost:
          'bg-transparent text-[var(--text-secondary)] border border-transparent hover:bg-[var(--bg-nav-active)] hover:text-[var(--text-primary)]',
        destructive:
          'bg-[#ef4444] text-white border border-[#dc2626] shadow-[0_1px_2px_rgba(220,38,38,0.2)] hover:bg-[#dc2626]',
        'destructive-outline':
          'bg-[var(--danger-soft)] text-[var(--danger)] border border-[var(--danger-border)] hover:bg-red-500/15',
      },
      size: {
        xs: 'h-7 px-3 rounded-full text-[11.5px] gap-1',
        sm: 'h-[34px] px-4 rounded-full text-[12.5px] gap-1.5',
        default: 'h-9 px-4 rounded-full text-[12.5px] gap-1.5',
        'icon-xs': 'h-7 w-7 rounded-full p-0',
        'icon-sm': 'h-8 w-8 rounded-full p-0',
        icon: 'h-9 w-9 rounded-full p-0',
      },
    },
    defaultVariants: {
      variant: 'outline',
      size: 'sm',
    },
  });

  type Variants = VariantProps<typeof buttonVariants>;

  interface Props extends Omit<HTMLButtonAttributes, 'class'> {
    variant?: Variants['variant'];
    size?: Variants['size'];
    class?: string;
    ariaLabel?: string;
    children?: Snippet;
  }

  let {
    type = 'button',
    variant = 'outline',
    size = 'sm',
    disabled = false,
    class: className = '',
    title,
    ariaLabel,
    children,
    ...rest
  }: Props = $props();
</script>

<BitsButton.Root
  {type}
  {disabled}
  {title}
  aria-label={ariaLabel ?? rest['aria-label']}
  class={cn(buttonVariants({ variant, size }), className)}
  {...rest}
>
  {@render children?.()}
</BitsButton.Root>
