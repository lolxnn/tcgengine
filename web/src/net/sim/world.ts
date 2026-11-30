// Simulated peers (multiplayer.md section 8: the history's rules are tested in Node over simulated
// peers). Each peer is the page's own `Sync` over a store in memory; between them a network that
// loses, repeats, delays and reorders, splits, and peers that reload, lose their storage, race
// rewinds and answer for their seat. Seeded and on a virtual clock, so a failing seed replays.
// Run: `npm run test:net` (the checks), `node src/net/sim/report.ts` (the numbers).
import * as Y from 'yjs';
import { allowed, current, entryId, nextEpoch, type Branch, type Entry } from '../history.ts';
import { Sync, type Kind, type Store } from '../sync.ts';

export interface Faults {
  /** Chance a message is lost, and that one is delivered twice. */
  loss: number;
  dup: number;
  /** A message's time on the way, ms (spread: messages overtake each other). */
  delay: [number, number];
  /** How long a save takes, ms: a reload inside it loses what was being saved. */
  save: [number, number];
  /** Mean ms between reloads of some peer; between losses of a peer's storage; 0: never. */
  reloadEvery: number;
  wipeEvery: number;
  /** Mean ms between splits of the network in two, and how long one lasts. */
  splitEvery: number;
  splitFor: [number, number];
  /** Mean ms between rewinds by some peer. */
  rewindEvery: number;
  /** Chance a page reloads right after answering, while the answer is being saved. */
  reloadAfterAnswer: number;
  /** Players answer before their page has caught up (to show what waiting prevents). */
  unready?: boolean;
  /** A player's time to answer; a reloaded page's time to load; a connection's time to come up. */
  think: [number, number];
  load: [number, number];
  connect: [number, number];
}

export const CALM: Faults = {
  loss: 0,
  dup: 0,
  delay: [5, 40],
  save: [1, 10],
  reloadEvery: 0,
  wipeEvery: 0,
  splitEvery: 0,
  splitFor: [0, 0],
  rewindEvery: 0,
  reloadAfterAnswer: 0,
  think: [50, 400],
  load: [200, 1500],
  connect: [100, 1500],
};

export interface Scenario {
  seed: number;
  peers: number;
  /** ms of play with the faults; then the network heals, everyone is back, nobody plays. */
  play: number;
  faults: Faults;
  /** ms after healing before the peers are compared (a few rounds of `tick`). */
  settle?: number;
}

export interface Outcome {
  converged: boolean;
  /** Why not, for the failure message. */
  why: string;
  entries: number;
  answers: number;
  /** Answers written twice at one place in one epoch (multiplayer.md section 7, double writer). */
  doubleWriters: number;
  /** Answers that were on a peer's current branch and lost to another at the same place, same epoch. */
  undone: number;
  /** Entries another peer had received, held by a peer whose storage survived, and gone at the end. */
  lost: string[];
  /** Bytes sent by kind over the whole run, and per peer per second over the last 10 s (idle). */
  bytes: Record<Kind, number>;
  idlePerPeerSecond: number;
}

const TICK = 5000;

/** mulberry32: small, seeded, good enough to pick faults. */
function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

interface Event {
  at: number;
  seq: number;
  run: () => void;
}

