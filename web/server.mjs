// The simulator's server (the Dockerfile runs it): the SvelteKit build (adapter-node's handler: the
// pages, their hashed assets compressed and cached for good, /api/report) and, at /relay, Trystero's
// relay, which introduces the browsers of a room to each other. It keeps nothing and sees no game.
//   PORT (8080), HOST (0.0.0.0). Behind a proxy that does TLS and passes WebSockets on.
//   REPORTS_DIR: keep bug reports there (otherwise the page downloads them); COMMIT: noted in each.
//   TURN_URLS, TURN_SECRET: the TURN server offered to the page (src/routes/api/ice/+server.ts).
//   NET_LOG_DIR, NET_LOG_DAYS: the connection log (src/lib/server/netlog.ts); ADDRESS_HEADER and XFF_DEPTH
//     (adapter-node's) for the client's address behind the proxy.
//   Docs: arch: web.platform.
import { createServer } from 'node:http';
import { attachRelay } from './relay.mjs';

// A report carries the game's replay; adapter-node's default body limit (512K) is too small for it.
process.env.BODY_SIZE_LIMIT ??= '4M';
const { handler } = await import('./build/handler.js');

const server = createServer((req, res) => {
  if ((req.url ?? '').split('?')[0] === '/healthz') return res.end('ok');
  // Cross-origin isolation (crossOriginIsolated, SharedArrayBuffer: wasm threads when the engine has parallel work).
  // credentialless, not require-corp: card images come from cards.scryfall.io, fetched without cookies (Chrome,
  // the target browser; Scryfall also allows CORS, Access-Control-Allow-Origin: *). Docs: arch: web.platform.
  res.setHeader('Cross-Origin-Opener-Policy', 'same-origin');
  res.setHeader('Cross-Origin-Embedder-Policy', 'credentialless');
  handler(req, res);
});
await attachRelay(server);

const port = Number(process.env.PORT ?? 8080);
server.listen(port, process.env.HOST ?? '0.0.0.0', () => console.log(`simulator on port ${port}, relay at /relay`));

for (const signal of ['SIGTERM', 'SIGINT'])
  process.on(signal, () => {
    server.closeAllConnections();
    process.exit(0);
  });
