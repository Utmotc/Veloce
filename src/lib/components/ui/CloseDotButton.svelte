<script lang="ts">
  import { X } from 'lucide-svelte';

  interface Props {
    onclick: () => void;
    disabled?: boolean;
    title?: string;
    ariaLabel?: string;
    class?: string;
  }

  let {
    onclick,
    disabled = false,
    title = '关闭',
    ariaLabel = '关闭',
    class: className = '',
  }: Props = $props();
</script>

<button
  type="button"
  {onclick}
  {disabled}
  class="group relative w-[16px] h-[16px] rounded-full shrink-0 bg-[#ff5f57] hover:bg-[#ef4b43] text-[#6b0d09] transition-all duration-150 ease-[cubic-bezier(0.22,1.18,0.36,1)] hover:scale-[1.18] hover:shadow-[0_0_0_3px_rgba(255,95,87,0.28)] active:scale-[0.86] disabled:opacity-50 disabled:cursor-not-allowed cursor-pointer focus-visible:outline-none {className}"
  {title}
  aria-label={ariaLabel}
>
  <X
    size={10}
    strokeWidth={2.8}
    class="pointer-events-none absolute inset-0 m-auto transition-all duration-150 opacity-0 scale-75 group-hover:opacity-100 group-hover:scale-100 group-focus-visible:opacity-100 group-focus-visible:scale-100"
  />
</button>
