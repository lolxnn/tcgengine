// The shared document and how peers keep it the same (docs/architectures/multiplayer.md, "What we
// don't write" and section 5): Yjs, a store and a wire, with no network or storage of its own. The
// browser gives it IndexedDB and Trystero (room.ts); the simulator gives it memory and a simulated
// network (sim/). Imports nothing at run time but Yjs, so Node runs it as it is.
import * as Y from 'yjs';
import type { Entry } from './history';
import type { Member } from './room';

/** Where the document is saved: every update, in order. `save` resolves once it is written. */
export interface Store {
  load(): Promise<Uint8Array[]>;
  save(update: Uint8Array): Promise<void>;
  /** Replace everything saved by one update holding it all. */
  compact(state: Uint8Array): Promise<void>;
}

/** update: Yjs updates; have: a state vector; diff: the answer to one, what the asker misses; sum:
 * a digest of a state vector, answered with `have` by a peer whose own differs. */
export type Kind = 'update' | 'have' | 'diff' | 'sum';
/** To one peer, or (no `to`) to every peer connected. */
export type Send = (kind: Kind, data: Uint8Array, to?: string) => void;

export interface Options {
  /** Randomness for Yjs client ids (the simulator's is seeded). */
  random?: () => number;
  /** Runs `f` after `ms` (the simulator's clock is virtual). */
  later?: (ms: number, f: () => void) => void;
}

/** Updates saved one by one before they are merged into one (as y-indexeddb did). */
const COMPACT_AFTER = 500;
/** With no peer connected this long after loading, the page is caught up with what it has. */
export const ALONE_MS = 5000;
const LOADED = Symbol('loaded');
const MINE = Symbol('mine');
const ANSWERED = Symbol('answered');

/** 8 bytes for a state vector: two FNV-1a hashes of its (client, clock) pairs in client order (Yjs's
 * encoding follows insertion order, which differs between peers holding the same). */
export function digest(doc: Y.Doc): Uint8Array {
  const pairs = [...Y.decodeStateVector(Y.encodeStateVector(doc))].sort((a, b) => a[0] - b[0]);
  let h1 = 0x811c9dc5;
  let h2 = 0x01000193 ^ pairs.length;
  for (const [client, clock] of pairs)
    for (const n of [client, clock])
      for (let k = 0; k < 7; k++) {
        const byte = Math.floor(n / 256 ** k) & 0xff;
        h1 = Math.imul(h1 ^ byte, 0x01000193);
        h2 = Math.imul(h2 ^ byte ^ 0x5b, 0x01000193) ^ (h1 >>> 13);
      }
  const out = new Uint8Array(8);
  new DataView(out.buffer).setUint32(0, h1 >>> 0);
  new DataView(out.buffer).setUint32(4, h2 >>> 0);
  return out;
}

const same = (a: Uint8Array, b: Uint8Array) => a.length === b.length && a.every((x, i) => x === b[i]);

/** An entry as the document keeps it (netcode review 5: 189 bytes an entry as an object, its keys
 * spelled out each time): an array, by kind. The id is the map's key. Answers carry no author: the
 * seat says who (`allowed`). Entries saved as objects, before 2026-11-30, are read as they are. */
type Packed =
  | ['s', number, string, number, string[], string[], string] // start: epoch, author, seed, decks, seats, version
  | ['a', string, number, number, number, 0 | 1, string?] // answer: parent, epoch, seat, option, human, hash
  | ['r', string, number, string]; // rewind: parent (the entry gone back to), epoch, author

function pack(e: Entry): Packed {
  if (e.kind === 'start') return ['s', e.epoch, e.author, e.seed!, e.decks!, e.seats!, e.version!];
  if (e.kind === 'rewind') return ['r', e.parent!, e.epoch, e.author];
  const a: Packed = ['a', e.parent!, e.epoch, e.seat!, e.option!, e.human ? 1 : 0];
  if (e.hash) a.push(e.hash);
  return a;
}

function unpack(id: string, v: Packed | Entry): Entry {
  if (!Array.isArray(v)) return v;
  switch (v[0]) {
    case 's':
      return { id, parent: null, kind: 'start', epoch: v[1], author: v[2], seed: v[3], decks: v[4], seats: v[5], version: v[6] };
    case 'r':
      return { id, parent: v[1], kind: 'rewind', epoch: v[2], author: v[3] };
    case 'a': {
      const e: Entry = { id, parent: v[1], kind: 'answer', epoch: v[2], author: '', seat: v[3], option: v[4], human: v[5] === 1 };
      if (v[6]) e.hash = v[6];
      return e;
    }
  }
}

