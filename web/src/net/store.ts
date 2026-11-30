// A room's document saved in this browser (multiplayer.md section 7, "Reload, crash"). The layout is
// y-indexeddb's (one database per room, its updates under increasing keys), so rooms saved by it
// open here; unlike it, `save` says when the update is written.
import type { Store } from './sync';

const UPDATES = 'updates';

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

export async function openStore(name: string): Promise<Store & { close(): void }> {
  const open = indexedDB.open(name);
  open.onupgradeneeded = () => {
    const db = open.result;
    if (!db.objectStoreNames.contains(UPDATES)) db.createObjectStore(UPDATES, { autoIncrement: true });
    if (!db.objectStoreNames.contains('custom')) db.createObjectStore('custom');
  };
  const db = await result(open);
  return {
    async load() {
      const t = db.transaction(UPDATES, 'readonly');
      return (await result(t.objectStore(UPDATES).getAll())) as Uint8Array[];
    },
    async save(u) {
      const t = db.transaction(UPDATES, 'readwrite');
      t.objectStore(UPDATES).add(u);
      await done(t);
    },
    async compact(state) {
      // One transaction: the merged update in, and every key before it out.
      const t = db.transaction(UPDATES, 'readwrite');
      const s = t.objectStore(UPDATES);
      const add = s.add(state);
      add.onsuccess = () => s.delete(IDBKeyRange.upperBound(add.result, true));
      await done(t);
    },
    close: () => db.close(),
  };
}
