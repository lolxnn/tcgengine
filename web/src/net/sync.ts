// The room's shared record and how peers keep it the same (docs/architectures/multiplayer.md, "What we
// don't write" and sections 2, 4, 5): signed append-only streams, a store and a wire, with no network
// or storage of its own. The browser gives it IndexedDB and Trystero (room.ts); the simulator gives it
// memory and a simulated network (sim/). Imports nothing at run time, so Node runs it as it is.
//
// Netcode review 6 (2026-11-30): each page writes one stream, numbered from 0 and signed record by
// record with its player's key; nothing in a stream can be changed or deleted, and a record that
// isn't its writer's is refused on arrival, whoever passes it on. Record 0 holds the key and a nonce:
// the stream's id is a hash of both (nobody can claim another's), its writer the user id the key
// hashes to (Trystero's). A page that lost its storage starts a new stream, so a player never signs
// two records for one place, and one who does is a forger: both records, passed on as a proof, freeze
// that stream at the place for everyone.
import type { Entry } from './history';
import type { Member } from './room';

/** Where the records are saved, in the order received. `save` resolves once it is written; for
 * this page's own (`own`), once it is on disk. */
export interface Store {
  load(): Promise<Uint8Array[]>;
  save(item: Uint8Array, own?: boolean): Promise<void>;
}

/** update: records; have: what this page holds (a vector), answered by diff: the records it misses;
 * sum: a digest of the vector, answered with `have` by a peer whose own differs; proof: two records
 * a writer signed for one place. */
export type Kind = 'update' | 'have' | 'diff' | 'sum' | 'proof';
/** To one peer, or (no `to`) to every peer connected. Peers are user ids. */
export type Send = (kind: Kind, data: Uint8Array, to?: string) => void;

/** This player's key: compact P-256 public key, and signing (ECDSA P-256 SHA-256, 64 bytes). */
export interface Signer {
  key: string;
  sign(payload: Bytes): Promise<Bytes>;
}
/** Checking others: the user id a key belongs to, and a signature (sign.ts; the simulator's own). */
export interface Verifier {
  userOf(key: string): Promise<string | null>;
  verify(key: string, sig: Bytes, payload: Bytes): Promise<boolean>;
}
/** Bytes WebCrypto takes. */
export type Bytes = Uint8Array<ArrayBuffer>;

export interface Options {
  verifier: Verifier;
  /** Randomness for a new stream's nonce (the simulator's is seeded). */
  random?: () => number;
  /** Runs `f` after `ms`, and the time now (the simulator's clock is virtual). */
  later?: (ms: number, f: () => void) => void;
  now?: () => number;
  /** SHA-256, for stream ids (the simulator's resolves at once: WebCrypto's resolves whenever its
   * thread is done, and a seed would not replay). */
  sha256?: (data: Bytes) => Promise<Bytes>;
}

/** With no peer connected this long after loading, the page is caught up with what it has. */
export const ALONE_MS = 5000;

/** What a record says. */
export type Body =
  | { k: 'key'; key: string; nonce: string }
  | { k: 'member'; at: number; m: Member }
  | { k: 'links'; at: number; to: string[] }
  | { k: 'start'; epoch: number; seed: number; decks: string[]; seats: string[]; version: string }
  | { k: 'answer'; parent: string; epoch: number; seat: number; option: number; human: boolean; hash?: string }
  | { k: 'rewind'; parent: string; epoch: number };

/** A record as saved and sent: stream, number, body, and `g` the writer's signature of [s, n, b]. */
export interface Rec {
  s: string;
  n: number;
  b: Body;
  g: string;
}

/** A record refused, for the page to tell (once) and for reports. */
export interface Refusal {
  /** The user who passed it on, and the stream's writer when known. */
  from: string;
  writer: string;
  why: 'signature' | 'forged' | 'shape';
  at: string;
}

const STREAM_LEN = 12;
export const entryIdOf = (s: string, n: number) => `${s}.${n.toString(36)}`;

const enc = new TextEncoder();
const dec = new TextDecoder();
const B64 = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';

