import { defineConfig } from 'vite';
import type { Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Tauri serves the built front end not over http but through its own protocol
// (tauri://localhost on macOS, http://tauri.localhost on Windows). In WebKit
// absolute paths like /assets/… and the crossorigin attribute are read as a
// request to a foreign origin: the module never loads, the window stays WHITE,
// and there is not a single error — neither in the Rust log nor in the system.
// Therefore:
//   1) base './' — the links in index.html become relative;
//   2) we strip crossorigin from the markup: for our own protocol it only hurts.
const tauriAssets: Plugin = {
  name: 'tauri-assets',
  transformIndexHtml(html) {
    return html.replace(/\s+crossorigin(?:="[^"]*")?/g, '');
  }
};

// The port is fixed and matches devUrl in tauri.conf.json: otherwise the window
// opens empty, because Tauri waits for exactly this address.
export default defineConfig({
  base: './',
  plugins: [svelte(), tauriAssets],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: '127.0.0.1',
    // The Rust part's directory must not trigger a front-end reload.
    watch: { ignored: ['**/src-tauri/**', '**/target/**'] }
  },
  build: {
    // WebView2/WebKitGTK in Tauri are new enough, no polyfills needed.
    target: 'esnext',
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false
  }
});
