// A page's report of its connections while in a room (docs/architectures/multiplayer.md §10): POST /api/net
// with a JSON body, sent when the routes or the failures change and every two minutes.
// Only the fields below are kept, cut to size, with the address it came from, in the day's log
// (lib/server/netlog.ts). The room's id isn't sent (it opens the game): a hash of it groups a room's pages.
import { error } from '@sveltejs/kit';
import { clientId, limiter, netLog, netLogDir } from '#lib/server/netlog.ts';
import type { RequestHandler } from './$types';

export const prerender = false;

const MAX_BYTES = 8_000;
/** An hour from one address: a page pings about 30 times, and players of one house share an address. */
const allow = limiter(600);

const str = (s: unknown, n: number): string => (typeof s === 'string' ? s.slice(0, n) : '');
const num = (x: unknown): number | undefined => (typeof x === 'number' && Number.isFinite(x) ? Math.round(x) : undefined);
const list = (x: unknown, n: number): Record<string, unknown>[] =>
  Array.isArray(x) ? x.filter((v) => v && typeof v === 'object').slice(0, n) : [];

export const POST: RequestHandler = async ({ request, getClientAddress }) => {
  if (!netLogDir()) return new Response(null, { status: 204 });
  const ip = getClientAddress();
  if (!allow(ip)) error(429, 'Too many reports this hour');
  const body = await request.text();
  if (body.length > MAX_BYTES) error(413, 'Too large');
  let r: Record<string, unknown>;
  try {
    r = JSON.parse(body);
  } catch {
    error(400, 'Not JSON');
  }
  netLog(ip, {
    kind: 'ping',
    client: clientId(r.client),
    user: str(r.user, 64),
    room: str(r.room, 16),
    stage: str(r.stage, 10),
    ice: str(r.ice, 6),
    turn: r.turn === true,
    peers: list(r.peers, 8).map((p) => ({
      user: str(p.user, 64),
      state: str(p.state, 14),
      route: str(p.route, 6),
      protocol: str(p.protocol, 4),
      pair: str(p.pair, 16),
      rtt: num(p.rtt),
    })),
    failures: list(r.failures, 8).map((f) => ({ code: str(f.code, 24), peer: str(f.peer, 64) })),
  });
  return new Response(null, { status: 204 });
};