/** A binary heap of events by time, then by order of scheduling. */
class Queue {
  #h: Event[] = [];
  #seq = 0;
  get size(): number {
    return this.#h.length;
  }
  peek(): Event | undefined {
    return this.#h[0];
  }
  push(at: number, run: () => void): void {
    const h = this.#h;
    h.push({ at, seq: this.#seq++, run });
    let i = h.length - 1;
    while (i > 0) {
      const p = (i - 1) >> 1;
      if (!less(h[i], h[p])) break;
      [h[i], h[p]] = [h[p], h[i]];
      i = p;
    }
  }
  pop(): Event | undefined {
    const h = this.#h;
    const top = h[0];
    const last = h.pop();
    if (h.length && last) {
      h[0] = last;
      let i = 0;
      for (;;) {
        const l = 2 * i + 1;
        const r = l + 1;
        let m = i;
        if (l < h.length && less(h[l], h[m])) m = l;
        if (r < h.length && less(h[r], h[m])) m = r;
        if (m === i) break;
        [h[i], h[m]] = [h[m], h[i]];
        i = m;
      }
    }
    return top;
  }
}
const less = (a: Event, b: Event) => a.at < b.at || (a.at === b.at && a.seq < b.seq);

/** Lets promises settle between events (a save's continuation, a load). */
const settle = () => new Promise<void>((r) => setImmediate(r));

class Peer {
  user: string;
  /** Bumped at every reload: what was scheduled for an earlier life is dropped. */
  life = 0;
  sync: Sync | null = null;
  links = new Set<string>();
  saved: Uint8Array[] = [];
  /** Which side of a split it is on. */
  side = 0;
  wasReady = false;
  constructor(user: string) {
    this.user = user;
  }
}

/** The history's rules read a Map; a Y.Map has what they use. */
const view = (s: Sync) => s.entries;

/** The start or rewind an entry's branch begins with. */
function rootOf(all: ReadonlyMap<string, Entry>, id: string): string {
  let e = all.get(id);
  while (e && e.kind === 'answer' && e.parent) e = all.get(e.parent);
  return e?.id ?? '';
}

export class World {
  now = 0;
  readonly peers: Peer[];
  readonly bytes: Record<Kind, number> = { update: 0, have: 0, diff: 0, sum: 0 };
  /** Bytes sent in the last 10 s of a run (a quiet room), by kind. */
  idleBytes: Record<Kind, number> | null = null;
  /** Bytes sent so far, every kind. */
  get sent(): number {
    return Object.values(this.bytes).reduce((a, b) => a + b, 0);
  }
  #q = new Queue();
  #r: () => number;
  #s: Scenario;
  #f: Faults;
  #playing = true;
  #started = false;
  /** Per entry: the peers that have shown it since their storage was last lost. */
  #holders = new Map<string, Set<string>>();
  /** Entries a peer other than their author has shown. */
  #received = new Set<string>();
  /** Answers that were on some peer's current branch. */
  #onBranch = new Map<string, Entry>();
  /** Track branches (costly over long games: off for the measurements). */
  track = true;

  constructor(s: Scenario) {
    this.#s = s;
    this.#f = s.faults;
    this.#r = rng(s.seed);
    this.peers = Array.from({ length: s.peers }, (_, i) => new Peer(`p${i}`));
  }

  /** What happens, for a failing seed (the report's TRACE=1). */
  trace: ((line: string) => void) | null = null;
  #trace(line: string): void {
    this.trace?.(`${(this.now / 1000).toFixed(3).padStart(8)}  ${line}`);
  }

  random = (): number => this.#r();
  #between([a, b]: [number, number]): number {
    return a + this.#r() * (b - a);
  }
  #every(mean: number): number {
    return -Math.log(1 - this.#r()) * mean;
  }
  at(dt: number, run: () => void): void {
    this.#q.push(this.now + dt, run);
  }
  /** A new entry's id, as the page makes them; who wrote it is remembered here (answers carry no
   * author). */
  #writers = new Map<string, string>();
  #id(writer: Peer): string {
    const id = entryId(this.random);
    this.#writers.set(id, writer.user);
    return id;
  }
  #peer(user: string): Peer {
    return this.peers[Number(user.slice(1))];
  }

  // The store: a save is written after a while; a reload before that loses it.
  #store(p: Peer): Store {
    const life = p.life;
    const later = (f: () => void) =>
      new Promise<void>((done) =>
        this.at(this.#between(this.#f.save), () => {
          if (p.life !== life) return;
          f();
          done();
        }),
      );
    return {
      load: async () => [...p.saved],
      save: (u) => later(() => p.saved.push(u)),
      compact: (state) => later(() => (p.saved = [state])),
    };
  }

  // The wire: to the peers this one is connected to, with the faults.
  #send(p: Peer, kind: Kind, data: Uint8Array, to?: string): void {
    const life = p.life;
    if (!p.sync) return;
    for (const user of to ? [to] : [...p.links]) {
      if (!p.links.has(user)) continue;
      this.bytes[kind] += data.length;
      if (kind === 'have' || kind === 'diff') this.#trace(`${p.user} -> ${user} ${kind} ${data.length} B`);
      if (this.#r() < this.#f.loss) continue;
      const copies = this.#r() < this.#f.dup ? 2 : 1;
      for (let c = 0; c < copies; c++)
        this.at(this.#between(this.#f.delay), () => {
          const q = this.#peer(user);
          // Gone with the connection: either end reloaded, or the network split.
          if (!q.sync || !q.links.has(p.user) || p.life !== life) return;
          q.sync.receive(kind, data, p.user);
        });
    }
  }

  #connect(p: Peer, q: Peer): void {
    const [lp, lq] = [p.life, q.life];
    this.at(this.#between(this.#f.connect), () => {
      if (p.life !== lp || q.life !== lq || !p.sync || !q.sync || p.side !== q.side || p.links.has(q.user)) return;
      this.#trace(`${p.user}-${q.user} connected`);
      p.links.add(q.user);
      q.links.add(p.user);
      p.sync.joined(q.user);
      q.sync.joined(p.user);
    });
  }

  #disconnect(p: Peer, q: Peer): void {
    if (p.links.delete(q.user)) p.sync?.left(q.user);
    if (q.links.delete(p.user)) q.sync?.left(p.user);
  }

  /** The page loads: the saved document, the room joined, connections made, play. */
  async #open(p: Peer): Promise<void> {
    const life = p.life;
    const sync = await Sync.open(this.#store(p), (k, d, to) => this.#send(p, k, d, to), {
      random: this.random,
      later: (ms, f) => this.at(ms, () => p.life === life && f()),
    });
    if (p.life !== life) return;
    p.sync = sync;
    sync.joinedAs(p.user);
    this.#trace(`${p.user} loaded ${sync.entries.size} entries`);
    sync.onChange(() => sync.ready && !p.wasReady && ((p.wasReady = true), this.#trace(`${p.user} ready with ${sync.entries.size}`)));
    for (const id of sync.entries.keys()) this.#hold(p, id);
    sync.onEntries((ids) => ids.forEach((id) => this.#hold(p, id)));
    sync.onChange(() => this.#look(p));
    const was = sync.members.get(p.user);
    sync.setMember(p.user, { name: p.user, deck: '', version: 'sim', joined: was?.joined ?? this.now });
    for (const q of this.peers) if (q !== p && q.sync) this.#connect(p, q);
    const tick = () => {
      if (p.life !== life) return;
      sync.tick();
      this.at(TICK, tick);
    };
    this.at(this.#r() * TICK, tick);
    const act = () => {
      if (p.life !== life || !this.#playing) return;
      this.#act(p);
      this.at(this.#between(this.#f.think), act);
    };
    this.at(this.#between(this.#f.think), act);
  }

  #hold(p: Peer, id: string): void {
    let h = this.#holders.get(id);
    if (!h) this.#holders.set(id, (h = new Set()));
    h.add(p.user);
    const e = p.sync?.entries.get(id);
    if (e && this.#writers.get(id) !== p.user) this.#received.add(id);
  }

  #look(p: Peer): void {
    if (!this.track || !p.sync) return;
    const b = current(view(p.sync));
    for (const e of b?.path ?? []) if (e.kind === 'answer') this.#onBranch.set(e.id, e);
  }

  /** The page goes; it comes back after a while, with what it had saved (or nothing: `wipe`). */
  #reload(p: Peer, wipe: boolean): void {
    if (!p.sync) return;
    this.#trace(`${p.user} ${wipe ? 'loses its storage' : 'reloads'}`);
    p.wasReady = false;
    p.life++;
    p.sync.destroy();
    p.sync = null;
    for (const user of [...p.links]) this.#disconnect(p, this.#peer(user));
    if (wipe) {
      p.saved = [];
      for (const h of this.#holders.values()) h.delete(p.user);
    }
    this.at(this.#between(this.#f.load), () => void this.#open(p));
  }

  /** A player whose seat decides answers; the first page starts the game. */
  #act(p: Peer): void {
    const s = p.sync!;
    if (!s.ready && !this.#f.unready) return;
    const b = current(view(s));
    if (!b) {
      // (Once: a page that lost its storage starting another game is the lobby's business.)
      if (p === this.peers[0] && !this.#started) this.#start(s);
      return;
    }
    const start = b.path[0];
    const decider = (b.path.length - 1) % start.seats!.length;
    if (start.seats![decider] !== p.user) return;
    const e: Entry = { id: this.#id(p), parent: b.tip, epoch: b.epoch, author: '', kind: 'answer', seat: decider, option: Math.floor(this.#r() * 4), human: true };
    // A state hash on every answer (the page puts one on the last of a batch): sizes measured high.
    e.hash = Math.floor(this.#r() * 2 ** 32).toString(16).padStart(8, '0') + Math.floor(this.#r() * 2 ** 32).toString(16).padStart(8, '0');
    if (!allowed(e, start, decider)) return;
    this.#trace(`${p.user} answers ${e.id.slice(0, 6)} after ${b.tip.slice(0, 6)} (#${b.path.length})`);
    s.write(e);
    if (this.#r() < this.#f.reloadAfterAnswer) this.at(this.#between([0, this.#f.save[1]]), () => this.#reload(p, false));
  }

  #start(s: Sync): void {
    this.#started = true;
    s.write({
      id: this.#id(this.peers[0]),
      parent: null,
      epoch: nextEpoch(view(s)),
      author: 'p0',
      kind: 'start',
      seed: 1,
      decks: this.peers.map(() => ''),
      seats: this.peers.map((p) => p.user),
      version: 'sim',
    });
  }

  #rewind(): void {
    const up = this.peers.filter((p) => p.sync);
    const p = up[Math.floor(this.#r() * up.length)];
    const b = p && current(view(p.sync!));
    if (!b) return;
    const to = b.path[Math.floor(this.#r() * b.path.length)];
    p.sync!.write({ id: this.#id(p), parent: to.id, epoch: nextEpoch(view(p.sync!)), author: p.user, kind: 'rewind' });
  }

  #split(): void {
    for (const p of this.peers) p.side = this.#r() < 0.5 ? 0 : 1;
    for (const p of this.peers) for (const u of [...p.links]) if (this.#peer(u).side !== p.side) this.#disconnect(p, this.#peer(u));
    this.at(this.#between(this.#f.splitFor), () => this.#heal());
  }

  #heal(): void {
    for (const p of this.peers) p.side = 0;
    for (const p of this.peers) for (const q of this.peers) if (p.user < q.user && p.sync && q.sync && !p.links.has(q.user)) this.#connect(p, q);
  }

  /** Something every `mean` ms on average, while playing. */
  #chaos(mean: number, f: () => void): void {
    if (!mean) return;
    const next = () =>
      this.at(this.#every(mean), () => {
        if (!this.#playing) return;
        f();
        next();
      });
    next();
  }

  async #runUntil(t: number): Promise<void> {
    for (let e = this.#q.peek(); e && e.at <= t; e = this.#q.peek()) {
      this.#q.pop();
      this.now = e.at;
      e.run();
      await settle();
    }
    this.now = t;
  }

  /** Play with the faults, heal, let the peers settle, and compare them. */
  async run(): Promise<Outcome> {
    const s = this.#s;
    for (const p of this.peers) this.at(0, () => void this.#open(p));
    const pick = () => this.peers[Math.floor(this.#r() * this.peers.length)];
    this.#chaos(this.#f.reloadEvery, () => this.#reload(pick(), false));
    this.#chaos(this.#f.wipeEvery, () => this.#reload(pick(), true));
    this.#chaos(this.#f.splitEvery, () => this.#split());
    this.#chaos(this.#f.rewindEvery, () => this.#rewind());
    await this.#runUntil(s.play);

    // Healed: no more faults, nobody plays, every page back and connected.
    this.#playing = false;
    this.#f = { ...this.#f, loss: 0, dup: 0 };
    this.#heal();
    const settleFor = s.settle ?? 30_000;
    await this.#runUntil(s.play + settleFor - 10_000);
    for (const p of this.peers) if (!p.sync) throw new Error(`${p.user} never came back`);
    this.#heal();
    const before = this.sent;
    const kinds = { ...this.bytes };
    await this.#runUntil(s.play + settleFor);
    const idle = (this.sent - before) / this.peers.length / 10;
    this.idleBytes = Object.fromEntries(Object.entries(this.bytes).map(([k, b]) => [k, b - kinds[k as Kind]])) as Record<Kind, number>;
    return this.#compare(idle);
  }

  #compare(idlePerPeerSecond: number): Outcome {
    const docs = this.peers.map((p) => p.sync!);
    const keys = docs.map((d) => [...d.entries.keys()].sort().join());
    const branches = docs.map((d) => current(view(d)));
    const tip = (b: Branch | null) => (b ? `${b.epoch}:${b.tip}` : 'none');
    let why = '';
    const differ = keys.findIndex((k) => k !== keys[0]);
    const stuck = docs.findIndex((d) => !d.ready);
    if (stuck >= 0) why = `p${stuck} never caught up: it can't answer`;
    else if (differ >= 0) why = `p${differ} holds other entries than p0 (${docs[differ].entries.size} vs ${docs[0].entries.size})`;
    else {
      const other = branches.findIndex((b) => tip(b) !== tip(branches[0]));
      if (other >= 0) why = `p${other} is on ${tip(branches[other])}, p0 on ${tip(branches[0])}`;
    }
    const all = docs[0].entries;
    const lost = [...this.#received].filter((id) => (this.#holders.get(id)?.size ?? 0) > 0 && docs.every((d) => !d.entries.has(id)));
    // Double writers: answers at one place in one epoch.
    const places = new Map<string, number>();
    for (const e of all.values()) if (e.kind === 'answer') places.set(`${e.epoch}:${e.parent}`, (places.get(`${e.epoch}:${e.parent}`) ?? 0) + 1);
    // Undone: answers that were on a branch of the final one's root and aren't on it (a rewind, or a
    // racing one, leaves answers off the branch for a reason; a double writer doesn't).
    const final = branches[0];
    const onFinal = new Set(final?.path.map((e) => e.id));
    const root = final ? rootOf(view(docs[0]), final.tip) : '';
    const undone = root ? [...this.#onBranch.values()].filter((e) => !onFinal.has(e.id) && rootOf(view(docs[0]), e.id) === root).length : 0;
    return {
      converged: !why && !lost.length,
      why: why || (lost.length ? `${lost.length} entries lost` : ''),
      entries: all.size,
      answers: [...all.values()].filter((e) => e.kind === 'answer').length,
      doubleWriters: [...places.values()].filter((n) => n > 1).length,
      undone,
      lost,
      bytes: { ...this.bytes },
      idlePerPeerSecond,
    };
  }

  /** For the measurements: peer `i` loses its storage and reloads; run until it holds what peer 0
   * holds. Bytes sent in all by then. */
  async rejoin(i: number): Promise<{ bytes: number }> {
    const p = this.peers[i];
    const want = this.peers[0].sync!.entries.size;
    this.#reload(p, true);
    for (let e = this.#q.peek(); e && !(p.sync && p.sync.entries.size >= want); e = this.#q.peek()) {
      this.#q.pop();
      this.now = e.at;
      e.run();
      await settle();
    }
    return { bytes: this.sent };
  }

  /** For the measurements: one peer's document, as Yjs encodes it. */
  sizes(i = 0): { doc: number; stateVector: number } {
    const d = this.peers[i].sync!.doc;
    return { doc: Y.encodeStateAsUpdate(d).length, stateVector: Y.encodeStateVector(d).length };
  }
}
