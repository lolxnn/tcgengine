// A room's records saved in this browser (multiplayer.md section 7, "Reload, crash"): one database
// per room, each record (and proof) under an increasing key; `save` resolves once it is written.
// Rooms saved before the signed streams (2026-11-30: Yjs, `tcg-room-<id>`) don't open: `oldRoom`.
import type { Store } from './sync';

const RECORDS = 'records';

const done = (t: IDBTransaction) =>
  new Promise<void>((ok, fail) => {
    t.oncomplete = () => ok();
    t.onerror = t.onabort = () => fail(t.error ?? new Error('IndexedDB transaction aborted'));
  });

const result = <T>(r: IDBRequest<T>) =>
  new Promise<T>((ok, fail) => {
    r.onsuccess = () => ok(r.result);
    r.onerror = () => fail(r.error);
  });

export const storeName = (room: string) => `tcg-log-${room}`;
const oldName = (room: string) => `tcg-room-${room}`;

export async function openStore(room: string): Promise<Store & { close(): void }> {
  const open = indexedDB.open(storeName(room));
  open.onupgradeneeded = () => {
    const db = open.result;
    if (!db.objectStoreNames.contains(RECORDS)) db.createObjectStore(RECORDS, { autoIncrement: true });
  };
  const db = await result(open);
  return {
    async load() {
      const t = db.transaction(RECORDS, 'readonly');
      return (await result(t.objectStore(RECORDS).getAll())) as Uint8Array[];
    },
    async save(item, own) {
      // This player's own records on disk before they are sent ('strict': Chrome otherwise says a
      // write is complete before it is flushed, and a killed browser comes back without records its
      // peers hold; written again differently, they would make it a forger to everyone). Others'
      // records are held by their writers too.
      const t = db.transaction(RECORDS, 'readwrite', { durability: own ? 'strict' : 'default' });
      t.objectStore(RECORDS).add(item);
      await done(t);
    },
    close: () => db.close(),
  };
}

/** This browser holds the room in the format before the signed streams, and not in the new one. */
export async function oldRoom(room: string): Promise<boolean> {
  const names = new Set((await indexedDB.databases?.().catch(() => [])) ?.map((d) => d.name) ?? []);
  return names.has(oldName(room)) && !names.has(storeName(room));
}

/** Delete this browser's copy of a room in the old format. */
export function deleteOldRoom(room: string): Promise<void> {
  return new Promise((ok) => {
    const r = indexedDB.deleteDatabase(oldName(room));
    r.onsuccess = r.onerror = r.onblocked = () => ok();
  });
}
