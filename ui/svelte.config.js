import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

// vitePreprocess is needed for <script lang="ts">: Svelte does not strip
// TypeScript by itself.
export default {
  preprocess: vitePreprocess()
};
