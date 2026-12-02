import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

// vitePreprocess нужен для <script lang="ts">: Svelte сам TypeScript не режет.
export default {
  preprocess: vitePreprocess()
};
