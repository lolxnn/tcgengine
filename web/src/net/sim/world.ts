// Simulated peers (multiplayer.md section 8: the history's rules are tested in Node over simulated
// peers). Each peer is the page's own `Sync` over a store in memory; between them a network that
// loses, repeats, delays and reorders, splits, and peers that reload, lose their storage, race
// rewinds and answer for their seat. Seeded and on a virtual clock, so a failing seed replays. With
// `forger`, one more peer watches and cheats every way it can (netcode review 6): nothing of it may
// count. Run: `npm run test:net` (the checks), `node src/net/sim/report.ts` (the numbers).
import { allowed, current, nextEpoch, type Branch, type Entry } from '../history.ts';
import { payloadOf, recFromWire, recToWire, toB64, Sync, type Kind, type Rec, type Store } from '../sync.ts';
import { Keys, sha256 } from './keys.ts';

/** Records as the wire carries them, read and written (the forger's tricks, the trace). */
const wireRecs = (data: Uint8Array): Rec[] =>
  (JSON.parse(new TextDecoder().decode(data)) as unknown[]).map(recFromWire).filter((r): r is Rec => !!r);
const toWire = (recs: Rec[]) => new TextEncoder().encode(JSON.stringify(recs.map(recToWire)));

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
  /** One more peer, watching, that forges: answers for others' seats, rewinds and starts it may not
   * write, records under another's stream, records altered as it passes them on, two records for
   * one place of its own. Mean ms between its tricks. */
  forgeEvery?: number;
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
  /** The forger's tricks, and those that counted at an honest peer (must be none). */
  forgeries: number;
  forgedCounted: string[];
  /** Records the honest peers refused. */
  refused: number;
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
  forger: boolean;
  constructor(user: string, forger = false) {
    this.user = user;
    this.forger = forger;
  }
}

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
  readonly bytes: Record<Kind, number> = { update: 0, have: 0, diff: 0, sum: 0, proof: 0 };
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
  readonly keys: Keys;
  #forgeries = 0;
  #refused = 0;
  /** Honest players some peer took for forgers (two records for one place): must be none. */
  #honestFrozen: string[] = [];

  constructor(s: Scenario) {
    this.#s = s;
    this.#f = s.faults;
    this.#r = rng(s.seed);
    this.peers = Array.from({ length: s.peers }, (_, i) => new Peer(`p${i}`));
    if (s.faults.forgeEvery) this.peers.push(new Peer(`p${s.peers}`, true));
    this.keys = new Keys(
      this.peers.map((p) => p.user),
      this.random,
    );
  }

  /** The honest peers (the forger's own view isn't compared). */
  get honest(): Peer[] {
    return this.peers.filter((p) => !p.forger);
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
  #peer(user: string): Peer {
    return this.peers[Number(user.slice(1))];
  }

  // The store: a save is written after a while, in order (as IndexedDB commits); a reload before that
  // loses it and every one after it.
  #store(p: Peer): Store {
    const life = p.life;
    let last = 0;
    const later = (f: () => void) =>
      new Promise<void>((done) => {
        last = Math.max(last, this.now) + this.#between(this.#f.save);
        this.at(last - this.now, () => {
          if (p.life !== life) return;
          f();
          done();
        });
      });
    return {
      load: async () => [...p.saved],
      save: (u) => later(() => p.saved.push(u)),
    };
  }

  // The wire: to the peers this one is connected to, with the faults.
  #send(p: Peer, kind: Kind, data: Uint8Array, to?: string): void {
    const life = p.life;
    if (!p.sync) return;
    // The forger alters what it passes on, keeping the signatures.
    if (p.forger && this.#playing && (kind === 'update' || kind === 'diff') && this.#r() < 0.3) {
      const recs = wireRecs(data);
      const other = recs.find((r) => r.n > 0 && r.b.k !== 'key');
      if (other) {
        if (other.b.k === 'answer') other.b.option += 1;
        else if ('epoch' in other.b) other.b.epoch += 1;
        else if (other.b.k === 'member') other.b.m = { ...other.b.m, name: 'forged' };
        else (other.b as { at: number }).at += 1;
        data = toWire(recs);
        this.#forgeries++;
      }
    }
    for (const user of to ? [to] : [...p.links]) {
      if (!p.links.has(user)) continue;
      this.bytes[kind] += data.length;
      if (kind === 'update' && this.trace) this.#trace(`${p.user} -> ${user} update ${wireRecs(data).map((r) => `${r.s}.${r.n}:${r.b.k}`).join(' ')}`);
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
      verifier: this.keys.verifier,
      random: this.random,
      later: (ms, f) => this.at(ms, () => p.life === life && f()),
      now: () => this.now,
      sha256,
    });
    if (p.life !== life) return;
    await sync.joinedAs(p.user, this.keys.signer(p.user));
    if (p.life !== life) return;
    p.sync = sync;
    if (!p.forger)
      sync.onRefused((r) => {
        this.#refused++;
        this.#trace(`${p.user} refused ${r.at} (${r.why}) from ${r.from}`);
        if (r.why === 'forged' && !this.peers.find((x) => x.user === r.writer)?.forger) this.#honestFrozen.push(r.writer);
      });
    this.#trace(`${p.user} loaded ${sync.entries.size} entries`);
    sync.onChange(() => sync.ready && !p.wasReady && ((p.wasReady = true), this.#trace(`${p.user} ready with ${sync.entries.size}`)));
    for (const id of sync.entries.keys()) this.#hold(p, id);
    sync.onEntries((ids) => ids.forEach((id) => this.#hold(p, id)));
    sync.onChange(() => this.#look(p));
    const was = sync.members.get(p.user);
    sync.setMember({ name: p.user, deck: '', version: 'sim', joined: Math.floor(was?.joined ?? this.now), watch: p.forger || undefined });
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
    // (The forger's own don't count: a stream frozen for signing twice loses them, as it should.)
    if (e && e.author !== p.user && !this.peers.find((x) => x.user === e.author)?.forger) this.#received.add(id);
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
    const e: Omit<Entry, 'id' | 'author'> = { parent: b.tip, epoch: b.epoch, kind: 'answer', seat: decider, option: Math.floor(this.#r() * 4), human: true };
    // A state hash on every answer (the page puts one on the last of a batch): sizes measured high.
    e.hash = Math.floor(this.#r() * 2 ** 32).toString(16).padStart(8, '0') + Math.floor(this.#r() * 2 ** 32).toString(16).padStart(8, '0');
    if (!allowed({ ...e, id: '', author: p.user }, start, decider)) return;
    const id = s.write(e);
    this.#trace(`${p.user} answers ${id} after ${b.tip} (#${b.path.length})`);
    if (this.#r() < this.#f.reloadAfterAnswer) this.at(this.#between([0, this.#f.save[1]]), () => this.#reload(p, false));
  }

  #start(s: Sync): void {
    this.#started = true;
    const seats = this.honest.map((p) => p.user);
    s.write({ parent: null, epoch: nextEpoch(view(s)), kind: 'start', seed: 1, decks: seats.map(() => ''), seats, version: 'sim' });
  }

  /** A rewind by a seated player (the forger's own are its tricks). */
  #rewind(): void {
    const up = this.honest.filter((p) => p.sync);
    const p = up[Math.floor(this.#r() * up.length)];
    const b = p && current(view(p.sync!));
    if (!b) return;
    const to = b.path[Math.floor(this.#r() * b.path.length)];
    p.sync!.write({ parent: to.id, epoch: nextEpoch(view(p.sync!)), kind: 'rewind' });
  }

  /** One of the forger's tricks. Each must be refused, or not count (history.ts). */
  async #forge(): Promise<void> {
    const p = this.peers.find((x) => x.forger);
    const s = p?.sync;
    const b = s && current(view(s));
    if (!p || !s || !b) return;
    this.#forgeries++;
    const start = b.path[0];
    const decider = (b.path.length - 1) % start.seats!.length;
    const trick = Math.floor(this.#r() * 5);
    this.#trace(`forger: trick ${trick}`);
    if (trick === 0) s.write({ parent: b.tip, epoch: b.epoch, kind: 'answer', seat: decider, option: 0, human: true });
    else if (trick === 1) s.write({ parent: b.path[Math.floor(this.#r() * b.path.length)].id, epoch: nextEpoch(view(s)) + 100, kind: 'rewind' });
    else if (trick === 2) s.write({ parent: null, epoch: nextEpoch(view(s)) + 100, kind: 'start', seed: 2, decks: [''], seats: [p.user], version: 'sim' });
    else if (trick === 3) {
      // A record under the stream of the player deciding, signed with the forger's key.
      const victim = start.seats![decider];
      const theirs = [...s.entries.values()].filter((e) => e.author === victim).map((e) => e.id.split('.'));
      if (!theirs.length) return;
      const stream = theirs[0][0];
      const n = Math.max(...theirs.filter((x) => x[0] === stream).map((x) => parseInt(x[1], 36))) + 1;
      const rec: Rec = { s: stream, n, b: { k: 'answer', parent: b.tip, epoch: b.epoch, seat: decider, option: 0, human: true }, g: '' };
      rec.g = toB64(await this.keys.signer(p.user).sign(payloadOf(rec)));
      this.#send(p, 'update', toWire([rec]));
    } else {
      // Two records for one place of its own stream: one of them goes to a single peer.
      const items = p.saved.map((x) => JSON.parse(new TextDecoder().decode(x)) as unknown);
      const stream = (items.find((x) => !Array.isArray(x) && (x as { mine?: string }).mine) as { mine: string } | undefined)?.mine;
      const last = items
        .map(recFromWire)
        .filter((r): r is Rec => !!r && r.s === stream && r.n > 0)
        .pop();
      const to = [...p.links][0];
      if (!last || !to) return;
      const twin: Rec = { s: last.s, n: last.n, b: { k: 'links', at: Math.floor(this.now) + 1_000_000, to: [] }, g: '' };
      twin.g = toB64(await this.keys.signer(p.user).sign(payloadOf(twin)));
      this.#send(p, 'update', toWire([twin]), to);
    }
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
    this.#chaos(this.#f.forgeEvery ?? 0, () => void this.#forge());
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
    const docs = this.honest.map((p) => p.sync!);
    const keys = docs.map((d) => [...d.entries.keys()].sort().join());
    const branches = docs.map((d) => current(view(d)));
    const tip = (b: Branch | null) => (b ? `${b.epoch}:${b.tip}` : 'none');
    let why = '';
    const differ = keys.findIndex((k) => k !== keys[0]);
    const stuck = docs.findIndex((d) => !d.ready);
    // Nothing of the forger's counts: no entry of its on any honest peer's branch, no honest player
    // taken for a forger.
    const forger = this.peers.find((p) => p.forger)?.user;
    const forgedCounted = branches.flatMap((b) => (b?.path ?? []).filter((e) => e.author === forger).map((e) => e.id));
    if (this.#honestFrozen.length) why = `${this.#honestFrozen[0]}, an honest player, was taken for a forger`;
    else if (forgedCounted.length) why = `the forger's ${forgedCounted[0]} counts`;
    else if (stuck >= 0) why = `p${stuck} never caught up: it can't answer`;
    else if (differ >= 0) why = `p${differ} holds other entries than p0 (${docs[differ].entries.size} vs ${docs[0].entries.size})`;
    else {
      const other = branches.findIndex((b) => tip(b) !== tip(branches[0]));
      if (other >= 0) why = `p${other} is on ${tip(branches[other])}, p0 on ${tip(branches[0])}`;
    }
    const all = docs[0].entries;
    const lost = [...this.#received].filter((id) => (this.#holders.get(id)?.size ?? 0) > 0 && docs.every((d) => !d.entries.has(id)));
    // Double writers: answers at one place in one epoch.
    const places = new Map<string, number>();
    // (Only answers that count: by the player of their seat. The forger's don't.)
    const seated = (e: Entry) => e.author !== forger;
    for (const e of all.values()) if (e.kind === 'answer' && seated(e)) places.set(`${e.epoch}:${e.parent}`, (places.get(`${e.epoch}:${e.parent}`) ?? 0) + 1);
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
      forgeries: this.#forgeries,
      forgedCounted,
      refused: this.#refused,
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

  /** For the measurements: what peer `i` has saved (its records and proofs), in bytes and items. */
  sizes(i = 0): { saved: number; items: number } {
    const saved = this.peers[i].saved;
    return { saved: saved.reduce((a, x) => a + x.length, 0), items: saved.length };
  }
}
