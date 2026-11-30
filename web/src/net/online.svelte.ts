// Online play (docs/architectures/multiplayer.md): keeps this page's engine at the shared history,
// and writes to it what this player does. The history is the game; the engine can be thrown away
// and rebuilt from it at any time. Two to six seats: the players in the order they joined (those
// who chose to watch, and any past the sixth, watch); the room leader starts the game.
import { goto } from '$app/navigation';
import { m } from '#lib/paraglide/messages.js';
import { resolve } from '$app/paths';
import { call, EnginePanic, isError, reloadEngine, engineVersion } from '../lib/engine';
import { game } from '../lib/game.svelte';
import type { Seat, State } from '../lib/types';
import { allowed, current, nextEpoch, type Entry } from './history';
import { clientId, newId, OldRoom, openRoom, type Member, type Net, type Room } from './room';
import { deleteOldRoom } from './store';
import type { Refusal } from './sync';

interface Applied {
  hash: string;
  answers: number;
  decider: number;
}

const NAME = 'tcg-online-name';
const UNREACHABLE = {
  'no-turn': m.online_unreachable_no_turn,
  turn: m.online_unreachable_turn,
  signalling: m.online_unreachable_signalling,
};
/** Seats at most (multiplayer.md section 1: up to six in the protocol). */
const MAX_SEATS = 6;

class Online {
  roomId = $state('');
  /** lobby: no game yet; playing: the board shows the room's game. */
  stage = $state<'off' | 'joining' | 'lobby' | 'playing'>('off');
  error = $state('');
  me = $state('');
  members = $state.raw<[string, Member][]>([]);
  connected = $state.raw<ReadonlySet<string>>(new Set());
  seats = $state.raw<string[]>([]);
  entries = $state(0);
  /** A problem with the game itself (a desync, an engine failure): the way back is a rewind. The
   * board is locked meanwhile (Remote.held): an answer would run the engine ahead of the history. */
  trouble = $state('');
  /** Caught up with the room since joining (sync.ts): until then this page writes nothing. */
  ready = $state(false);
  /** A record was refused (forged, or not its writer's): said once, quietly (multiplayer.md §2). */
  forgery = $state('');
  /** The room the last join found in the old format ('' if none): the page offers to delete it. */
  oldRoom = $state('');

