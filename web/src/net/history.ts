// The shared history (docs/architectures/multiplayer.md, section 4): what an entry is, and which
// branch of them is the game now. Pure: no network, no storage, no engine.

export interface Entry {
  id: string;
  /** The entry it follows: for a rewind, the one play goes back to (that entry stays). */
  parent: string | null;
  epoch: number;
  /** The writer's user id; '' for an answer (its seat says who: `allowed`). Nothing verifies it
   * yet (netcode review 6, signed entries). */
  author: string;
  kind: 'start' | 'answer' | 'rewind';
  /** start: the game, and who sits where (user ids). */
  seed?: number;
  decks?: string[];
  seats?: string[];
  version?: string;
  /** answer: the seat that decided, the option's index, whether a person chose it. */
  seat?: number;
  option?: number;
  human?: boolean;
  /** The state hash after this answer (the last of a batch has it). */
  hash?: string;
}

export interface Branch {
  /** The start, then the answers, in order. */
  path: Entry[];
  /** What the next answer follows. */
  tip: string;
  epoch: number;
}

/** The start and the answers up to entry `id`; null when one of them is missing. */
export function pathTo(all: ReadonlyMap<string, Entry>, id: string): Entry[] | null {
  const out: Entry[] = [];
  const seen = new Set<string>();
  let at: string | null = id;
  while (at !== null) {
    const e: Entry | undefined = all.get(at);
    if (!e || seen.has(at)) return null;
    seen.add(at);
    if (e.kind !== 'rewind') out.push(e);
    if (e.kind === 'start') return out.reverse();
    at = e.parent;
  }
  return null;
}

const text = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);

/** How many answers of `epoch` follow `id` at most (iterative: a game has thousands). */
function heights(children: ReadonlyMap<string, Entry[]>, from: string, epoch: number, memo: Map<string, number>): number {
  const stack: [string, boolean][] = [[from, false]];
  while (stack.length) {
    const [id, done] = stack.pop()!;
    if (memo.has(id)) continue;
    const next = (children.get(id) ?? []).filter((e) => e.epoch === epoch);
    if (done) memo.set(id, next.reduce((m, e) => Math.max(m, 1 + memo.get(e.id)!), 0));
    else {
      stack.push([id, true]);
      for (const e of next) if (!memo.has(e.id)) stack.push([e.id, false]);
    }
  }
  return memo.get(from)!;
}

/** The branch that is the game now. Starts and rewinds begin an epoch; the greatest (epoch, author,
 * id) of those whose history is complete wins, so every peer with the same entries picks the same
 * one. Then its answers, in order. Of two at one place (section 7, double writer), the one more
 * answers follow wins, then the smaller id: an answer a page forgot and wrote again, reaching the
 * table late, doesn't undo what was played after the second. */
export function current(all: ReadonlyMap<string, Entry>): Branch | null {
  const children = new Map<string, Entry[]>();
  const roots: Entry[] = [];
  for (const e of all.values()) {
    if (e.kind !== 'answer') roots.push(e);
    else if (e.parent !== null) {
      const l = children.get(e.parent);
      if (l) l.push(e);
      else children.set(e.parent, [e]);
    }
  }
  roots.sort((a, b) => b.epoch - a.epoch || text(b.author, a.author) || text(b.id, a.id));
  for (const root of roots) {
    const path = pathTo(all, root.id);
    if (!path) continue;
    let tip = root.id;
    const memo = new Map<string, number>();
    for (;;) {
      const here = (children.get(tip) ?? []).filter((e) => e.epoch === root.epoch);
      const height = (e: Entry) => (here.length > 1 ? heights(children, e.id, root.epoch, memo) : 0);
      const next = here.sort((a, b) => height(b) - height(a) || text(a.id, b.id))[0];
      if (!next) return { path, tip, epoch: root.epoch };
      path.push(next);
      tip = next.id;
    }
  }
  return null;
}

/** The epoch a new start or rewind begins. */
export function nextEpoch(all: ReadonlyMap<string, Entry>): number {
  let m = -1;
  for (const e of all.values()) m = Math.max(m, e.epoch);
  return m + 1;
}

/** Section 6: for now, only an answer for a seat that isn't deciding is refused. (Who wrote it isn't
 * known yet: until entries are signed, an author field would be the writer's word anyway.) */
export function allowed(e: Entry, _start: Entry, decider: number): boolean {
  if (e.kind !== 'answer') return true;
  return e.seat === decider;
}

/** A new entry's id: 72 random bits, 12 characters (base64url). */
export function entryId(random: () => number = () => crypto.getRandomValues(new Uint32Array(1))[0] / 2 ** 32): string {
  const abc = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_';
  let s = '';
  for (let i = 0; i < 12; i++) s += abc[Math.floor(random() * 64)];
  return s;
}
