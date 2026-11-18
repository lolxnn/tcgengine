import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

// The engine (public/tcg_play.wasm) and the card pool (public/pool.bundle) are built by
// scripts/web.sh and served as static files.
export default defineConfig({
  plugins: [svelte()],
  base: './',
  // `host: true` listens on the local network too, to test from a phone on the same Wi-Fi
  // (Vite prints the Network URL). Nothing is exposed beyond the network.
  server: { port: 8000, host: true },
  preview: { port: 8000, host: true },
  build: { target: 'es2022' },
});
