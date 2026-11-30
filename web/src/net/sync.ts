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

/** update: Yjs updates; have: a state vector, answered with what the sender misses. */
export type Kind = 'update' | 'have';
/** To one peer, or (no `to`) to every peer connected. */
export type Send = (kind: Kind, data: Uint8Array, to?: string) => void;

export interface Options {
  /** Randomness for Yjs client ids (the simulator's is seeded). */
  random?: () => number;
}

/** Updates saved one by one before they are merged into one (as y-indexeddb did). */
const COMPACT_AFTER = 500;
const LOADED = Symbol('loaded');

export class Sync {
  readonly doc = new Y.Doc();
  readonly entries = this.doc.getMap<Entry>('entries');
  readonly members = this.doc.getMap<Member>('members');
  #store: Store;
  #send: Send;
  #random: () => number;
  #saved = 0;
  #listeners: (() => void)[] = [];

  private constructor(store: Store, send: Send, o: Options) {
    this.#store = store;
    this.#send = send;
    this.#random = o.random ?? Math.random;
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
    void this.#save(u);
    // What a peer brought is passed on too: two who can't connect directly play through a third.
    // (Nothing new makes no update, so this ends.)
    this.#send('update', u);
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
    if (kind === 'update') Y.applyUpdate(this.doc, data, from);
    else this.#send('update', Y.encodeStateAsUpdate(this.doc, data), from);
  }

  /** A peer connected: what it has that this page misses is asked for. */
  joined(peer: string): void {
    this.#ask(peer);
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
    this.entries.set(e.id, e);
  }

  setMember(user: string, m: Member): void {
    this.#newClient();
    this.members.set(user, m);
  }

  onChange(f: () => void): void {
    this.#listeners.push(f);
  }

  destroy(): void {
    this.doc.destroy();
  }
}
