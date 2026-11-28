// The simulator: SvelteKit, client-rendered (docs/architectures/web.md §2), built for adapter-node and
// run by server.mjs. The engine's files (tcg_play.wasm, pool.bundle, …) are written into
// src/lib/assets/ by scripts/web.sh and imported with `?url`, so they get hashed names.
import { paraglideVitePlugin } from '@inlang/paraglide-js';
import adapter from '@sveltejs/adapter-node';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig, type Plugin } from 'vite';
import { attachRelay } from './relay.mjs';

// The signalling relay at /relay in `vite dev` and `vite preview` too, so they play online as the
// server does (server.mjs).
function relay(): Plugin {
  return {
    name: 'tcg-relay',
    configureServer(server) {
      if (server.httpServer) void attachRelay(server.httpServer as import('node:http').Server);
    },
    configurePreviewServer(server) {
      void attachRelay(server.httpServer as import('node:http').Server);
    },
  };
}

export default defineConfig({
  plugins: [
    sveltekit({
      compilerOptions: {
        // Runes everywhere but in libraries.
        runes: ({ filename }) => (filename.split(/[/\\]/).includes('node_modules') ? undefined : true),
      },
      adapter: adapter(),
    }),
    paraglideVitePlugin({
      project: './project.inlang',
      outdir: './src/lib/paraglide',
      // Never `url` or `cookie`: the locale is not in the URL (web.md §11).
      strategy: ['localStorage', 'preferredLanguage', 'baseLocale'],
      emitTsDeclarations: true,
    }),
    relay(),
  ],
  // `host: true` listens on the local network too, to test from a phone on the same Wi-Fi
  // (Vite prints the Network URL). Nothing is exposed beyond the network.
  server: { port: 8000, host: true },
  preview: { port: 8000, host: true },
  // Source maps in production too: a stack trace from a player's browser names our files and lines.
  build: { target: 'es2022', sourcemap: true },
});
