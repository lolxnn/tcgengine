import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// The engine (public/tcg_play.wasm) and the card pool (public/pool.bundle) are built by
// scripts/web.sh and served as static files.
export default defineConfig({
  plugins: [svelte()],
  base: './',
  server: { port: 8000 },
  preview: { port: 8000 },
  build: { target: 'es2022' },
});
