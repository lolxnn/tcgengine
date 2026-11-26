// The engine runs in this page: crates/tcg-play compiled to wasm, with a text-command interface
// (`alloc`/`call`/`dealloc`). Commands go in as text; answers come back as JSON.
// The wasm and the card pool are written into src/lib/assets/ by scripts/web.sh and imported by URL,
// so their names carry their content's hash: cached for good, never mixed with another build's.
import bundleUrl from './assets/pool.bundle?url';
import wasmUrl from './assets/tcg_play.wasm?url';

interface Exports {
  memory: WebAssembly.Memory;
  alloc(len: number): number;
  dealloc(ptr: number, len: number): void;
  call(ptr: number, len: number): number;
}

const enc = new TextEncoder();
const dec = new TextDecoder();
let wasm: Exports | null = null;
let files: { bytes: ArrayBuffer; bundle: string } | null = null;
let version: Promise<string> | null = null;

/** The engine trapped (a panic): its memory isn't trusted any more; `reloadEngine`. */
export class EnginePanic extends Error {}

async function instantiate(): Promise<void> {
  wasm = (await WebAssembly.instantiate(files!.bytes, {})).instance.exports as unknown as Exports;
}

export async function loadEngine(): Promise<{ bundle: string }> {
  const [bytes, bundle] = await Promise.all([
    fetch(wasmUrl).then((r) => {
      if (!r.ok) throw new Error('tcg_play.wasm not found: run scripts/web.sh');
      return r.arrayBuffer();
    }),
    fetch(bundleUrl).then((r) => {
      if (!r.ok) throw new Error('pool.bundle not found: run scripts/web.sh');
      return r.text();
    }),
  ]);
  files = { bytes, bundle };
  await instantiate();
  return { bundle };
}

/** A new engine from the same files, without a game. */
export async function reloadEngine(): Promise<void> {
  if (!files) throw new Error('engine not loaded');
  await instantiate();
  const r = call('init\n' + files.bundle);
  if (isError(r)) throw new Error(r.error);
}

/** The engine and the cards, by content: two pages with the same one play the same game. */
export function engineVersion(): Promise<string> {
  version ??= (async () => {
    const all = new Uint8Array(await new Blob([files!.bytes, files!.bundle]).arrayBuffer());
    const h = new Uint8Array(await crypto.subtle.digest('SHA-256', all));
    return [...h.slice(0, 8)].map((x) => x.toString(16).padStart(2, '0')).join('');
  })();
  return version;
}

/** Send one command; the answer is JSON (an `{error}` object when the command failed). */
export function call<T = unknown>(text: string): T {
  if (!wasm) throw new Error('engine not loaded');
  const bytes = enc.encode(text);
  try {
    const ptr = wasm.alloc(bytes.length);
    new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes);
    const out = wasm.call(ptr, bytes.length);
    wasm.dealloc(ptr, bytes.length);
    const len = new DataView(wasm.memory.buffer).getUint32(out, true);
    return JSON.parse(dec.decode(new Uint8Array(wasm.memory.buffer, out + 4, len))) as T;
  } catch (e) {
    if (e instanceof WebAssembly.RuntimeError) throw new EnginePanic(e.message);
    throw e;
  }
}

export const isError = (x: unknown): x is { error: string } =>
  typeof x === 'object' && x !== null && 'error' in x && typeof (x as { error: unknown }).error === 'string';
