import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { sarasa } from 'sarasa-gothic-webfont/vite/config';

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  css: {
    postcss: {
      plugins: [{
        postcssPlugin: 'veloce-type-scale',
        // Existing Tailwind sizes use px. Scale text only, keeping icons and hit areas stable.
        Declaration(decl) {
          if (decl.prop === 'font-size' && /^[0-9.]+px$/.test(decl.value)) {
            decl.value = 'calc(' + decl.value + ' * var(--type-scale, 1))';
          }
        },
      }],
    },
  },
  plugins: [
    sarasa({
      uiSc: {
        weights: [400, 700],
      },
    }),
    tailwindcss(),
    svelte(),
  ],
  // Keep transpilation chunks under esbuild's temporary-file threshold on Windows.
  build: {
    rollupOptions: {
      output: {
        manualChunks(id) {
          if (id.includes('SettingsModal.svelte')) return 'settings';
          if (id.includes('NewTaskModal.svelte')) return 'new-task';
          if (!id.includes('/node_modules/')) return;
          if (id.includes('/bits-ui/')) return 'controls';
          if (id.includes('/lucide-svelte/')) return 'icons';
          if (id.includes('/animejs/')) return 'anime';
          if (/\/(motion|motion-dom|motion-utils|framer-motion)\//.test(id)) return 'motion';
          return 'vendor';
        },
      },
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: 'ws',
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ['**/src-tauri/**', '**/crates/**'],
    },
  },
});
