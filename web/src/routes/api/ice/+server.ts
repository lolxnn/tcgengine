// The ICE servers the page connects through (docs/architectures/multiplayer.md §1, "TURN"): GET /api/ice
// answers `{ iceServers }`, which the room adds to Trystero's STUN servers. Without TURN, two players behind
// NATs that can't be punched through (a mobile carrier, CGNAT, a symmetric NAT, an office network) never
// connect; with it, their data goes through the TURN server.
//   TURN_URLS: the TURN server's URLs, comma-separated (`turn:turn.example.org:3478,turns:turn.example.org:5349`).
//   TURN_SECRET: coturn's `static-auth-secret`; each answer carries credentials made from it that expire
//     after a day (coturn's `use-auth-secret`, the "TURN REST API" scheme).
//   TURN_USERNAME, TURN_CREDENTIAL: fixed credentials instead, when there is no secret.
// None set: an empty list (STUN only, as before).
import { json } from '@sveltejs/kit';
import { createHmac } from 'node:crypto';
import type { RequestHandler } from './$types';

export const prerender = false;

/** How long the credentials work: an evening, and the night after it. */
const VALID_S = 24 * 3600;

export const GET: RequestHandler = () => {
  const urls = (process.env.TURN_URLS ?? '')
    .split(',')
    .map((u) => u.trim())
    .filter(Boolean);
  if (!urls.length) return json({ iceServers: [] }, { headers: { 'cache-control': 'no-store' } });
  let username = process.env.TURN_USERNAME;
  let credential = process.env.TURN_CREDENTIAL;
  const secret = process.env.TURN_SECRET;
  if (secret) {
    username = `${Math.floor(Date.now() / 1000) + VALID_S}:tcg`;
    credential = createHmac('sha1', secret).update(username).digest('base64');
  }
  return json({ iceServers: [{ urls, username, credential }] }, { headers: { 'cache-control': 'no-store' } });
};
