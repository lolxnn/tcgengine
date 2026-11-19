import { defineConfig, type Plugin } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { execSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

// Bug reports from the page (the Report button): POST /api/report with a JSON body is saved as
// reports/<time>-<words>.json at the repository root, with the commit the server runs from.
// Dev server only, on this machine and the local network; nothing is sent anywhere else.
function reports(): Plugin {
  const dir = resolve(__dirname, '..', 'reports');
  let commit = 'unknown';
  try {
    commit = execSync('git rev-parse --short HEAD', { cwd: __dirname }).toString().trim();
    if (execSync('git status --porcelain -- ../crates ../cards ../web/src', { cwd: __dirname }).toString().trim()) commit += '+changes';
  } catch {
    // Not a git checkout.
  }
  return {
    name: 'tcg-reports',
    configureServer(server) {
      server.middlewares.use('/api/report', (req, res) => {
        const reply = (code: number, body: object) => {
          res.statusCode = code;
          res.setHeader('Content-Type', 'application/json');
          res.end(JSON.stringify(body));
        };
        if (req.method !== 'POST') return reply(405, { error: 'POST a report' });
        let size = 0;
        const chunks: Buffer[] = [];
        req.on('data', (c: Buffer) => {
          size += c.length;
          if (size > 4_000_000) req.destroy();
          else chunks.push(c);
        });
        req.on('end', () => {
          try {
            const report = JSON.parse(Buffer.concat(chunks).toString('utf8'));
            const words = String(report.text ?? '')
              .toLowerCase()
              .replace(/[^a-z0-9]+/g, '-')
              .split('-')
              .filter(Boolean)
              .slice(0, 6)
              .join('-');
            const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
            const name = `${stamp}${words ? '-' + words : ''}.json`;
            mkdirSync(dir, { recursive: true });
            writeFileSync(join(dir, name), JSON.stringify({ ...report, commit, saved: new Date().toISOString() }, null, 2) + '\n');
            reply(200, { file: 'reports/' + name });
          } catch (e) {
            reply(400, { error: String(e) });
          }
        });
      });
    },
  };
}

// The engine (public/tcg_play.wasm) and the card pool (public/pool.bundle) are built by
// scripts/web.sh and served as static files.
export default defineConfig({
  plugins: [svelte(), reports()],
  base: './',
  // `host: true` listens on the local network too, to test from a phone on the same Wi-Fi
  // (Vite prints the Network URL). Nothing is exposed beyond the network.
  server: { port: 8000, host: true },
  preview: { port: 8000, host: true },
  build: { target: 'es2022' },
});