export function toB64(bytes: Uint8Array): string {
  let s = '';
  for (let i = 0; i < bytes.length; i += 3) {
    const n = (bytes[i] << 16) | ((bytes[i + 1] ?? 0) << 8) | (bytes[i + 2] ?? 0);
    const chars = Math.ceil(((Math.min(3, bytes.length - i)) * 8) / 6);
    for (let k = 0; k < chars; k++) s += B64[(n >> (18 - 6 * k)) & 63];
  }
  return s;
}

export function fromB64(s: string): Bytes | null {
  const out: number[] = [];
  let acc = 0;
  let bits = 0;
  for (const c of s) {
    const v = B64.indexOf(c);
    if (v < 0) return null;
    acc = (acc << 6) | v;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      out.push((acc >> bits) & 0xff);
    }
  }
  return new Uint8Array(out);
}

/** A body as it is saved, sent and signed: an array by kind, no field names (a record in the
 * objects' JSON was 237 bytes an answer; in arrays, about 175). */
function pack(b: Body): unknown[] {
  switch (b.k) {
    case 'key':
      return ['k', b.key, b.nonce];
    case 'member':
      return ['m', b.at, b.m];
    case 'links':
      return ['l', b.at, b.to];
    case 'start':
      return ['s', b.epoch, b.seed, b.decks, b.seats, b.version];
    case 'answer':
      return b.hash ? ['a', b.parent, b.epoch, b.seat, b.option, b.human ? 1 : 0, b.hash] : ['a', b.parent, b.epoch, b.seat, b.option, b.human ? 1 : 0];
    case 'rewind':
      return ['r', b.parent, b.epoch];
  }
}

function unpack(x: unknown): Body | null {
  if (!Array.isArray(x)) return null;
  const v = x as unknown[];
  let b: Body;
  switch (v[0]) {
    case 'k':
      b = { k: 'key', key: v[1] as string, nonce: v[2] as string };
      break;
    case 'm':
      b = { k: 'member', at: v[1] as number, m: v[2] as Member };
      break;
    case 'l':
      b = { k: 'links', at: v[1] as number, to: v[2] as string[] };
      break;
    case 's':
      b = { k: 'start', epoch: v[1] as number, seed: v[2] as number, decks: v[3] as string[], seats: v[4] as string[], version: v[5] as string };
      break;
    case 'a':
      if (v[5] !== 0 && v[5] !== 1) return null;
      b = { k: 'answer', parent: v[1] as string, epoch: v[2] as number, seat: v[3] as number, option: v[4] as number, human: v[5] === 1 };
      if (v.length > 6) b.hash = v[6] as string;
      break;
    case 'r':
      b = { k: 'rewind', parent: v[1] as string, epoch: v[2] as number };
      break;
    default:
      return null;
  }
  return validBody(b) ? b : null;
}

/** A record as saved and sent: [stream, number, packed body, signature]. */
export const recToWire = (r: Rec) => [r.s, r.n, pack(r.b), r.g];
export function recFromWire(x: unknown): Rec | null {
  if (!Array.isArray(x) || x.length !== 4) return null;
  const b = unpack(x[2]);
  const r = { s: x[0], n: x[1], b, g: x[3] };
  return b && validRec(r) ? r : null;
}

const proofToWire = (p: [Rec, Rec]) => p.map(recToWire);
function proofFromWire(x: unknown): [Rec, Rec] | null {
  if (!Array.isArray(x) || x.length !== 2) return null;
  const [a, b] = [recFromWire(x[0]), recFromWire(x[1])];
  return a && b ? [a, b] : null;
}

/** What a record's signature covers. */
export const payloadOf = (r: Pick<Rec, 's' | 'n' | 'b'>): Bytes => enc.encode(JSON.stringify([r.s, r.n, pack(r.b)]));

const webSha256 = async (data: Bytes): Promise<Bytes> => new Uint8Array(await crypto.subtle.digest('SHA-256', data));

/** A stream's id: the first 72 bits of SHA-256 of its key and nonce, base64url. */
export async function streamOf(key: string, nonce: string, sha256 = webSha256): Promise<string> {
  return toB64(await sha256(enc.encode(`tcg-stream:${key}:${nonce}`))).slice(0, STREAM_LEN);
}

