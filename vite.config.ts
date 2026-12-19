import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';
import { sarasa } from 'sarasa-gothic-webfont/vite/config';

const host = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [
    sarasa({
      uiSc: {
        weights: [400, 700],
      },
    }),
    tailwindcss(),
    svelte(),
  ],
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