export class Sync {
  readonly doc = new Y.Doc();
  readonly #log = this.doc.getMap<Packed | Entry>('entries');
  /** The entries, read from the document (kept up to date with it). */
  readonly entries: ReadonlyMap<string, Entry> = new Map();
  readonly members = this.doc.getMap<Member>('members');
  /** Who each page is connected to, by user id (each page writes its own): what to pass on. */
  readonly links = this.doc.getMap<string[]>('links');
  /** This page's user id, once the room is joined ('' before: its links aren't written). */
  me = '';
  /** The room is joined: this page's record replaces what a page before it wrote. */
  joinedAs(me: string): void {
    this.me = me;
    this.#writeLinks();
  }
  /** The peers this page is connected to. */
  #links = new Set<string>();
  #store: Store;
  #send: Send;
  #saved = 0;
  #entryListeners: ((ids: string[]) => void)[] = [];
  #listeners: (() => void)[] = [];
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
    // One Yjs client per page load (netcode review 5). Yjs applies one client's updates in order, so
    // a lost one holds back this page's later ones until a digest finds it again; they wait anyway,
    // since each entry follows the one before. One client per entry made the state vector grow
    // with the game (35 KB at 4,000 answers).
    this.doc.clientID = Math.floor((o.random ?? Math.random)() * 2 ** 32);
    const entries = this.entries as Map<string, Entry>;
    this.#log.observe((ev) => {
      const ids = [...ev.keysChanged];
      for (const id of ids) {
        const v = this.#log.get(id);
        if (v === undefined) entries.delete(id);
        else entries.set(id, unpack(id, v));
      }
      this.#entryListeners.forEach((f) => f(ids));
    });
    (o.later ?? ((ms, f) => void setTimeout(f, ms)))(ALONE_MS, () => {
      if (!this.#waiting.size) this.#caughtUp();
    });
  }

  /** The document as saved, then kept saved and sent. */
  static async open(store: Store, send: Send, o: Options = {}): Promise<Sync> {
    const s = new Sync(store, send, o);
    const saved = await store.load();
    Y.transact(s.doc, () => saved.forEach((u) => Y.applyUpdate(s.doc, u)), LOADED);
    s.doc.on('update', (u: Uint8Array, origin: unknown) => s.#updated(u, origin));
    return s;
  }

  #updated(u: Uint8Array, origin: unknown): void {
    if (origin === LOADED) return;
    if (origin === MINE) {
      // Saved, then sent (the guarantee, 3): a reload in between can't leave a peer holding an
      // answer this page has forgotten, and would write again. Sent if saving fails all the same:
      // then the peers' copies are the only ones.
      void this.#save(u).finally(() => this.#send('update', u));
    } else {
      void this.#save(u);
      // What a peer brought is passed on, so two who can't connect directly play through a third
      // (nothing new makes no update, so this ends); only to a peer the sender says it isn't
      // connected to, since it sent the others the update itself. Passing it to everyone sent each
      // answer about 12 times in a four-player room. A sender's list out of date (a link just
      // dropped) leaves a peer without it until the next digest, 5 s at most.
      if (typeof origin === 'string') {
        const theirs = new Set(this.links.get(origin) ?? []);
        for (const peer of this.#links) if (peer !== origin && !theirs.has(peer)) this.#send('update', u, peer);
      }
    }
    this.#changed();
  }

  #changed(): void {
    this.#listeners.forEach((f) => f());
  }

  async #save(u: Uint8Array): Promise<void> {
    try {
      await this.#store.save(u);
      if (++this.#saved >= COMPACT_AFTER) {
        this.#saved = 0;
        await this.#store.compact(Y.encodeStateAsUpdate(this.doc));
      }
    } catch (e) {
      console.warn('room: not saved:', e);
    }
  }

  receive(kind: Kind, data: Uint8Array, from: string): void {
    if (kind === 'have') return this.#send('diff', Y.encodeStateAsUpdate(this.doc, data), from);
    if (kind === 'sum') {
      if (!same(data, digest(this.doc))) this.#ask(from);
      // The same as this page: nothing to wait for from that peer.
      else this.#heard(from);
      return;
    }
    // A diff answers this page's question: not passed on (a peer that misses some of it too finds
    // out from the next digest), or a page that rejoins would send the whole game on to everyone.
    Y.applyUpdate(this.doc, data, kind === 'diff' ? ANSWERED : from);
    if (kind === 'diff') this.#heard(from);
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

  /** Whether this page has what its peers had when it joined, so it may write. */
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
   * has goes out; a peer that has something else asks with its state vector (netcode review 4: the
   * vector itself, every 5 s to every peer, was most of the traffic of a quiet room). */
  tick(): void {
    this.#send('sum', digest(this.doc));
    // While catching up, a question lost on the way, or its answer: asked again (one peer first).
    if (!this.#ready) for (const peer of this.#asking !== null ? [this.#asking] : this.#waiting) this.#ask(peer);
  }

  #ask(to?: string): void {
    this.#send('have', Y.encodeStateVector(this.doc), to);
  }

  /** This page's connections into the document, when they changed. */
  #writeLinks(): void {
    if (!this.me) return;
    const now = [...this.#links].sort();
    const was = this.links.get(this.me);
    if (was && was.join() === now.join()) return;
    this.doc.transact(() => this.links.set(this.me, now), MINE);
  }

  write(e: Entry): void {
    this.doc.transact(() => this.#log.set(e.id, pack(e)), MINE);
  }

  setMember(user: string, m: Member): void {
    this.doc.transact(() => this.members.set(user, m), MINE);
  }

  /** Told the ids of entries that came or changed (the simulator's bookkeeping). */
  onEntries(f: (ids: string[]) => void): void {
    this.#entryListeners.push(f);
  }

  onChange(f: () => void): void {
    this.#listeners.push(f);
  }

  destroy(): void {
    this.doc.destroy();
  }
}
