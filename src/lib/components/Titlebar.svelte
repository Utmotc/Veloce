<script lang="ts">
  import { getCurrentWindow } from '@tauri-apps/api/window';
  import { isTauriRuntime } from '../api';
  import { Minus, Square, Copy, X } from 'lucide-svelte';

  let maximized = $state(false);
  let hoveringControls = $state(false);

  async function syncMaximized() {
    if (!isTauriRuntime()) return;
    try {
      maximized = await getCurrentWindow().isMaximized();
    } catch {
      maximized = false;
    }
  }

  $effect(() => {
    syncMaximized();
  });

  async function minimizeWin() {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().minimize();
  }

  async function toggleMaxWin() {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    await win.toggleMaximize();
    maximized = await win.isMaximized();
  }

  async function closeWin() {
    if (!isTauriRuntime()) return;
    await getCurrentWindow().close();
  }
</script>

<!-- Inline window controls: Minimize · Maximize · Close, mathematically centered icons + elastic hover & press animations -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="inline-flex items-center gap-[10px] shrink-0 select-none"
  data-tauri-drag-region="false"
  onmouseenter={() => (hoveringControls = true)}
  onmouseleave={() => (hoveringControls = false)}
>
  <!-- Minimize (Yellow) -->
  <button
    type="button"
    onclick={minimizeWin}
    class="relative w-[16px] h-[16px] rounded-full shrink-0 bg-[#febc2e] hover:bg-[#f2ae1c] text-[#6b4700] transition-all duration-150 ease-[cubic-bezier(0.22,1.18,0.36,1)] hover:scale-[1.18] hover:shadow-[0_0_0_3px_rgba(254,188,46,0.28)] active:scale-[0.86] cursor-pointer focus-visible:outline-none"
    title="最小化"
    aria-label="最小化"
  >
    <Minus
      size={10}
      strokeWidth={2.8}
      class="pointer-events-none absolute inset-0 m-auto transition-all duration-150 {hoveringControls
        ? 'opacity-100 scale-100'
        : 'opacity-0 scale-75'}"
    />
  </button>

  <!-- Maximize / Restore (Green) -->
  <button
    type="button"
    onclick={toggleMaxWin}
    class="relative w-[16px] h-[16px] rounded-full shrink-0 bg-[#28c840] hover:bg-[#1eb836] text-[#0b4f16] transition-all duration-150 ease-[cubic-bezier(0.22,1.18,0.36,1)] hover:scale-[1.18] hover:shadow-[0_0_0_3px_rgba(40,200,64,0.26)] active:scale-[0.86] cursor-pointer focus-visible:outline-none"
    title={maximized ? '还原' : '最大化'}
    aria-label={maximized ? '还原' : '最大化'}
  >
    {#if maximized}
      <Copy
        size={8}
        strokeWidth={2.6}
        class="pointer-events-none absolute inset-0 m-auto transition-all duration-150 {hoveringControls
          ? 'opacity-100 scale-100'
          : 'opacity-0 scale-75'}"
      />
    {:else}
      <Square
        size={8}
        strokeWidth={2.6}
        class="pointer-events-none absolute inset-0 m-auto transition-all duration-150 {hoveringControls
          ? 'opacity-100 scale-100'
          : 'opacity-0 scale-75'}"
      />
    {/if}
  </button>

  <!-- Close (Red) -->
  <button
    type="button"
    onclick={closeWin}
    class="relative w-[16px] h-[16px] rounded-full shrink-0 bg-[#ff5f57] hover:bg-[#ef4b43] text-[#6b0d09] transition-all duration-150 ease-[cubic-bezier(0.22,1.18,0.36,1)] hover:scale-[1.18] hover:shadow-[0_0_0_3px_rgba(255,95,87,0.28)] active:scale-[0.86] cursor-pointer focus-visible:outline-none"
    title="关闭"
    aria-label="关闭"
  >
    <X
      size={10}
      strokeWidth={2.8}
      class="pointer-events-none absolute inset-0 m-auto transition-all duration-150 {hoveringControls
        ? 'opacity-100 scale-100'
        : 'opacity-0 scale-75'}"
    />
  </button>
</div>
