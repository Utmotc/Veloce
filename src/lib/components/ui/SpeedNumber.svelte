<script lang="ts">
  import NumberFlow from '@number-flow/svelte';

  interface Props {
    bps?: number;
    percent?: number;
    mode?: 'speed' | 'percent';
    class?: string;
  }

  let { bps = 0, percent = 0, mode = 'speed', class: className = '' }: Props = $props();

  const speedParts = $derived.by(() => {
    const safe = Math.max(0, bps);
    if (safe >= 1024 ** 3) {
      return { value: safe / 1024 ** 3, suffix: ' GB/s', digits: 2 };
    }
    if (safe >= 1024 ** 2) {
      const val = safe / 1024 ** 2;
      return { value: val, suffix: ' MB/s', digits: val >= 100 ? 0 : 1 };
    }
    if (safe >= 1024) {
      return { value: Math.round(safe / 1024), suffix: ' KB/s', digits: 0 };
    }
    return { value: Math.round(safe), suffix: ' B/s', digits: 0 };
  });
</script>

{#if mode === 'percent'}
  <NumberFlow
    value={Math.max(0, Math.min(100, Math.round(percent)))}
    suffix="%"
    format={{ maximumFractionDigits: 0 }}
    transformTiming={{ duration: 420, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }}
    spinTiming={{ duration: 420, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }}
    class="tabular-nums {className}"
  />
{:else}
  <NumberFlow
    value={speedParts.value}
    suffix={speedParts.suffix}
    format={{
      minimumFractionDigits: speedParts.digits,
      maximumFractionDigits: speedParts.digits,
    }}
    transformTiming={{ duration: 450, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }}
    spinTiming={{ duration: 450, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' }}
    class="tabular-nums {className}"
  />
{/if}
