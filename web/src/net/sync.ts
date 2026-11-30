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

/** update: Yjs updates; have: a state vector; diff: the answer to one, what the asker misses. */
export type Kind = 'update' | 'have' | 'diff';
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

export class Sync {
  readonly doc = new Y.Doc();
  readonly entries = this.doc.getMap<Entry>('entries');
  readonly members = this.doc.getMap<Member>('members');
  #store: Store;
  #send: Send;
  #random: () => number;
  #saved = 0;
  #listeners: (() => void)[] = [];
  /** Caught up (section 5: a peer answers nothing until it has synchronized); then for good. */
  #ready = false;
  /** Peers connected whose answer to this page's first question hasn't come. */
  #waiting = new Set<string>();
  #answered = false;

  private constructor(store: Store, send: Send, o: Options) {
    this.#store = store;
    this.#send = send;
    this.#random = o.random ?? Math.random;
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
      // What a peer brought is passed on too: two who can't connect directly play through a third.
      // (Nothing new makes no update, so this ends.)
      this.#send('update', u);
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
    Y.applyUpdate(this.doc, data, from);
    if (kind === 'diff' && this.#waiting.delete(from)) {
      this.#answered = true;
      if (!this.#waiting.size) this.#caughtUp();
    }
  }

  /** Whether this page has what its peers had when it joined, so it may write. */
  get ready(): boolean {
    return this.#ready;
  }

  #caughtUp(): void {
    if (this.#ready) return;
    this.#ready = true;
    this.#changed();
  }

  /** A peer connected: what it has that this page misses is asked for. */
  joined(peer: string): void {
    if (!this.#ready) this.#waiting.add(peer);
    this.#ask(peer);
  }

  /** A peer went: no answer is awaited from it. (Caught up only if another one answered.) */
  left(peer: string): void {
    if (this.#waiting.delete(peer) && !this.#waiting.size && this.#answered) this.#caughtUp();
  }

  /** Every few seconds: whatever was lost on the way is asked for again. */
  tick(): void {
    this.#ask();
  }

  #ask(to?: string): void {
    this.#send('have', Y.encodeStateVector(this.doc), to);
  }

  #newClient(): void {
    // A client id of its own for each entry: Yjs applies one client's updates in order, so a lost
    // entry would hold back the later ones (multiplayer.md, "What we don't write").
    this.doc.clientID = Math.floor(this.#random() * Number.MAX_SAFE_INTEGER);
  }

  write(e: Entry): void {
    this.#newClient();
    this.doc.transact(() => this.entries.set(e.id, e), MINE);
  }

  setMember(user: string, m: Member): void {
    this.#newClient();
    this.doc.transact(() => this.members.set(user, m), MINE);
  }

  onChange(f: () => void): void {
    this.#listeners.push(f);
  }

  destroy(): void {
    this.doc.destroy();
  }
}
