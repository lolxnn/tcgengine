// Trystero's signalling relay at /relay on an existing HTTP server (server.mjs in production, the
// Vite dev and preview servers in development): it introduces the browsers of a room to each other,
// keeps nothing and sees no game (docs/architectures/multiplayer.md). Only upgrades to /relay are
// taken: a `ws` server attached with `server` answers every other path's upgrade with a 400, which
// would cut Vite's own hot-reload socket.
import { createWsRelayServer } from '@trystero-p2p/ws-relay/server';

/** @param {import('node:http').Server} server */
export async function attachRelay(server) {
  const relay = createWsRelayServer({ noServer: true, onError: (e) => console.error('relay:', e.message) });
  // The relay's own type for its server omits `emit`; it is a `ws` WebSocketServer (an EventEmitter).
  const wss = /** @type {typeof relay.wss & { emit(event: string, ...args: unknown[]): boolean }} */ (relay.wss);
  server.on('upgrade', (req, socket, head) => {
    if ((req.url ?? '').split('?')[0] !== '/relay') return;
    wss.handleUpgrade(req, socket, head, (ws) => wss.emit('connection', ws, req));
  });
  await relay.ready.catch((e) => console.error('relay:', e.message));
  return relay;
}