  #refused(r: Refusal): void {
    if (this.forgery) return;
    const name = (id: string) => this.members.find((x) => x[0] === id)?.[1].name ?? 'someone not in the room';
    this.forgery =
      r.why === 'forged'
        ? m.online_forged_twice({ writer: name(r.writer) })
        : m.online_forged_refused({ from: name(r.from) });
    console.warn('room: refused', r);
  }

  /** Deletes this browser's copy of the old-format room, then joins it anew. */
  async deleteOldRoom(deck: string): Promise<void> {
    const room = this.oldRoom;
    if (!room) return;
    await deleteOldRoom(room);
    this.oldRoom = '';
    this.error = '';
    await this.join(room, deck);
  }
  name = $state(localStorage.getItem(NAME) ?? '');
  /** How each peer is connected and what failed, looked at every two seconds while in a room. */
  net = $state.raw<Net | null>(null);

  #room: Room | null = null;
  #netTimer: ReturnType<typeof setInterval> | undefined;
  #pinged = { at: 0, sig: '' };
  #roomHash = '';
  /** The entries the engine has applied: the start, then one per answer. */
  #applied: string[] = [];
  #tip = '';
  #epoch = 0;
  #busy = false;
  /** Rebuilt after a panic: the automations stay off until the player does something. */
  #careful = false;
  #rebuiltAt = '';

  /** The room's link: always /play/room (a game's own page is this browser's only), with the
   * query kept (`?relay=…`). The id stays in the fragment, which reaches no server. */
  get link(): string {
    return `${location.origin}${resolve('/play/room')}${location.search}#room=${this.roomId}`;
  }

  async join(roomId: string, deck: string): Promise<void> {
    if (this.stage !== 'off') return;
    this.stage = 'joining';
    this.error = '';
    try {
      localStorage.setItem(NAME, this.name);
      this.#room = await openRoom(roomId);
    } catch (e) {
      this.stage = 'off';
      this.error = e instanceof Error ? e.message : String(e);
      this.oldRoom = e instanceof OldRoom ? e.room : '';
      return;
    }
    this.roomId = roomId;
    this.me = this.#room.me;
    this.#room.onRefused((r) => this.#refused(r));
    // The room's own page (from a game's page, or /play): /play/room#room=….
    const here = resolve('/play/room');
    if (location.pathname === here) void goto(`#room=${roomId}`, { shallow: true, replace: true });
    else void goto(`${here}${location.search}#room=${roomId}`);
    const was = this.#room.members().get(this.me);
    this.#room.setMember({
      name: this.name || 'Player',
      deck: deck || was?.deck || '',
      version: await engineVersion(),
      joined: was?.joined ?? Date.now(),
      // For the lobby's connection panel (a development aid: components/NetDebug.svelte).
      ip: this.#room.ip || undefined,
    });
    this.stage = 'lobby';
    this.#room.onChange(() => this.#changed());
    this.#changed();
    this.#netTimer = setInterval(() => void this.#look(), 2000);
    void this.#look();
  }

  async #look(): Promise<void> {
    const r = this.#room;
    const n = await r?.net().catch(() => null);
    if (!n || r !== this.#room) return;
    this.net = n;
    if (n.log) void this.#ping(n);
  }

  /** The server's connection log (multiplayer.md): how this page's peers are connected and what failed,
   * when that changes (at most every ten seconds) and every two minutes. */
  async #ping(n: Net): Promise<void> {
    const sig = JSON.stringify([this.stage, n.peers.map((p) => [p.user, p.state, p.route]), n.failures.map((f) => [f.code, f.peer])]);
    const since = Date.now() - this.#pinged.at;
    if (since < 10_000 || (sig === this.#pinged.sig && since < 120_000)) return;
    this.#pinged = { at: Date.now(), sig };
    // The room's id opens the game: the log gets a hash of it, which only groups a room's pages.
    if (!this.#roomHash && crypto.subtle) {
      const h = new Uint8Array(await crypto.subtle.digest('SHA-256', new TextEncoder().encode(this.roomId)));
      this.#roomHash = [...h.slice(0, 8)].map((x) => x.toString(16).padStart(2, '0')).join('');
    }
    const body = {
      client: clientId(),
      user: this.me,
      room: this.#roomHash,
      stage: this.stage,
      ice: n.ice,
      turn: n.turn,
      peers: n.peers.map(({ user, state, route, protocol, pair, rtt }) => ({ user, state, route, protocol, pair, rtt })),
      failures: n.failures.map(({ code, peer }) => ({ code, peer })),
    };
    void fetch('/api/net', { method: 'POST', keepalive: true, headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) }).catch(
      () => {},
    );
  }

  /** Why some player can't reach this page, in words ("" when nothing failed lately). */
  get unreachableText(): string {
    const u = this.unreachable;
    return u ? UNREACHABLE[u]() : '';
  }

  get unreachable(): 'no-turn' | 'turn' | 'signalling' | '' {
    const n = this.net;
    if (!n) return '';
    if (n.failures.some((f) => f.code === 'relay-failed') && !n.peers.length) return 'signalling';
    // A failure of a peer that is connected now (another try worked) isn't one.
    const live = new Set(n.peers.filter((p) => p.state === 'connected').map((p) => p.peer));
    const failed = n.failures.filter((f) => f.code === 'peer-connect-failed' && !live.has(f.peer));
    return failed.length ? (n.turn ? 'turn' : 'no-turn') : '';
  }

  async create(deck: string): Promise<void> {
    await this.join(newId(), deck);
  }

  /** Why the game can't start yet ("" when it can). */
  get blocked(): string {
    const players = this.players;
    if (!this.ready) return m.online_catching_up();
    // Section 6: the next game is started by a player of this one (history.ts, `permitted`).
    if (this.seats.length && !this.seats.includes(this.me)) return m.online_start_not_seated();
    if (players.length < 2) return 'Waiting for players: send them the link.';
    const other = players.find((x) => x[1].version !== players[0][1].version);
    if (other) return `${players[0][1].name} and ${other[1].name} have different versions: reload both pages.`;
    const none = players.find((x) => !x[1].deck.trim());
    return none ? `${none[1].name} has no deck.` : '';
  }

  /** The members here now (this page, and the peers connected to it), in the order they joined. */
  get present(): [string, Member][] {
    return [...this.members]
      .filter(([id]) => id === this.me || this.connected.has(id))
      .sort((a, b) => a[1].joined - b[1].joined || (a[0] < b[0] ? -1 : 1));
  }

  /** The seats of the next game, in turn order: who is here and plays, the first six. */
  get players(): [string, Member][] {
    return this.present.filter(([, m]) => !m.watch).slice(0, MAX_SEATS);
  }

  /** Section 1: the room leader (the first to have joined who is still here) starts the game. */
  get leader(): string {
    return this.present[0]?.[0] ?? '';
  }

  /** This player watches instead of playing (in the next game). */
  setWatch(watch: boolean): void {
    const r = this.#room;
    const m = r?.members().get(this.me);
    if (!r || !m) return;
    r.setMember({ ...m, watch });
  }

  start(): void {
    const r = this.#room;
    if (!r || this.blocked || this.leader !== this.me) return;
    const players = this.players;
    r.write({
      parent: null,
      epoch: nextEpoch(r.entries()),
      kind: 'start',
      seed: crypto.getRandomValues(new Uint32Array(1))[0],
      decks: players.map((x) => x[1].deck),
      seats: players.map((x) => x[0]),
      version: players[0][1].version,
    });
  }

  nameOf(seat: number): string {
    return this.members.find((m) => m[0] === this.seats[seat])?.[1].name ?? `Player ${seat + 1}`;
  }

  async leave(): Promise<void> {
    const r = this.#room;
    this.#room = null;
    clearInterval(this.#netTimer);
    this.net = null;
    this.stage = 'off';
    this.trouble = '';
    this.#applied = [];
    game.remote = null;
    // What this player wrote last is signed and saved before the room closes.
    await r?.settled();
    await r?.leave();
    // Back to the games, loading the page anew: the lock on the room goes with the page.
    location.replace(`${resolve('/play')}${location.search}`);
  }

  #changed(): void {
    const r = this.#room;
    if (!r) return;
    this.members = [...r.members()];
    this.connected = r.connected();
    this.entries = r.entries().size;
    const caughtUp = !this.ready && r.ready();
    this.ready = r.ready();
    this.sync();
    // Caught up: this player's automations may answer what waited for them.
    if (caughtUp && this.stage === 'playing' && !this.trouble && !this.#busy && !game.history) this.#auto();
  }

  /** This player's automations on the decision now, if it is theirs. */
  #auto(): void {
    const decider = call<Applied>('hash').decider;
    if (game.remote?.playing && decider === game.remote.seat) game.shown(true, false);
  }

  /** Bring the engine to the current branch. */
  sync(): void {
    const r = this.#room;
    // (History mode has the engine elsewhere: it's brought back on leaving it.)
    if (!r || this.#busy || game.history) return;
    this.#busy = true;
    try {
      this.#sync(r);
    } catch (e) {
      if (e instanceof EnginePanic) void this.#rescue('');
      else this.trouble = e instanceof Error ? e.message : String(e);
    } finally {
      this.#busy = false;
    }
  }

  #sync(r: Room): void {
    const b = current(r.entries());
    if (!b) return;
    const start = b.path[0];
    const before = this.#applied.length;
    const fresh = this.#applied[0] !== start.id;
    let now: Applied;
    if (fresh) {
      const g = call<State>(`new ${start.seed}\n${start.decks!.join('\n---\n')}`);
      if (isError(g)) throw new Error(g.error);
      this.#applied = [start.id];
      this.seats = start.seats!;
      const seat = start.seats!.indexOf(this.me);
      game.remote = {
        seat: (seat < 0 ? 0 : seat) as Seat,
        playing: seat >= 0,
        wrote: () => this.#wrote(),
        rewound: () => this.#rewound(),
        back: () => this.sync(),
        panicked: () => void this.#rescue('That crashed the engine, so it was not sent. Choose something else.'),
        held: () => (this.trouble ? 'trouble' : this.ready ? '' : 'catching-up'),
      };
      this.stage = 'playing';
    }
    let k = 0;
    while (k < this.#applied.length && k < b.path.length && this.#applied[k] === b.path[k].id) k++;
    const back = k < this.#applied.length;
    if (back) {
      const p = call<{ path: [number][] }>('path');
      const j = call(`jump ${k === 1 ? 0 : p.path[k - 2][0]}`);
      if (isError(j)) throw new Error(j.error);
      this.#applied.length = k;
    }
    now = call<Applied>('hash');
    let trouble = '';
    for (const e of b.path.slice(k)) {
      if (!allowed(e, start, now.decider)) {
        trouble = `An answer by someone who wasn't deciding (entry ${this.#applied.length}).`;
        break;
      }
      const a = call<Applied>(`answer ${e.option} ${e.human ? 1 : 0}`);
      if (isError(a)) {
        trouble = `Entry ${this.#applied.length} can't be applied: ${a.error}.`;
        break;
      }
      now = a;
      this.#applied.push(e.id);
      if (e.hash && e.hash !== a.hash) {
        trouble = `The two engines differ after entry ${this.#applied.length - 1}.`;
        break;
      }
    }
    if (trouble && this.#rebuiltAt !== b.tip) {
      // Section 7, step 1: rebuild from the history once, and look again.
      this.#rebuiltAt = b.tip;
      void this.#rescue('');
      return;
    }
    this.trouble = trouble;
    this.#tip = b.tip;
    this.#epoch = b.epoch;
    const went = this.#applied.length > before || fresh || back;
    if (!went) return;
    // Automations for this player only, and not over a rewind (it would undo itself).
    const auto = !trouble && !back && !fresh && !this.#careful && this.ready;
    game.shown(auto && now.decider === game.remote?.seat && !!game.remote.playing, back || fresh);
  }

  /** This player's engine took answers (theirs, and what their automations did): into the history. */
  #wrote(): void {
    const r = this.#room;
    if (!r || this.trouble) return;
    this.#careful = false;
    const list = call<{ answers: [number, number, boolean][] }>(`answers ${this.#applied.length - 1}`).answers;
    if (!list.length) return;
    const { hash } = call<Applied>('hash');
    const wasBusy = this.#busy;
    this.#busy = true;
    list.forEach(([option, seat, human], i) => {
      const e: Omit<Entry, 'id' | 'author'> = { parent: this.#tip, epoch: this.#epoch, kind: 'answer', seat, option, human };
      if (i === list.length - 1) e.hash = hash;
      // In the room's entries at once (it is this player's); signed, saved and sent after.
      const id = r.write(e);
      this.#applied.push(id);
      this.#tip = id;
    });
    this.#busy = wasBusy;
  }

  /** The player undid: everyone goes there. */
  #rewound(): void {
    const r = this.#room;
    if (!r) return;
    const n = call<Applied>('hash').answers;
    const target = this.#applied[n];
    if (target && n + 1 < this.#applied.length) this.rewindTo(target);
    else this.sync();
  }

  rewindTo(target: string): void {
    const r = this.#room;
    if (!r || !this.ready) return;
    // Section 6: a rewind counts only from a player of the game (history.ts, `permitted`).
    if (!this.seats.includes(this.me)) return game.notify(m.online_rewind_not_seated());
    this.trouble = '';
    r.write({ parent: target, epoch: nextEpoch(r.entries()), kind: 'rewind' });
    this.sync();
  }

  /** Out of trouble: back some answers. */
  rewindBy(n: number): void {
    const b = this.#room && current(this.#room.entries());
    if (!b) return;
    const upTo = Math.min(b.path.length, this.#applied.length) - 1 - n;
    this.rewindTo(b.path[Math.max(0, upTo)].id);
  }

  /** The engine failed: a new one, brought to the history again. */
  async #rescue(message: string): Promise<void> {
    if (message) this.#careful = true;
    this.#busy = true;
    try {
      await reloadEngine();
    } finally {
      this.#busy = false;
    }
    this.#applied = [];
    this.sync();
    if (message) game.notify(message);
  }
}

export const online = new Online();
