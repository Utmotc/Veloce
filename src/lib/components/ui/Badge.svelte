<script lang="ts">
  import type { Snippet } from 'svelte';
  import { tv, type VariantProps } from 'tailwind-variants';
  import { cn } from './utils';

  const badgeVariants = tv({
    base: 'inline-flex items-center justify-center gap-1 rounded-full font-medium whitespace-nowrap tabular-nums leading-none select-none shrink-0',
    variants: {
      variant: {
        default:
          'bg-[var(--bg-surface)] text-[var(--text-primary)] border border-[var(--border-btn)] shadow-[0_1px_2px_rgba(15,23,42,0.04)]',
        primary:
          'bg-[var(--accent)] text-[var(--accent-fg)] border border-transparent font-semibold',
        soft:
          'bg-[var(--accent-soft)] text-[var(--accent)] border border-[var(--accent-border)]',
        secondary:
          'bg-[#f1f2f4] dark:bg-white/10 text-[var(--text-primary)] border border-transparent font-semibold',
        success:
          'bg-[var(--success-soft)] text-[#16a34a] dark:text-[#4ade80] border border-emerald-500/20',
        warning:
          'bg-[var(--warning-soft)] text-[var(--warning)] border border-amber-500/25',
        destructive:
          'bg-[var(--danger-soft)] text-[var(--danger)] border border-[var(--danger-border)] font-semibold',
      },
      size: {
        xs: 'min-w-[20px] h-[20px] px-1.5 text-[11px]',
        sm: 'h-5 px-2 text-[11px]',
      },
    },
    defaultVariants: {
      variant: 'default',
      size: 'xs',
    },
  });

  type Variants = VariantProps<typeof badgeVariants>;

  interface Props {
    variant?: Variants['variant'];
    size?: Variants['size'];
    class?: string;
    title?: string;
    children?: Snippet;
  }

  let {
    variant = 'default',
    size = 'xs',
    class: className = '',
    title,
    children,
  }: Props = $props();
</script>

<span {title} class={cn(badgeVariants({ variant, size }), className)}>
  {@render children?.()}
</span>
