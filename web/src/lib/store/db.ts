// The browser's database (IndexedDB, on the `idb` library): the only module that knows it
// (docs/architectures/web.md §5.4).
//
// Two builds share it (the current one and the previous one, §5.6), so its schema only ever adds:
// new stores, new indexes, new optional fields; nothing is renamed or removed. A build opens it
// without asking for a version (an older build asking for its own lower one would fail with
// VersionError), and only when a store or index it needs is missing does it reopen with the next
// version to add it.
//
// The trap: a transaction commits by itself as soon as the code awaits anything that isn't this
// database. A transaction never spans a fetch, an engine call or a timer.
import { openDB, type DBSchema, type IDBPDatabase } from 'idb';
import type { AnswerRecord, Deck, GameHeader } from './types';

export interface Schema extends DBSchema {
  games: { key: string; value: GameHeader; indexes: { updated: number; source: string } };
  answers: { key: [string, number]; value: AnswerRecord };
  decks: { key: string; value: Deck; indexes: { updated: number } };
}

export type Db = IDBPDatabase<Schema>;

const NAME = 'tcg';

/** What this build needs: each store with its indexes. */
const NEEDS: Record<string, { keyPath: string | string[]; indexes: [string, string][] }> = {
  games: { keyPath: 'id', indexes: [['updated', 'updated'], ['source', 'source']] },
  answers: { keyPath: ['game', 'i'], indexes: [] },
  decks: { keyPath: 'id', indexes: [['updated', 'updated']] },
};

function missing(db: IDBPDatabase<Schema>): boolean {
  const names = db.objectStoreNames as unknown as DOMStringList;
  for (const [store, need] of Object.entries(NEEDS)) {
    if (!names.contains(store)) return true;
    // A read-only look: it ends by itself (aborting it rejected `tx.done`, idb's promise, with an
    // AbortError nobody awaited: three uncaught errors on every page load).
    const tx = db.transaction(store as 'games' | 'answers' | 'decks');
    const idx = tx.store.indexNames as unknown as DOMStringList;
    if (need.indexes.some(([n]) => !idx.contains(n))) return true;
  }
  return false;
}

let opening: Promise<Db> | null = null;

// Another tab (perhaps the other build) needs a newer version: this connection lets it go, and the
// next call opens the database again.
function release(d: Db): void {
  d.close();
  opening = null;
}

export function db(): Promise<Db> {
  opening ??= (async () => {
    let d: Db = await openDB<Schema>(NAME, undefined, { blocking: () => release(d) });
    if (!missing(d)) return d;
    const next = d.version + 1;
    d.close();
    d = await openDB<Schema>(NAME, next, {
      upgrade(up, _old, _new, tx) {
        for (const [store, need] of Object.entries(NEEDS)) {
          const names = up.objectStoreNames as unknown as DOMStringList;
          const s = names.contains(store)
            ? tx.objectStore(store as 'games' | 'answers' | 'decks')
            : up.createObjectStore(store as 'games' | 'answers' | 'decks', { keyPath: need.keyPath });
          const idx = s.indexNames as unknown as DOMStringList;
          for (const [n, path] of need.indexes) if (!idx.contains(n)) (s as unknown as IDBObjectStore).createIndex(n, path);
        }
      },
      blocking: () => release(d),
    });
    return d;
  })();
  return opening;
}
