<script lang="ts">
  interface Props {
    name:
      | 'all'
      | 'active'
      | 'completed'
      | 'stopped'
      | 'extensions'
      | 'video'
      | 'audio_image'
      | 'archive'
      | 'doc_app'
      | 'bt'
      | 'sun'
      | 'moon';
    active?: boolean;
    size?: number;
    class?: string;
  }

  let { name, active = false, size = 18, class: className = '' }: Props = $props();
</script>

<svg
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  xmlns="http://www.w3.org/2000/svg"
  class="block shrink-0 {className}"
  aria-hidden="true"
>
  {#if name === 'all'}
    <!-- 4 rounded squares: hollow outline -> solid filled -->
    <rect x="3.5" y="3.5" width="7" height="7" rx="2" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width={active ? 1.6 : 1.75} />
    <rect x="13.5" y="3.5" width="7" height="7" rx="2" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width={active ? 1.6 : 1.75} />
    <rect x="3.5" y="13.5" width="7" height="7" rx="2" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width={active ? 1.6 : 1.75} />
    <rect x="13.5" y="13.5" width="7" height="7" rx="2" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width={active ? 1.6 : 1.75} />
  {:else if name === 'active'}
    <!-- Hollow-capable download arrow + tray (identical geometry inactive/active, no box background!) -->
    <path
      d="M9.5 3.5h5v6.8h3.3L12 16.4 6.2 10.3h3.3V3.5Z"
      fill={active ? 'currentColor' : 'none'}
      stroke="currentColor"
      stroke-width="1.75"
      stroke-linejoin="round"
    />
    <path
      d="M4.5 18.2a1.3 1.3 0 0 1 1.3-1.3h12.4a1.3 1.3 0 0 1 1.3 1.3v1.1a1.7 1.7 0 0 1-1.7 1.7H6.2a1.7 1.7 0 0 1-1.7-1.7v-1.1Z"
      fill={active ? 'currentColor' : 'none'}
      stroke="currentColor"
      stroke-width="1.65"
      stroke-linejoin="round"
    />
  {:else if name === 'completed'}
    <!-- Circle with check mark -->
    <circle cx="12" cy="12" r="8.5" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" />
    <path
      d="M8.5 12.2l2.3 2.3 4.7-4.8"
      stroke={active ? 'var(--accent-fg)' : 'currentColor'}
      stroke-width="2"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  {:else if name === 'stopped'}
    <!-- Circle with pause bars -->
    <circle cx="12" cy="12" r="8.5" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" />
    <path
      d="M9.8 9.2v5.6M14.2 9.2v5.6"
      stroke={active ? 'var(--accent-fg)' : 'currentColor'}
      stroke-width="2"
      stroke-linecap="round"
    />
  {:else if name === 'extensions'}
    <!-- Puzzle piece -->
    <path
      d="M14.7 6.3a2 2 0 1 0-4 0H6.5a2 2 0 0 0-2 2v3.2a2 2 0 1 1 0 4v3a2 2 0 0 0 2 2h3.2a2 2 0 1 1 4 0h3.8a2 2 0 0 0 2-2v-3.5a2 2 0 1 0 0-4V8.3a2 2 0 0 0-2-2h-2.8Z"
      fill={active ? 'currentColor' : 'none'}
      stroke="currentColor"
      stroke-width="1.65"
      stroke-linejoin="round"
    />
  {:else if name === 'video'}
    <!-- Rounded play screen -->
    <rect x="3.5" y="4.5" width="17" height="15" rx="3.2" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" />
    <path
      d="M10.2 9.2L15.6 12l-5.4 2.8V9.2Z"
      fill={active ? 'var(--accent-fg)' : 'none'}
      stroke={active ? 'var(--accent-fg)' : 'currentColor'}
      stroke-width="1.6"
      stroke-linejoin="round"
    />
  {:else if name === 'audio_image'}
    <!-- Hollow double-note shape with closed circles & bar (hollow outline -> solid filled) -->
    <path
      d="M9.2 16.4V6.2l10.3-2v9.6"
      stroke="currentColor"
      stroke-width="1.8"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
    <path
      d="M9.2 6.2l10.3-2v3.1l-10.3 2V6.2Z"
      fill={active ? 'currentColor' : 'none'}
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linejoin="round"
    />
    <circle cx="6.8" cy="16.9" r="2.6" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" />
    <circle cx="17.1" cy="14.5" r="2.6" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" />
  {:else if name === 'archive'}
    <!-- Archive box: identical silhouette in both inactive and active states -->
    <rect x="3" y="4.2" width="18" height="4.4" rx="1.6" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.7" />
    <path
      d="M4.8 8.6h14.4v9.2a2.2 2.2 0 0 1-2.2 2.2H7a2.2 2.2 0 0 1-2.2-2.2V8.6Z"
      fill={active ? 'currentColor' : 'none'}
      stroke="currentColor"
      stroke-width="1.7"
      stroke-linejoin="round"
    />
    <line
      x1="9.6"
      y1="13"
      x2="14.4"
      y2="13"
      stroke={active ? 'var(--accent-fg)' : 'currentColor'}
      stroke-width="1.9"
      stroke-linecap="round"
    />
  {:else if name === 'doc_app'}
    <!-- Document with corner fold & text lines -->
    <path
      d="M6.5 3.5h7.6l4.4 4.4v11.6a1.8 1.8 0 0 1-1.8 1.8H6.5a1.8 1.8 0 0 1-1.8-1.8V5.3a1.8 1.8 0 0 1 1.8-1.8Z"
      fill={active ? 'currentColor' : 'none'}
      stroke="currentColor"
      stroke-width="1.7"
      stroke-linejoin="round"
    />
    <path
      d="M14 3.8v4.1h4.1"
      stroke={active ? 'var(--accent-fg)' : 'currentColor'}
      stroke-width="1.6"
      stroke-linejoin="round"
    />
    <path
      d="M8.5 12.2h7M8.5 15.8h5"
      stroke={active ? 'var(--accent-fg)' : 'currentColor'}
      stroke-width="1.75"
      stroke-linecap="round"
    />
  {:else if name === 'bt'}
    <!-- 3-node hollow share/swarm icon: closed circles fill crisply when active -->
    <path
      d="M8.2 10.6l7.3-4.2M8.2 13.4l7.3 4.2"
      stroke="currentColor"
      stroke-width="1.8"
      stroke-linecap="round"
    />
    <circle cx="17.8" cy="5.5" r="2.7" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" />
    <circle cx="5.8" cy="12" r="2.7" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" />
    <circle cx="17.8" cy="18.5" r="2.7" fill={active ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.75" />
  {:else if name === 'sun'}
    <!-- Crisp pixel-aligned 16/24 sun -->
    <circle cx="12" cy="12" r="4" fill="currentColor" />
    <path
      d="M12 2.5v2.2M12 19.3v2.2M4.9 4.9l1.6 1.6M17.5 17.5l1.6 1.6M2.5 12h2.2M19.3 12h2.2M4.9 19.1l1.6-1.6M17.5 6.5l1.6-1.6"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
    />
  {:else if name === 'moon'}
    <!-- Crisp solid crescent moon -->
    <path
      d="M20.2 14.3A8.3 8.3 0 0 1 9.7 3.8a8.5 8.5 0 1 0 10.5 10.5Z"
      fill="currentColor"
    />
  {/if}
</svg>
