import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// Порт фиксирован и совпадает с devUrl в tauri.conf.json: иначе окно
// откроется пустым, потому что Tauri ждёт именно этот адрес.
export default defineConfig({
  plugins: [svelte()],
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
