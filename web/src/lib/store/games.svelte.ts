// The saved games (docs/architectures/web.md §5.2): headers and answers in the browser's database.
// Every change is told to the other tabs, so their lists follow.
import { db } from './db';
import type { AnswerRecord, GameHeader, StoreMessage } from './types';

const CHANNEL = 'tcg-store';

export const newGameId = (): string => {
  const b = crypto.getRandomValues(new Uint8Array(9));
  return [...b].map((x) => x.toString(36).padStart(2, '0')).join('').slice(0, 14);
};

/** The replay text, split as the store keeps it: its head and its answers. */
export function splitReplay(text: string): { head: string; answers: string[] } {
  const at = text.lastIndexOf('\nanswers');
  if (at < 0) throw new Error('not a tcg replay');
  return {
    head: text.slice(0, at + 1),
    answers: text
      .slice(at + '\nanswers'.length)
      .trim()
      .split(/\s+/)
      .filter(Boolean),
  };
}

export const joinReplay = (head: string, answers: string[]): string => `${head}answers ${answers.join(' ')}\n`;

class Games {
  /** The games to list (not deleted), the newest first. */
  list = $state.raw<GameHeader[]>([]);
  loaded = $state(false);
  #channel: BroadcastChannel | null = null;
  #askedPersist = false;

  constructor() {
    if (typeof BroadcastChannel === 'undefined') return;
    this.#channel = new BroadcastChannel(CHANNEL);
    this.#channel.onmessage = (e: MessageEvent<StoreMessage>) => {
      // A message this build doesn't know (the other build's, a newer version) is ignored.
      if (e.data?.v === 1 && e.data.kind === 'games') void this.refresh();
    };
  }

  #told(id?: string): void {
    this.#channel?.postMessage({ v: 1, kind: 'games', id } satisfies StoreMessage);
  }

  async refresh(): Promise<void> {
    const all = await (await db()).getAllFromIndex('games', 'updated');
    this.list = all.filter((g) => !g.deleted).reverse();
    this.loaded = true;
  }

  async get(id: string): Promise<GameHeader | undefined> {
    return (await db()).get('games', id);
  }

  async bySource(source: string): Promise<GameHeader | undefined> {
    const found = await (await db()).getAllFromIndex('games', 'source', source);
    return found.find((g) => !g.deleted);
  }

  /** A game's answers, in order. */
  async answers(id: string): Promise<AnswerRecord[]> {
    return (await db()).getAll('answers', IDBKeyRange.bound([id, 0], [id, Infinity]));
  }

  async replayText(id: string): Promise<string | null> {
    const h = await this.get(id);
    if (!h) return null;
    return joinReplay(h.head, (await this.answers(id)).map((r) => r.a));
  }

  async create(h: GameHeader, answers: AnswerRecord[]): Promise<void> {
    const d = await db();
    const tx = d.transaction(['games', 'answers'], 'readwrite');
    await Promise.all([tx.objectStore('games').put(h), ...answers.map((r) => tx.objectStore('answers').put(r)), tx.done]);
    this.#told(h.id);
    void this.refresh();
    // Kept even when the browser is short of space: asked once, when there is something to keep.
    if (!this.#askedPersist) {
      this.#askedPersist = true;
      void navigator.storage?.persist?.();
    }
  }

  /**
   * The game's answers from `from` on become `records`, and its header takes `patch`, in one
   * transaction, only if it still has `expected` answers: what this page last wrote or read. A
   * write from anywhere else since (another tab) refuses it, so a game never forks.
   */
  async write(id: string, expected: number, from: number, records: Omit<AnswerRecord, 'game' | 'i'>[], patch: Partial<GameHeader>): Promise<boolean> {
    const d = await db();
    const tx = d.transaction(['games', 'answers'], 'readwrite');
    const games = tx.objectStore('games');
    const answers = tx.objectStore('answers');
    const h = await games.get(id);
    if (!h || h.deleted || h.answers !== expected) {
      tx.abort();
      await tx.done.catch(() => {});
      return false;
    }
    if (from < expected) await answers.delete(IDBKeyRange.bound([id, from], [id, expected - 1]));
    // Every request awaited with the transaction: if it fails, one rejection (the caller's), not one
    // unheard AbortError per answer.
    await Promise.all([
      ...records.map((r, k) => answers.put({ ...r, game: id, i: from + k })),
      games.put({ ...h, ...patch, answers: from + records.length, updated: Date.now() }),
      tx.done,
    ]);
    this.#told(id);
    return true;
  }

  /** Changes a header only (its answers stay). */
  async patch(id: string, patch: Partial<GameHeader>): Promise<void> {
    const d = await db();
    const tx = d.transaction('games', 'readwrite');
    const h = await tx.store.get(id);
    if (h) await tx.store.put({ ...h, ...patch, updated: Date.now() });
    await tx.done;
    this.#told(id);
    void this.refresh();
  }

  /** Deleted: its answers go, its header stays as the tombstone. */
  async remove(id: string): Promise<void> {
    const d = await db();
    const tx = d.transaction(['games', 'answers'], 'readwrite');
    const h = await tx.objectStore('games').get(id);
    await tx.objectStore('answers').delete(IDBKeyRange.bound([id, 0], [id, Infinity]));
    if (h) await tx.objectStore('games').put({ ...h, deleted: Date.now(), updated: Date.now(), answers: 0 });
    await tx.done;
    this.#told(id);
    void this.refresh();
  }
}

export const games = new Games();
