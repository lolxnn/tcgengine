// The engine runs in this page: crates/tcg-play compiled to wasm, with a text-command interface
// (`alloc`/`call`/`dealloc`). Commands go in as text; answers come back as JSON.

interface Exports {
  memory: WebAssembly.Memory;
  alloc(len: number): number;
  dealloc(ptr: number, len: number): void;
  call(ptr: number, len: number): number;
}

const enc = new TextEncoder();
const dec = new TextDecoder();
let wasm: Exports | null = null;

export async function loadEngine(): Promise<{ bundle: string }> {
  const base = import.meta.env.BASE_URL;
  const [bytes, bundle] = await Promise.all([
    fetch(`${base}tcg_play.wasm`, { cache: 'no-store' }).then((r) => {
      if (!r.ok) throw new Error('tcg_play.wasm not found: run scripts/web.sh');
      return r.arrayBuffer();
    }),
    fetch(`${base}pool.bundle`, { cache: 'no-store' }).then((r) => {
      if (!r.ok) throw new Error('pool.bundle not found: run scripts/web.sh');
      return r.text();
    }),
  ]);
  wasm = (await WebAssembly.instantiate(bytes, {})).instance.exports as unknown as Exports;
  return { bundle };
}

/** Send one command; the answer is JSON (an `{error}` object when the command failed). */
export function call<T = unknown>(text: string): T {
  if (!wasm) throw new Error('engine not loaded');
  const bytes = enc.encode(text);
  const ptr = wasm.alloc(bytes.length);
  new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes);
  const out = wasm.call(ptr, bytes.length);
  wasm.dealloc(ptr, bytes.length);
  const len = new DataView(wasm.memory.buffer).getUint32(out, true);
  return JSON.parse(dec.decode(new Uint8Array(wasm.memory.buffer, out + 4, len))) as T;
}

export const isError = (x: unknown): x is { error: string } =>
  typeof x === 'object' && x !== null && 'error' in x && typeof (x as { error: unknown }).error === 'string';