/** 64-bit FNV-1a, as two 32-bit halves, over text: digests and stream heads (not secrets). */
function fnv(text: string, seed = 0): [number, number] {
  let h1 = 0x811c9dc5 ^ seed;
  let h2 = 0x01000193;
  for (let i = 0; i < text.length; i++) {
    const c = text.charCodeAt(i);
    h1 = Math.imul(h1 ^ c, 0x01000193);
    h2 = Math.imul(h2 ^ c ^ 0x5b, 0x01000193) ^ (h1 >>> 13);
  }
  return [h1 >>> 0, h2 >>> 0];
}
const hex = ([a, b]: [number, number]) => a.toString(16).padStart(8, '0') + b.toString(16).padStart(8, '0');

const str = (x: unknown): x is string => typeof x === 'string';
const int = (x: unknown): x is number => Number.isSafeInteger(x) && (x as number) >= 0;
const strs = (x: unknown): x is string[] => Array.isArray(x) && x.every(str);

/** A body of a known kind with fields of the right types (anything else is refused unread). */
function validBody(b: unknown): b is Body {
  if (!b || typeof b !== 'object') return false;
  const o = b as Record<string, unknown>;
  switch (o.k) {
    case 'key':
      return str(o.key) && str(o.nonce);
    case 'member': {
      const m = o.m as Record<string, unknown> | undefined;
      return int(o.at) && !!m && typeof m === 'object' && str(m.name) && str(m.deck) && str(m.version) && int(m.joined);
    }
    case 'links':
      return int(o.at) && strs(o.to);
    case 'start':
      return int(o.epoch) && int(o.seed) && strs(o.decks) && strs(o.seats) && str(o.version) && o.decks.length === o.seats.length;
    case 'answer':
      return str(o.parent) && int(o.epoch) && int(o.seat) && int(o.option) && typeof o.human === 'boolean' && (o.hash === undefined || str(o.hash));
    case 'rewind':
      return str(o.parent) && int(o.epoch);
    default:
      return false;
  }
}

function validRec(r: unknown): r is Rec {
  if (!r || typeof r !== 'object') return false;
  const o = r as Record<string, unknown>;
  return str(o.s) && o.s.length === STREAM_LEN && int(o.n) && str(o.g) && validBody(o.b);
}

const sameBody = (a: Rec, b: Rec) => JSON.stringify(pack(a.b)) === JSON.stringify(pack(b.b));

function parse(data: Uint8Array): unknown {
  try {
    return JSON.parse(dec.decode(data));
  } catch {
    return null;
  }
}
const encode = (x: unknown) => enc.encode(JSON.stringify(x));

/** A stream as this page holds it. */
interface Stream {
  recs: Rec[];
  writer: string;
  key: string;
  /** The running hash of its signatures, one per length (`heads[n]` after n + 1 records). */
  heads: string[];
}

export class Sync {
  /** The history's entries (starts, answers, rewinds) of every stream not frozen there. */
  readonly entries: ReadonlyMap<string, Entry> = new Map();
  /** Each user's latest member record. */
  readonly members: ReadonlyMap<string, Member> = new Map();
  /** Who each user's page is connected to (its latest record): what to pass on. */
  readonly links: ReadonlyMap<string, string[]> = new Map();
  /** Records refused, latest last. */
  readonly refused: Refusal[] = [];
  /** This page's user id, once the room is joined ('' before: it writes nothing). */
  me = '';

