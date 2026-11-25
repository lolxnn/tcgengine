// The simulator's server (the Dockerfile runs it): the static build, and at /relay Trystero's relay,
// which introduces the browsers of a room to each other. It keeps nothing and sees no game.
//   PORT (8080), HOST (0.0.0.0). Behind a proxy that does TLS and passes WebSockets on.
import { createWsRelayServer } from '@trystero-p2p/ws-relay/server';
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { extname, join, relative } from 'node:path';

const DIST = join(import.meta.dirname, 'dist');
const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json',
  '.webmanifest': 'application/manifest+json',
  '.wasm': 'application/wasm',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
};

// Every file that can be served, by its path: nothing else is reachable.
const files = new Map();
for (const f of readdirSync(DIST, { recursive: true, withFileTypes: true })) {
  if (!f.isFile() || /\.(br|gz)$/.test(f.name)) continue;
  const full = join(f.parentPath, f.name);
  const body = readFileSync(full);
  const zipped = (ext) => (existsSync(full + ext) ? readFileSync(full + ext) : null);
  files.set('/' + relative(DIST, full), {
    body,
    br: zipped('.br'),
    gzip: zipped('.gz'),
    type: TYPES[extname(f.name)] ?? 'text/plain; charset=utf-8',
    etag: `"${createHash('sha256').update(body).digest('base64url').slice(0, 22)}"`,
  });
}

const server = createServer((req, res) => {
  const path = (req.url ?? '/').split('?')[0];
  if (path === '/healthz') return res.end('ok');
  const file = files.get(path === '/' ? '/index.html' : path);
  if (!file || (req.method !== 'GET' && req.method !== 'HEAD')) {
    res.statusCode = file ? 405 : 404;
    return res.end();
  }
  res.setHeader('Content-Type', file.type);
  res.setHeader('ETag', file.etag);
  res.setHeader('Vary', 'Accept-Encoding');
  res.setHeader('X-Content-Type-Options', 'nosniff');
  // The built assets are named by their content; the rest is asked about each time.
  res.setHeader('Cache-Control', path.startsWith('/assets/') ? 'public, max-age=31536000, immutable' : 'no-cache');
  // (A proxy that compresses may mark the tag weak.)
  if ((req.headers['if-none-match'] ?? '').replace(/^W\//, '') === file.etag) {
    res.statusCode = 304;
    return res.end();
  }
  const accepts = req.headers['accept-encoding'] ?? '';
  const enc = file.br && /\bbr\b/.test(accepts) ? 'br' : file.gzip && /\bgzip\b/.test(accepts) ? 'gzip' : null;
  const body = enc ? file[enc] : file.body;
  if (enc) res.setHeader('Content-Encoding', enc);
  res.setHeader('Content-Length', body.length);
  res.end(req.method === 'HEAD' ? undefined : body);
});

const relay = createWsRelayServer({ server, path: '/relay', onError: (e) => console.error('relay:', e.message) });
await relay.ready.catch((e) => console.error('relay:', e.message));

const port = Number(process.env.PORT ?? 8080);
server.listen(port, process.env.HOST ?? '0.0.0.0', () => console.log(`${files.size} files on port ${port}, relay at /relay`));

for (const signal of ['SIGTERM', 'SIGINT'])
  process.on(signal, () => {
    server.closeAllConnections();
    process.exit(0);
  });
