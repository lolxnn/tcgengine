// A room: the shared document (Yjs), saved in this browser, carried between peers by Trystero. The
// only module that knows either library.
import { IndexeddbPersistence } from 'y-indexeddb';
import * as Y from 'yjs';
import type { Entry } from './history';

export interface Member {
  name: string;
  deck: string;
  version: string;
  joined: number;
  /** Watches instead of playing (a seat is never theirs). */
  watch?: boolean;
}

export interface Room {
  me: string;
  entries(): ReadonlyMap<string, Entry>;
  members(): ReadonlyMap<string, Member>;
  connected(): ReadonlySet<string>;
  write(e: Entry): void;
  setMember(m: Member): void;
  onChange(f: () => void): void;
  leave(): Promise<void>;
}

/** Not a project's name: public signalling relays see a hash of it. */
const APP = '7c1f0b52-3c0e-4a1d-9b57-2f6d8f0c9a41';

export const newId = (): string => {
  const b = crypto.getRandomValues(new Uint8Array(16));
  return [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
};

export async function openRoom(id: string): Promise<Room> {
  // One tab per room: two would answer for the same player.
  const free = await new Promise<boolean>((done) => {
    void navigator.locks.request(`tcg-room-${id}`, { ifAvailable: true }, (lock) => {
      done(!!lock);
      return lock ? new Promise<void>(() => {}) : undefined;
    });
  });
  if (!free) throw new Error('This room is already open in another tab.');

  const doc = new Y.Doc();
  const saved = new IndexeddbPersistence(`tcg-room-${id}`, doc);
  await saved.whenSynced;
  void navigator.storage?.persist?.();
  const entries = doc.getMap<Entry>('entries');
  const members = doc.getMap<Member>('members');

  // A relay of our own instead of the public ones: `?relay=ws://…` (tests), or the path on this
  // server that the build was made for (the Dockerfile). `?relay=public`: the public ones anyway.
  const asked = new URLSearchParams(location.search).get('relay');
  const own = import.meta.env.VITE_RELAY as string | undefined;
  const here = own ? `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}${own}` : null;
  const relay = asked === 'public' ? null : (asked ?? here);
  const room = relay
    ? (await import('@trystero-p2p/ws-relay')).joinRoom({ appId: APP, relayConfig: { urls: [relay] } }, id)
    : (await import('trystero')).joinRoom({ appId: APP }, id);
  const me = (await room.getSelf()).userId;

  const listeners: (() => void)[] = [];
  const changed = () => listeners.forEach((f) => f());
  const update = room.makeAction<Uint8Array>('update');
  // "I have this much": answered with what's missing.
  const have = room.makeAction<Uint8Array>('have');
  const quiet = (p: Promise<unknown>) => void p.catch(() => {});
  const ask = (target?: string) => quiet(have.send(Y.encodeStateVector(doc), target ? { target } : undefined));

  update.onMessage((u) => Y.applyUpdate(doc, u, 'peer'));
  have.onMessage((v, { peerId }) => {
    quiet(update.send(Y.encodeStateAsUpdate(doc, v), { target: peerId }));
  });
  doc.on('update', (u: Uint8Array, origin: unknown) => {
    // What a peer brought is passed on too: two who can't connect directly play through a third.
    // (Nothing new makes no update, so this ends.)
    if (origin !== saved) quiet(update.send(u));
    changed();
  });
  room.onPeerJoin(
    ({ peerId }) => {
      ask(peerId);
      changed();
    },
    { replay: true },
  );
  room.onPeerLeave(changed);
  // Whatever was lost on the way is asked for again.
  const timer = setInterval(() => ask(), 5000);

  return {
    me,
    entries: () => new Map(entries.entries()),
    members: () => new Map(members.entries()),
    connected: () => new Set(Object.keys(room.getUsers())),
    write(e) {
      // A client id of its own for each entry: Yjs applies one client's updates in order, so a lost
      // entry would hold back the later ones (multiplayer.md, "What we don't write").
      doc.clientID = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
      entries.set(e.id, e);
    },
    setMember(m) {
      doc.clientID = Math.floor(Math.random() * Number.MAX_SAFE_INTEGER);
      members.set(me, m);
    },
    onChange: (f) => void listeners.push(f),
    async leave() {
      clearInterval(timer);
      await room.leave();
      await saved.destroy();
    },
  };
}
