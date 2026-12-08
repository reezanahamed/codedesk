import { svelte } from '@sveltejs/vite-plugin-svelte'
import { svelteTesting } from '@testing-library/svelte/vite'
import { defineConfig } from 'vitest/config'

// Tauri setup follows https://v2.tauri.app/start/frontend/vite/
const host = process.env.TAURI_DEV_HOST
// Must match `build.devUrl` in src-tauri/tauri.conf.json.
const DEV_PORT = 5173
const HMR_PORT = 1421

export default defineConfig({
  plugins: [svelte(), svelteTesting()],
  // Keep Rust compile errors visible in the terminal.
  clearScreen: false,
  server: {
    port: DEV_PORT,
    strictPort: true,
    host: host || false,
    hmr: host ? { protocol: 'ws', host, port: HMR_PORT } : undefined,
    watch: { ignored: ['**/src-tauri/**', '**/target/**', '**/crates/**', '**/helper/**'] },
  },
  envPrefix: ['VITE_', 'TAURI_ENV_*'],
  build: {
    // Linux/macOS use WebKit; Windows uses Chromium (WebView2).
    target: process.env.TAURI_ENV_PLATFORM === 'windows' ? 'chrome105' : 'safari13',
    minify: !process.env.TAURI_ENV_DEBUG,
    sourcemap: !!process.env.TAURI_ENV_DEBUG,
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
    setupFiles: ['./vitest-setup.ts'],
    // Vitest empties CSS by default; tokens.css is read as text by theme.test.ts.
    css: { include: [/tokens\.css/] },
  },
})
