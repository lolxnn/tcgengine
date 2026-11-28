// The ICE servers the page connects through (docs/architectures/multiplayer.md §1, "TURN"): GET /api/ice
// answers `{ iceServers }`, which the room adds to Trystero's STUN servers. Without TURN, two players behind
// NATs that can't be punched through (a mobile carrier, CGNAT, a symmetric NAT, an office network) never
// connect; with it, their data goes through the TURN server.
//   TURN_URLS: the TURN server's URLs, comma-separated (`turn:turn.example.org:3478,turns:turn.example.org:5349`).
//   TURN_SECRET: coturn's `static-auth-secret`; each answer carries credentials made from it that expire
//     after a day (coturn's `use-auth-secret`, the "TURN REST API" scheme). The username names the
//     browser (`?client=`, net/room.ts), so coturn's log says whose sessions it relayed.
//   TURN_USERNAME, TURN_CREDENTIAL: fixed credentials instead, when there is no secret.
// None set: an empty list (STUN only, as before). Each answer is logged (lib/server/netlog.ts).
import { error, json } from '@sveltejs/kit';
import { createHmac } from 'node:crypto';
import { clientId, limiter, netLog, netLogDir } from '#lib/server/netlog.ts';
import type { RequestHandler } from './$types';

export const prerender = false;

/** How long the credentials work: an evening, and the night after it. */
const VALID_S = 24 * 3600;
/** Answers an hour to one address: a page asks once per room it opens. */
const allow = limiter(60);

export const GET: RequestHandler = ({ url, getClientAddress }) => {
  const ip = getClientAddress();
  const urls = (process.env.TURN_URLS ?? '')
    .split(',')
    .map((u) => u.trim())
    .filter(Boolean);
  const headers = { 'cache-control': 'no-store' };
  // `log`: this server keeps the connection log, so the page reports to /api/net. `ip`: the address the
  // server sees (for the lobby's connection panel, a development aid: components/NetDebug.svelte).
  const log = !!netLogDir();
  if (!urls.length) return json({ iceServers: [], log, ip }, { headers });
  if (!allow(ip)) error(429, 'Too many requests this hour');
  const client = clientId(url.searchParams.get('client')) || 'anon';
  let username = process.env.TURN_USERNAME;
  let credential = process.env.TURN_CREDENTIAL;
  const secret = process.env.TURN_SECRET;
  if (secret) {
    username = `${Math.floor(Date.now() / 1000) + VALID_S}:${client}`;
    credential = createHmac('sha1', secret).update(username).digest('base64');
  }
  netLog(ip, { kind: 'ice', client, username });
  return json({ iceServers: [{ urls, username, credential }], log, ip }, { headers });
};
