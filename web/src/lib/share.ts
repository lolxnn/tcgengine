// Replays as links: the replay text (seed, deck lists, answers), deflated and base64url-encoded
// into the URL's fragment (#replay=…). The fragment never leaves the browser, so the page can be
// served anywhere.
import { goto } from '$app/navigation';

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
  const url = new URL(location.href);
  url.hash = `replay=${toBase64Url(packed)}`;
  return url.toString();
}

/** The replay in this page's link, if any (and removes it, so a reload doesn't restart it). */
export async function replayFromLink(): Promise<string | null> {
  const m = /^#replay=([\w-]+)$/.exec(location.hash);
  if (!m) return null;
  void goto(location.pathname + location.search, { shallow: true, replace: true });
  try {
    const bytes = await pipe(fromBase64Url(m[1]), new DecompressionStream('deflate-raw'));
    return new TextDecoder().decode(bytes);
  } catch {
    return null;
  }
}