  #store: Store;
  #send: Send;
  #o: Options;
  #streams = new Map<string, Stream>();
  #pending = new Map<string, Map<number, { rec: Rec; from: string }>>();
  #chains = new Map<string, Promise<void>>();
  /** Streams frozen at a place a writer signed twice; the two records. */
  #forged = new Map<string, number>();
  #proofs: [Rec, Rec][] = [];
  /** Proofs about a stream this page doesn't know yet. */
  #proofsWaiting: [Rec, Rec][] = [];
  /** This page's stream, its next number, and its writes in order. */
  #mine: { s: string; next: number; chain: Promise<void> } | null = null;
  #signer: Signer | null = null;
  /** Own records written before the room was joined. */
  #queued: Body[] = [];
  #memberAt = new Map<string, [number, string]>();
  #linksAt = new Map<string, [number, string]>();
  /** The peers this page is connected to. */
  #links = new Set<string>();
  #entryListeners: ((ids: string[]) => void)[] = [];
  #listeners: (() => void)[] = [];
  #refusalListeners: ((r: Refusal) => void)[] = [];
  /** Caught up (section 5: a peer answers nothing until it has synchronized); then for good. */
  #ready = false;
  /** Peers connected whose answer to this page's first question hasn't come. */
  #waiting = new Set<string>();
  /** The peer asked first while catching up, until it answers. */
  #asking: string | null = null;
  #answered = false;

