// Replays as links: the replay text (seed, deck lists, answers), deflated and base64url-encoded
// into the URL's fragment (/play/replay#r=…). The fragment never leaves the browser, so the page can
// be served anywhere. Opening one saves it as a game (routes/play/replay).
import { resolve } from '$app/paths';

async function pipe(bytes: Uint8Array, stream: CompressionStream | DecompressionStream): Promise<Uint8Array> {
  const out = new Blob([bytes as BlobPart]).stream().pipeThrough(stream);
  return new Uint8Array(await new Response(out).arrayBuffer());
}

function toBase64Url(bytes: Uint8Array): string {
  let s = '';
  for (const b of bytes) s += String.fromCharCode(b);
  return btoa(s).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function fromBase64Url(text: string): Uint8Array {
  const s = atob(text.replace(/-/g, '+').replace(/_/g, '/'));
  return Uint8Array.from(s, (c) => c.charCodeAt(0));
}

export async function replayLink(replay: string): Promise<string> {
  const packed = await pipe(new TextEncoder().encode(replay), new CompressionStream('deflate-raw'));
  return `${location.origin}${resolve('/play/replay')}#r=${toBase64Url(packed)}`;
}

/** The replay in a link's fragment (`#r=…`, or `#replay=…` from before the routes), if any. */
export async function replayFromHash(hash: string): Promise<string | null> {
  const m = /^#(?:r|replay)=([\w-]+)$/.exec(hash);
  if (!m) return null;
  try {
    const bytes = await pipe(fromBase64Url(m[1]), new DecompressionStream('deflate-raw'));
    return new TextDecoder().decode(bytes);
  } catch {
    return null;
  }
}

/** A replay's identity, to find the game opened from it again. */
export async function replayHash(text: string): Promise<string> {
  const h = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text)));
  return [...h.slice(0, 12)].map((x) => x.toString(16).padStart(2, '0')).join('');
}
