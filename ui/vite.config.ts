import { defineConfig } from 'vite';
import type { Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Tauri отдаёт собранный фронт не по http, а по своему протоколу
// (tauri://localhost на macOS, http://tauri.localhost на Windows). В WebKit
// абсолютные пути вида /assets/… и атрибут crossorigin читаются как запрос к
// чужому origin: модуль не загружается, окно остаётся БЕЛЫМ, и ни одной
// ошибки при этом нет — ни в логе Rust, ни в системе. Поэтому:
//   1) base './' — ссылки в index.html становятся относительными;
//   2) crossorigin из разметки вырезаем: для своего протокола он только вредит.
const tauriAssets: Plugin = {
  name: 'tauri-assets',
  transformIndexHtml(html) {
    return html.replace(/\s+crossorigin(?:="[^"]*")?/g, '');
  }
};

// Порт фиксирован и совпадает с devUrl в tauri.conf.json: иначе окно
// откроется пустым, потому что Tauri ждёт именно этот адрес.
export default defineConfig({
  base: './',
  plugins: [svelte(), tauriAssets],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: '127.0.0.1',
    // Каталог Rust-части не должен триггерить перезагрузку фронта.
    watch: { ignored: ['**/src-tauri/**', '**/target/**'] }
  },
  build: {
    // WebView2/WebKitGTK у Tauri новые, полифилы не нужны.
    target: 'esnext',
    outDir: 'dist',
    emptyOutDir: true,
    sourcemap: false
  }
});