  private constructor(store: Store, send: Send, o: Options) {
    this.#store = store;
    this.#send = send;
    this.#o = o;
    (o.later ?? ((ms, f) => void setTimeout(f, ms)))(ALONE_MS, () => {
      if (!this.#waiting.size) this.#caughtUp();
    });
  }

  /** The records as saved (trusted: this page checked them before saving), then kept saved and sent. */
  static async open(store: Store, send: Send, o: Options): Promise<Sync> {
    const s = new Sync(store, send, o);
    const recs: Rec[] = [];
    for (const item of await store.load()) {
      // A record ([s, n, body, signature]), this page's stream ({mine}), or a proof ({proof}).
      const x = parse(item) as { mine?: unknown; proof?: unknown } | unknown[] | null;
      if (!x) continue;
      if (Array.isArray(x)) {
        const r = recFromWire(x);
        if (r) recs.push(r);
      } else if (str(x.mine)) s.#mine = { s: x.mine, next: 0, chain: Promise.resolve() };
      else {
        const p = proofFromWire(x.proof);
        if (p) s.#freeze(p);
      }
    }
    // Each stream in order (a store saves in order, but nothing here depends on it).
    recs.sort((a, b) => (a.s < b.s ? -1 : a.s > b.s ? 1 : a.n - b.n)).forEach((r) => s.#take(r));
    if (s.#mine) s.#mine.next = s.#streams.get(s.#mine.s)?.recs.length ?? 0;
    await s.#resolveWriters();
    return s;
  }

  /** A record into this page's streams (checked, or loaded), with what it says. */
  #take(rec: Rec): void {
    let st = this.#streams.get(rec.s);
    if (rec.n === 0 && rec.b.k === 'key') {
      if (st) return;
      // The writer: known from the check (or saved after it); computed again lazily for loaded ones.
      st = { recs: [], writer: '', key: rec.b.key, heads: [] };
      this.#streams.set(rec.s, st);
    }
    if (!st || rec.n !== st.recs.length) return;
    st.recs.push(rec);
    st.heads.push(hex(fnv(rec.g, st.heads.length ? parseInt(st.heads[st.heads.length - 1].slice(0, 8), 16) : 0)));
    if (st.writer) this.#apply(rec, st.writer);
  }

  /** The user a loaded stream belongs to (its key's), then what its records say. */
  async #resolveWriters(): Promise<void> {
    for (const [s, st] of this.#streams) {
      if (st.writer) continue;
      st.writer = (await this.#o.verifier.userOf(st.key)) ?? '';
      if (st.writer) for (const r of st.recs.slice(0, this.#visible(s))) this.#apply(r, st.writer);
    }
  }

  /** How many of a stream's records count: all, or those before the place it was frozen at. */
  #visible(s: string): number {
    const n = this.#streams.get(s)?.recs.length ?? 0;
    const f = this.#forged.get(s);
    return f === undefined ? n : Math.min(n, f);
  }

  #apply(rec: Rec, writer: string): void {
    const f = this.#forged.get(rec.s);
    if (f !== undefined && rec.n >= f) return;
    const b = rec.b;
    const id = entryIdOf(rec.s, rec.n);
    const entries = this.entries as Map<string, Entry>;
    switch (b.k) {
      case 'key':
        return;
      case 'member':
        if (later(this.#memberAt.get(writer), b.at, rec.s)) {
          this.#memberAt.set(writer, [b.at, rec.s]);
          (this.members as Map<string, Member>).set(writer, b.m);
        }
        return this.#changed();
      case 'links':
        if (later(this.#linksAt.get(writer), b.at, rec.s)) {
          this.#linksAt.set(writer, [b.at, rec.s]);
          (this.links as Map<string, string[]>).set(writer, b.to);
        }
        return;
      case 'start':
        entries.set(id, { id, parent: null, kind: 'start', epoch: b.epoch, author: writer, seed: b.seed, decks: b.decks, seats: b.seats, version: b.version });
        break;
      case 'answer': {
        const e: Entry = { id, parent: b.parent, kind: 'answer', epoch: b.epoch, author: writer, seat: b.seat, option: b.option, human: b.human };
        if (b.hash) e.hash = b.hash;
        entries.set(id, e);
        break;
      }
      case 'rewind':
        entries.set(id, { id, parent: b.parent, kind: 'rewind', epoch: b.epoch, author: writer });
        break;
    }
    this.#entryListeners.forEach((f) => f([id]));
  }

  #changed(): void {
    this.#listeners.forEach((f) => f());
  }

  async #save(item: unknown, own = false): Promise<void> {
    try {
      await this.#store.save(encode(item), own);
    } catch (e) {
      console.warn('room: not saved:', e);
    }
  }

  // ---- Receiving -------------------------------------------------------------------------------

  receive(kind: Kind, data: Uint8Array, from: string): void {
    const x = parse(data);
    switch (kind) {
      case 'have':
        return this.#answer(x, from);
      case 'sum':
        if (toB64(data) !== this.#digest()) this.#ask(from);
        // The same as this page: nothing to wait for from that peer.
        else this.#heard(from);
        return;
      case 'proof': {
        const p = proofFromWire(x);
        if (p) void this.#proof(p, from);
        return;
      }
      case 'update':
      case 'diff': {
        const recs = (Array.isArray(x) ? x : []).map(recFromWire);
        const done = Promise.all(recs.map((r) => (r ? this.#offer(r, from) : this.#refuse(from, '', 'shape', '?'))));
        // A diff answers this page's question: heard once its records are in.
        if (kind === 'diff') void done.then(() => this.#heard(from));
        return;
      }
    }
  }

  /** In order per stream: each record waits for the one before it. */
  #offer(rec: Rec, from: string): Promise<void> {
    const run = (this.#chains.get(rec.s) ?? Promise.resolve()).then(() => this.#consider(rec, from));
    this.#chains.set(
      rec.s,
      run.catch(() => {}),
    );
    return run;
  }

  async #consider(rec: Rec, from: string): Promise<void> {
    const f = this.#forged.get(rec.s);
    if (f !== undefined && rec.n >= f) return;
    const st = this.#streams.get(rec.s);
    const have = st?.recs.length ?? 0;
    if (st && rec.n < have) {
      if (!sameBody(st.recs[rec.n], rec)) await this.#conflict(st.recs[rec.n], rec, from);
      return;
    }
    if (rec.n > have) {
      // Ahead of what this page holds: kept until the records before it come (a few thousand at most).
      let p = this.#pending.get(rec.s);
      if (!p) this.#pending.set(rec.s, (p = new Map()));
      if (p.size < 5000) p.set(rec.n, { rec, from });
      return;
    }
    const writer = await this.#check(rec, st);
    if (!writer) return this.#refuse(from, st?.writer ?? '', 'signature', entryIdOf(rec.s, rec.n));
    this.#take(rec);
    const now = this.#streams.get(rec.s)!;
    if (!now.writer) now.writer = writer;
    if (rec.n === 0) this.#apply(rec, writer);
    void this.#save(recToWire(rec));
    this.#pass(rec, from);
    if (rec.n === 0) for (const p of this.#proofsWaiting.filter((p) => p[0].s === rec.s)) void this.#proof(p, '');
    this.#changed();
    const next = this.#pending.get(rec.s)?.get(rec.n + 1);
    if (next) {
      this.#pending.get(rec.s)!.delete(rec.n + 1);
      await this.#consider(next.rec, next.from);
    }
  }

  /** The record's writer if it is theirs: record 0 by the key it names and the stream's id; any
   * other by the stream's key. */
  async #check(rec: Rec, st: Stream | undefined): Promise<string | null> {
    const sig = fromB64(rec.g);
    if (!sig || sig.length !== 64) return null;
    const v = this.#o.verifier;
    if (rec.n === 0) {
      if (rec.b.k !== 'key') return null;
      const { key, nonce } = rec.b;
      if ((await streamOf(key, nonce, this.#o.sha256)) !== rec.s) return null;
      const writer = await v.userOf(key);
      return writer && (await v.verify(key, sig, payloadOf(rec))) ? writer : null;
    }
    if (!st || rec.b.k === 'key') return null;
    return (await v.verify(st.key, sig, payloadOf(rec))) ? st.writer || ((await v.userOf(st.key)) ?? null) : null;
  }

  /** A second record for a place: proof of a forger if the writer signed it too; else a forgery by
   * whoever passed it on. */
  async #conflict(held: Rec, other: Rec, from: string): Promise<void> {
    const st = this.#streams.get(held.s)!;
    const sig = fromB64(other.g);
    const signed = !!sig && sig.length === 64 && (await this.#o.verifier.verify(st.key, sig, payloadOf(other)));
    if (!signed) return this.#refuse(from, st.writer, 'signature', entryIdOf(other.s, other.n));
    this.#learn([held, other], st.writer, from);
  }

  /** A proof from a peer: checked like the records it holds. */
  async #proof(p: [Rec, Rec], from: string): Promise<void> {
    const [a, b] = p;
    if (a.s !== b.s || a.n !== b.n || sameBody(a, b) || this.#forged.has(a.s)) return;
    const st = this.#streams.get(a.s);
    if (!st) {
      if (this.#proofsWaiting.length < 100) this.#proofsWaiting.push(p);
      return;
    }
    const v = this.#o.verifier;
    const ok = async (r: Rec) => {
      const sig = fromB64(r.g);
      return !!sig && sig.length === 64 && v.verify(st.key, sig, payloadOf(r));
    };
    if ((await ok(a)) && (await ok(b))) this.#learn(p, st.writer, from);
  }

  #learn(p: [Rec, Rec], writer: string, from: string): void {
    if (this.#forged.has(p[0].s)) return;
    this.#freeze(p);
    void this.#save({ proof: proofToWire(p) });
    this.#send('proof', encode(proofToWire(p)));
    this.#refuse(from, writer, 'forged', entryIdOf(p[0].s, p[0].n));
    this.#changed();
  }

  /** The stream counts only up to the place signed twice, for everyone who has the proof. */
  #freeze(p: [Rec, Rec]): void {
    const { s, n } = p[0];
    if (this.#forged.has(s)) return;
    this.#forged.set(s, n);
    this.#proofs.push(p);
    const st = this.#streams.get(s);
    const entries = this.entries as Map<string, Entry>;
    for (let k = n; k < (st?.recs.length ?? 0); k++) entries.delete(entryIdOf(s, k));
    // The writer's member and links records: the latest of what still counts.
    if (st?.writer) {
      (this.members as Map<string, Member>).delete(st.writer);
      (this.links as Map<string, string[]>).delete(st.writer);
      this.#memberAt.delete(st.writer);
      this.#linksAt.delete(st.writer);
      for (const [, other] of this.#streams)
        if (other.writer === st.writer)
          for (const r of other.recs.slice(0, this.#visible(other.recs[0].s))) if (r.b.k === 'member' || r.b.k === 'links') this.#apply(r, st.writer);
    }
    this.#entryListeners.forEach((f) => f([]));
  }

  #refuse(from: string, writer: string, why: Refusal['why'], at: string): void {
    const r: Refusal = { from, writer, why, at };
    this.refused.push(r);
    if (this.refused.length > 50) this.refused.shift();
    this.#refusalListeners.forEach((f) => f(r));
  }

  /** What a peer brought is passed on, so two who can't connect directly play through a third; only
   * to a peer the sender says it isn't connected to (it sent the others the record itself; passing
   * everything to everyone sent each answer about 12 times in a four-player room). A sender's list
   * out of date (a link just dropped) leaves a peer without it until the next digest, 5 s at most. */
  #pass(rec: Rec, from: string): void {
    if (!from) return;
    const theirs = new Set(this.links.get(from) ?? []);
    for (const peer of this.#links) if (peer !== from && !theirs.has(peer)) this.#send('update', encode([recToWire(rec)]), peer);
  }

  // ---- Catching up -----------------------------------------------------------------------------

  /** What this page holds: per stream, how many records and the running hash of the last (two
   * pages holding the same count of a stream but not the same records find out). */
  #vector(): Record<string, [number, string]> {
    const v: Record<string, [number, string]> = {};
    for (const [s, st] of this.#streams) {
      const n = this.#visible(s);
      if (n) v[s] = [n, st.heads[n - 1]];
    }
    return v;
  }

  #digest(): string {
    const pairs = Object.entries(this.#vector()).sort((a, b) => (a[0] < b[0] ? -1 : 1));
    return toB64(Uint8Array.from(hex(fnv(JSON.stringify(pairs))).match(/../g)!.map((h) => parseInt(h, 16))));
  }

  /** A peer's `have`: the records it misses; a stream whose records differ from its, whole (it
   * finds the place signed twice); and the proofs this page holds. */
  #answer(x: unknown, to: string): void {
    const theirs = (x && typeof x === 'object' ? x : {}) as Record<string, unknown>;
    const out: Rec[] = [];
    for (const [s, st] of this.#streams) {
      const n = this.#visible(s);
      const t = theirs[s];
      const [count, head] = Array.isArray(t) && int(t[0]) && str(t[1]) ? [t[0], t[1]] : [0, ''];
      const from = count > 0 && count <= n && st.heads[count - 1] !== head ? 0 : count;
      for (let k = from; k < n; k++) out.push(st.recs[k]);
    }
    this.#send('diff', encode(out.map(recToWire)), to);
    for (const p of this.#proofs) this.#send('proof', encode(proofToWire(p)), to);
  }

  #heard(peer: string): void {
    if (!this.#waiting.delete(peer)) return;
    this.#answered = true;
    if (!this.#waiting.size) return this.#caughtUp();
    if (peer === this.#asking) this.#askNext();
  }

  /** The first answer is in, or its peer went: the others, with what this page has now. */
  #askNext(): void {
    this.#asking = null;
    for (const p of this.#waiting) this.#ask(p);
  }

  /** Whether this page has what its peers had when it joined, so it may answer. */
  get ready(): boolean {
    return this.#ready;
  }

  #caughtUp(): void {
    if (this.#ready) return;
    this.#ready = true;
    this.#asking = null;
    this.#waiting.clear();
    this.#changed();
  }

  /** A peer connected: what it has that this page misses is asked for. While catching up, of one
   * peer at a time (section 5): the others are asked once its answer is in, for only what it
   * lacked, instead of each sending the whole game. */
  joined(peer: string): void {
    this.#links.add(peer);
    this.#writeLinks();
    if (this.#ready) return this.#ask(peer);
    this.#waiting.add(peer);
    if (this.#asking === null) {
      this.#asking = peer;
      this.#ask(peer);
    }
  }

  /** A peer went: no answer is awaited from it. (Caught up only if another one answered.) */
  left(peer: string): void {
    if (this.#links.delete(peer)) this.#writeLinks();
    if (!this.#waiting.delete(peer)) return;
    if (!this.#waiting.size) {
      this.#asking = null;
      if (this.#answered) this.#caughtUp();
    } else if (peer === this.#asking) this.#askNext();
  }

  /** Every few seconds: whatever was lost on the way is found again. Only a digest of what this page
   * holds goes out; a peer that holds something else asks with its vector. */
  tick(): void {
    this.#send('sum', fromB64(this.#digest())!);
    // While catching up, a question lost on the way, or its answer: asked again (one peer first).
    if (!this.#ready) for (const peer of this.#asking !== null ? [this.#asking] : this.#waiting) this.#ask(peer);
  }

  #ask(to?: string): void {
    this.#send('have', encode(this.#vector()), to);
  }

  // ---- Writing ---------------------------------------------------------------------------------

  /** The room is joined: this page signs as `me`. Its stream continues, or a new one begins (a new
   * page, or one that lost its storage); what waited to be written is written. */
  async joinedAs(me: string, signer: Signer): Promise<void> {
    this.me = me;
    this.#signer = signer;
    const mine = this.#mine && this.#streams.get(this.#mine.s)?.key === signer.key ? this.#mine : null;
    if (!mine) {
      const r = this.#o.random ?? Math.random;
      const nonce = toB64(Uint8Array.from({ length: 12 }, () => Math.floor(r() * 256)));
      const s = await streamOf(signer.key, nonce, this.#o.sha256);
      this.#mine = { s, next: 0, chain: this.#save({ mine: s }, true) };
      this.#write({ k: 'key', key: signer.key, nonce });
    }
    for (const b of this.#queued.splice(0)) this.#write(b);
    this.#writeLinks();
  }

  /** A record of this page's: in its state at once (it is this player's), then signed, saved, sent
   * (the guarantee, 3: a reload before saving loses it, and nobody has it). Its entry id. */
  #write(b: Body): string {
    const mine = this.#mine;
    const signer = this.#signer;
    if (!mine || !signer) {
      this.#queued.push(b);
      return '';
    }
    const rec: Rec = { s: mine.s, n: mine.next++, b, g: '' };
    if (b.k !== 'key') this.#apply(rec, this.me);
    mine.chain = mine.chain.then(async () => {
      rec.g = toB64(await signer.sign(payloadOf(rec)));
      await this.#save(recToWire(rec), true);
      // Into the stream only once saved: a diff serves from it, and a record sent before it was
      // saved could be forgotten by a reload and written again differently (a forger, to everyone).
      this.#take(rec);
      if (rec.n === 0) this.#streams.get(rec.s)!.writer = this.me;
      this.#send('update', encode([recToWire(rec)]));
    });
    this.#changed();
    return entryIdOf(rec.s, rec.n);
  }

  /** The id the next entry of this page's will have (online.svelte.ts records it as applied). */
  write(e: Omit<Entry, 'id' | 'author'>): string {
    switch (e.kind) {
      case 'start':
        return this.#write({ k: 'start', epoch: e.epoch, seed: e.seed!, decks: e.decks!, seats: e.seats!, version: e.version! });
      case 'rewind':
        return this.#write({ k: 'rewind', parent: e.parent!, epoch: e.epoch });
      case 'answer': {
        const b: Body = { k: 'answer', parent: e.parent!, epoch: e.epoch, seat: e.seat!, option: e.option!, human: !!e.human };
        if (e.hash) b.hash = e.hash;
        return this.#write(b);
      }
    }
  }

  setMember(m: Member): void {
    this.#write({ k: 'member', at: this.#now(), m });
  }

  /** This page's connections into its stream, when they changed. */
  #writeLinks(): void {
    if (!this.me) return;
    const now = [...this.#links].sort();
    const was = this.links.get(this.me);
    if (was && was.join() === now.join()) return;
    this.#write({ k: 'links', at: this.#now(), to: now });
  }

  /** Whole milliseconds (a record's `at` is an integer). */
  #now(): number {
    return Math.floor((this.#o.now ?? Date.now)());
  }

  /** Every record written by this page so far has been signed and saved. */
  settled(): Promise<void> {
    return this.#mine?.chain ?? Promise.resolve();
  }

  /** Told the ids of entries that came (the simulator's bookkeeping). */
  onEntries(f: (ids: string[]) => void): void {
    this.#entryListeners.push(f);
  }

  onChange(f: () => void): void {
    this.#listeners.push(f);
  }

  onRefused(f: (r: Refusal) => void): void {
    this.#refusalListeners.push(f);
  }

  destroy(): void {
    this.#listeners = [];
    this.#entryListeners = [];
  }
}

/** Whether a record at (at, stream) is later than the one held. */
function later(held: [number, string] | undefined, at: number, s: string): boolean {
  return !held || at > held[0] || (at === held[0] && s > held[1]);
}
