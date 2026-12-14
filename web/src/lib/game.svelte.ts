// The game as the page sees it: the session's state, the short history of what happened, the
// history (replay) mode and the opponent. Every rule is the engine's; this only sends answers.
import { call, EnginePanic, isError, loadEngine } from './engine';
import { settings } from './settings.svelte';
import { chooseFor } from './ai';
import { ghostIds } from './ghosts';
import type { Debug, Inspect, Option, PathNode, PoolCard, Recent, Seat, State, TreeNode } from './types';

/** A cast, an activation or a trigger shown after it left the stack (`game.played`). */
export interface Played {
  key: number;
  /** When it came (performance.now()). */
  at: number;
  r: Recent;
}

const REWIND = /^(undo|redo|jump|before)\b/;

export interface LifePoint {
  answer: number;
  turn: number;
  /** Each seat's life, in seat order. */
  lives: number[];
}

/** Who plays a seat (the game store's `Seat['who']`): a person at this screen, the computer, random
 * moves, or a player online. */
export type Who = 'local' | 'computer' | 'random' | 'remote';

interface History {
  nodes: PathNode[];
  /** Indexes into `nodes` worth stopping at (priority passes are skipped). */
  steps: number[];
  pos: number;
  /** The live node, returned to on exit. */
  live: number;
}

/** The life totals over a loaded game, rebuilt from its log's life changes (the log's recent part,
 * so a long game starts mid-way). */
function lifeFromLog(s: State): LifePoint[] {
  const changes: { turn: number; seat: Seat; d: number }[] = [];
  let turn = 0;
  for (const l of s.log) {
    if (l.k === 'turn') turn = parseInt(/Turn (\d+)/.exec(l.t)?.[1] ?? `${turn}`);
    const m = l.r === '119.3' ? /^Player (\d+) (loses|gains) (\d+) life/.exec(l.t) : null;
    if (m) changes.push({ turn, seat: +m[1] - 1, d: (m[2] === 'loses' ? -1 : 1) * +m[3] });
  }
  if (!changes.length) return [];
  const lives = s.players.map((p) => p.life);
  for (const c of changes) lives[c.seat] -= c.d;
  const out: LifePoint[] = [{ answer: 0, turn: changes[0].turn, lives: [...lives] }];
  for (const c of changes) {
    lives[c.seat] += c.d;
    out.push({ answer: 0, turn: c.turn, lives: [...lives] });
  }
  return out;
}

/** Online play (net/online.svelte.ts): this player's seat, and what it's told. */
export interface Remote {
  seat: Seat;
  /** Not a spectator. */
  playing: boolean;
  /** The engine took this player's answers. */
  wrote(): void;
  /** This player undid. */
  rewound(): void;
  /** Back from history mode. */
  back(): void;
  panicked(): void;
  /** Why this page can't answer now: it is catching up with the room (arch: web.online.sync), or
   * the game is in trouble, where only a rewind goes on (arch: web.online.ladder); '' when it can. */
  held(): '' | 'catching-up' | 'trouble';
}

class Game {
  remote = $state.raw<Remote | null>(null);
  /** The latest state (replaced as a whole: `$state.raw`). */
  state = $state.raw<State | null>(null);
  pool = $state.raw<PoolCard[]>([]);
  /** What happened lately (shown in the middle of the board). */
  recent = $state.raw<Recent[]>([]);
  /** Spells, abilities and triggers that came and went from the stack since the last answer, which the
   * player never saw there (no one could respond, or no one was asked): each with when it came, shown
   * for a moment in the stack's place (components/table/Played.svelte), as MTG Arena does. */
  played = $state.raw<Played[]>([]);
  #playedKey = 0;
  #addPlayed(rs: Recent[], s: State): void {
    const now = performance.now();
    const fresh = rs
      .filter((r) => r.kind && r.name)
      // Still on the stack: the stack shows it. A trigger by its source's name (its id is the source's;
      // on the stack it is "Name (ability)").
      .filter((r) =>
        r.kind === 'trigger'
          ? !s.stack.some((o) => o.ability && (o.name === r.name || o.name?.startsWith(`${r.name} (`)))
          : !s.stack.some((o) => o.id === r.ids[0]),
      )
      .map((r) => ({ key: ++this.#playedKey, at: now, r }));
    if (fresh.length) this.played = [...this.played, ...fresh].slice(-12);
  }
  error = $state('');
  /** Whether `error` is a notice rather than an error. */
  notice = $state(false);
  loading = $state(true);
  engineMs = $state(0);
  /** Steps auto-pass went through, for the phase track to sweep through. */
  sweep = $state.raw<string[]>([]);
  history = $state<History | null>(null);
  playing = $state(false);
  /** Life totals after each answer, for the chart. */
  life = $state.raw<LifePoint[]>([]);
  /** Bumped when something outside `state` changed and dependents should redraw. */
  tick = $state(0);
  aiThinking = $state(false);
  /** What the computer said it's doing last (shown on its panel). */
  aiIntent = $state('');
  aiSeat = $state<Seat>(1);
  #poolByName = new Map<string, PoolCard>();
  /** Casts and activations of the computer that were rolled back: "turn|step|object". */
  #aiFailed = new Set<string>();
  #aiStarted = '';
  #aiStep = '';
  #aiCount = 0;
  /** Auto-passing for this seat, from this turn: to its end (`end`, also holding Space) or to the
   * seat's next turn (`mine`). It stops for anything on the stack and any decision but priority. */
  passTurn = $state<{ seat: Seat; turn: number; until: 'end' | 'mine' } | null>(null);

  /** Resolved once the engine and the pool are loaded (or failed to). */
  ready: Promise<void>;
  #ready: () => void = () => {};
  /** Told when a game starts here (a new one, a watched one, a replay loaded): the game store
   * (lib/store/saved.svelte.ts) saves it. Not for a saved game reopened (`openSaved`). */
  onStart: ((kind: 'new' | 'watch' | 'replay') => void) | null = null;
  /** Told after each answer (or rewind) made here, not online: the game store writes it. */
  onAnswer: (() => void) | null = null;

  constructor() {
    this.ready = new Promise((done) => (this.#ready = done));
  }

  #errTimer: ReturnType<typeof setTimeout> | undefined;
  #playTimer: ReturnType<typeof setInterval> | undefined;
  #aiTimer: ReturnType<typeof setTimeout> | undefined;

  /** Options grouped by the object (or "p0"/"p1") they act on; empty in history mode. */
  byObj = $derived.by(() => {
    const m: Record<string, Option[]> = {};
    const s = this.state;
    if (!s?.pending || this.history || this.locked) return m;
    for (const o of s.pending.options) if (this.onBoard(o)) (m[o.obj as string] ||= []).push(o);
    return m;
  });

  /** Who plays each seat (set when a game starts or reopens; watch mode: the computer everywhere). */
  who = $state<Who[]>(['local', 'computer']);

  /** The seat drawn at the bottom (yours): online, your seat; else the first person's at this
   * screen, or with "flip", the active player's. */
  bottom = $derived<Seat>(
    this.remote ? this.remote.seat : settings.flip && this.state ? this.state.active : Math.max(0, this.who.indexOf('local')),
  );

  /** Whether the pending decision is the computer's to make. */
  computerDecides = $derived(
    !!this.state?.pending && !this.history && !this.remote && this.isComputer(this.state.pending.decider),
  );

  /** Online: the pending decision is another player's. */
  othersDecide = $derived(
    !!this.state?.pending && !!this.remote && (!this.remote.playing || this.state.pending.decider !== this.remote.seat),
  );
  /** Online: why this page can't answer at all now (Remote.held). */
  held = $derived(this.remote?.held() ?? '');
  /** The page can't answer the pending decision. */
  locked = $derived(this.computerDecides || this.othersDecide || !!this.held);

  /** Watch mode: the computer plays both seats, game after game. */
  watch = $state<{ paused: boolean; games: number; speed: number; crash: string } | null>(null);

  /** Told when who plays a seat changes in a game (the game store keeps it). */
  onWho: (() => void) | null = null;

  /** Who plays `seat` from now on (a person here, the computer, random moves). */
  setWho(seat: Seat, w: Who): void {
    if (this.who[seat] === w) return;
    this.who = this.who.map((x, i) => (i === seat ? w : x));
    this.onWho?.();
    this.#scheduleComputer();
  }

  isComputer(seat: Seat): boolean {
    return !this.remote && (!!this.watch || this.who[seat] === 'computer' || this.who[seat] === 'random');
  }

  /** Players are clicked on the board only as targets; other player choices are buttons. */
  onBoard(o: Option): boolean {
    if (!o.obj) return false;
    // Cards the board doesn't show are offered in the decision's picker instead; those the hand shows
    // as ghosts (lib/ghosts) are played there.
    const p = this.state?.pending;
    if (p?.cards?.some((c) => c.id === o.obj) && !ghostIds(p).includes(o.obj)) return false;
    return !o.obj.startsWith('p') || this.state?.pending?.type === 'target';
  }

  notify(m: string): void {
    this.showError(m);
    this.notice = true;
  }

  showError(e: string): void {
    this.error = e;
    this.notice = false;
    clearTimeout(this.#errTimer);
    if (e) this.#errTimer = setTimeout(() => (this.error = ''), 6000);
  }

  async init(): Promise<void> {
    try {
      const { bundle } = await loadEngine();
      const r = call('init\n' + bundle);
      if (isError(r)) throw new Error(r.error);
      this.pool = call<{ cards: PoolCard[] }>('pool').cards;
      this.#poolByName = new Map(this.pool.map((c) => [c.name, c]));
      this.loading = false;
      // Which game is shown is the route's to say (/play/g/[id] opens a saved one): nothing here.
    } catch (e) {
      this.loading = false;
      this.showError(`Failed to start: ${e instanceof Error ? e.message : e}`);
    }
    this.#ready();
  }

  #view(): string {
    return this.remote ? `seat${this.remote.seat}` : this.watch ? 'all' : settings.view;
  }

  #viewed(r: State): State {
    const view = this.#view();
    return view ? call<State>('state ' + view) : r;
  }

  #set(s: State, fresh = false): void {
    if (fresh) {
      this.life = lifeFromLog(s);
      this.recent = s.recent ?? [];
    }
    this.state = s;
    const lives = s.players.map((p) => p.life);
    const last = this.life[this.life.length - 1];
    if (!this.history && (!last || last.lives.some((l, i) => l !== lives[i]) || last.turn !== s.turn))
      this.life = [...this.life, { answer: s.answers, turn: s.turn, lives }].slice(-600);
    this.tick++;
    this.#scheduleMarks();
    this.#scheduleComputer();
    this.#continuePassTurn();
  }

  /** Whether auto-pay does each option (`auto`: crates/tcg-play `marks`), asked once the answer is
   * drawn: not in the view, where each mark (a cast started on a copy and planned) made every answer
   * slower (58% of the session's time, profiled 2026-11-29). */
  #scheduleMarks(): void {
    const s = this.state;
    if (!s?.pending || this.history || !this.#unmarked(s).length) return;
    const at = s.answers;
    requestAnimationFrame(() => setTimeout(() => this.#markNext(at), 0));
  }

  /** The position the marks were asked for (its answers so far) and the options already asked. */
  #marked: { at: number; done: Set<number> } = { at: -1, done: new Set() };

  /** The options of `s` that have a mark and weren't asked for yet. */
  #unmarked(s: State): number[] {
    const p = s.pending;
    if (!p) return [];
    if (this.#marked.at !== s.answers) this.#marked = { at: s.answers, done: new Set() };
    return p.options
      .filter((o) => o.cat === 'cast' || o.cat === 'activate' || (o.cat === 'mana' && s.paying))
      .map((o) => o.i)
      .filter((i) => !this.#marked.done.has(i));
  }

  /** Asks for `only` (option indices) and merges them into the shown state, if it's still the
   * engine's position (the answers so far match). */
  #applyMarks(at: number, only: number[]): void {
    const s = this.state;
    if (!s?.pending || this.history || s.answers !== at || !only.length) return;
    const r = call<{ answers: number; marks: [number, boolean | null][] }>('marks ' + only.join(','));
    if (isError(r) || r.answers !== at || this.state !== s) return;
    for (const i of only) this.#marked.done.add(i);
    const by = new Map(r.marks);
    const p = s.pending;
    const next: State = { ...s, pending: { ...p, options: p.options.map((o) => (by.has(o.i) ? { ...o, auto: by.get(o.i)! } : o)) } };
    // The same position with marks: not a change the board animates (each mark replayed the last
    // answer's animation, its combat blows among them: 7 flights of one attacker, 2026-11-29).
    this.#marksOf.set(next, this.#marksOf.get(s) ?? s);
    this.state = next;
  }

  /** A state with marks merged in, to the state it was drawn from. */
  #marksOf = new WeakMap<State, State>();

  /** Whether two states are one position, the second the first with marks merged in (or the other
   * way): the board doesn't animate between them. */
  samePosition(a: State, b: State): boolean {
    return (this.#marksOf.get(a) ?? a) === (this.#marksOf.get(b) ?? b);
  }

  /** One option's mark, then the next in a task of its own: no single task holds all of a view's
   * marks (a mark can take tens of milliseconds). */
  #markNext(at: number): void {
    const s = this.state;
    if (!s || s.answers !== at) return;
    const next = this.#unmarked(s)[0];
    if (next === undefined) return;
    this.#applyMarks(at, [next]);
    setTimeout(() => this.#markNext(at), 0);
  }

  /** Every mark now, for a decision that reads them (the computer chooses by them). */
  marksNow(): State | null {
    const s = this.state;
    if (s) this.#applyMarks(s.answers, this.#unmarked(s));
    return this.state;
  }

  /** Pass priority until the turn ends or something goes on the stack (Arena's F6). */
  startPassTurn(until: 'end' | 'mine' = 'end'): void {
    const s = this.state;
    if (!s?.pending || this.history || this.locked) return;
    if (s.stack.length) {
      // Something to respond to: hold-to-pass passes just this once.
      const pass = s.pending.options.find((o) => o.cat === 'pass');
      if (pass) this.respond(pass.i);
      return;
    }
    this.passTurn = { seat: s.pending.decider, turn: s.turn, until };
    this.#continuePassTurn();
  }

  #continuePassTurn(): void {
    const pt = this.passTurn;
    const s = this.state;
    if (!pt || !s) return;
    const p = s.pending;
    // It ends with the turn (or when the seat's next turn begins), at game over, when anything is
    // on the stack (to respond to it), and at a decision other than priority (blocks, choices);
    // declaring no attackers is a pass.
    const over = pt.until === 'end' ? s.turn !== pt.turn : s.turn !== pt.turn && s.active === pt.seat;
    if (!p || over || s.stack.length || this.history) {
      this.passTurn = null;
      return;
    }
    if (p.decider !== pt.seat) return;
    const attackersNone = p.type === 'attackers' && !s.battlefield.some((o) => o.attacking);
    if (p.type !== 'priority' && !attackersNone) {
      this.passTurn = null;
      return;
    }
    const pass = p.options.find((o) => o.cat === 'pass' || o.cat === 'done');
    if (!pass) {
      this.passTurn = null;
      return;
    }
    setTimeout(() => {
      if (this.passTurn === pt && this.state === s) this.respond(pass.i);
    }, Math.max(60, this.#holdUntil - performance.now()));
  }

  /** A new game: the seats in turn order, each a deck list and who plays it (two to eight). */
  newGame(seed: number, seats: { deck: string; who: Who }[], watched = false): boolean {
    if (!watched) this.stopWatch();
    this.#aiFailed.clear();
    const r = call<State>(`new ${seed}\n${seats.map((x) => x.deck).join('\n---\n')}`);
    if (isError(r)) {
      this.showError(r.error);
      return false;
    }
    this.who = seats.map((x) => (watched ? 'computer' : x.who));
    this.showError('');
    this.recent = this.played = [];
    this.aiIntent = '';
    this.#set(this.#viewed(r), true);
    this.onStart?.(watched ? 'watch' : 'new');
    return true;
  }

  /** A replay (a file, a link) as a game of its own: a replay (kept as it is), or a game to play on. */
  loadReplay(text: string, as: 'replay' | 'new' = 'replay'): boolean {
    if (!this.openSaved(text)) return false;
    this.onStart?.(as);
    return true;
  }

  /** A game rebuilt from its replay text (a saved one reopened: the store already has it). */
  /** `who`: who plays each seat (a saved game's); a replay without it: a person at every seat. */
  openSaved(text: string, who?: Who[]): boolean {
    this.exitHistory();
    this.stopWatch();
    const r = call<State>('load-replay ' + text);
    if (isError(r)) {
      this.showError(r.error);
      return false;
    }
    this.who = who?.length === r.players.length ? who : r.players.map(() => 'local');
    this.#set(this.#viewed(r), true);
    return true;
  }

  replayText(): string {
    return call<{ replay: string }>('replay').replay;
  }

  /** Every answer goes through here: answer, let the automations run, then draw. */
  run(command: string): void {
    if (!this.state || this.history) return;
    const remote = this.remote;
    const rewind = REWIND.test(command);
    if (remote && !rewind && (this.othersDecide || this.held)) return;
    // Trouble's way back is a rewind; while catching up, not even that (its epoch could be stale).
    if (remote && this.held === 'catching-up') return;
    if (remote && /^(redo|jump|before)\b/.test(command)) return this.showError('Online, only undo rewinds (for everyone).');
    try {
      this.#run(command, rewind, remote);
    } catch (e) {
      if (!remote || !(e instanceof EnginePanic)) throw e;
      // Nothing was sent: the engine is rebuilt and the player chooses again.
      remote.panicked();
    }
  }

  #run(command: string, rewind: boolean, remote: Remote | null): void {
    const t0 = performance.now();
    call('mark');
    let r = call<State>(command);
    if (isError(r)) return this.showError(r.error);
    this.showError('');
    if (!rewind) {
      const a = call<State>(settings.autoCommand(remote?.seat));
      if (!isError(a)) r = a;
    }
    if (remote && rewind) return remote.rewound();
    remote?.wrote();
    this.engineMs = performance.now() - t0;
    const v = this.#viewed(r);
    if (rewind) this.recent = this.played = [];
    else if (r.recent?.length) {
      this.recent = [...this.recent, ...r.recent].slice(-12);
      this.#addPlayed(r.recent, v);
    }
    if (r.steps?.length > 1 && !rewind) this.sweep = r.steps;
    this.#set(v);
    if (!remote) this.onAnswer?.();
  }

  /** Online: the engine is at the shared history again; draw it, after this player's automations. */
  shown(auto: boolean, jumped: boolean): void {
    let r = call<State>('state');
    if (auto) {
      const a = call<State>(settings.autoCommand(this.remote?.seat));
      if (!isError(a)) {
        r = a;
        this.remote?.wrote();
      }
    }
    // The seat's view before the mark: its steps and combat damage (the blows) are since the mark.
    const v = this.#viewed(r);
    if (jumped) this.recent = this.played = [];
    else if (r.recent?.length) {
      this.recent = [...this.recent, ...r.recent].slice(-12);
      this.#addPlayed(r.recent, v);
    }
    call('mark');
    this.#set(v, jumped);
  }

  respond = (i: number): void => this.run('respond ' + i);

  /** Answer several decisions in a row, each found in the newest state (option indices and a
   * trigger list's numbers change after each answer). Stops at the first step with no match. */
  answerSequence(steps: ((s: State) => Option | undefined)[]): void {
    for (const step of steps) {
      const s = this.state;
      if (!s?.pending || this.history) return;
      const o = step(s);
      if (!o) return;
      this.respond(o.i);
    }
  }

  /** Redraw with the current view setting. */
  refresh(): void {
    if (this.state) this.#set(call<State>('state ' + this.#view()));
  }

  debug(): Debug {
    return call<Debug>('debug');
  }
  tree(): { nodes: TreeNode[]; current: number } {
    return call('tree');
  }
  inspect(id: string): Inspect | null {
    const r = call<Inspect>('inspect ' + id);
    if (isError(r)) {
      this.showError(r.error);
      return null;
    }
    return r;
  }
  randomDeck(commander = false): string {
    return call<{ deck: string }>(`random-deck ${Math.floor(Math.random() * 1e9)}${commander ? ' commander' : ''}`).deck;
  }

  undo(redo = false): void {
    // Pressing undo is asking for rewinds: turn them on (they show what's to come, so they're
    // off until asked for).
    if (!settings.rewinds && !this.remote) {
      settings.rewinds = true;
      settings.save();
      this.notify('Rewinds turned on (they can show what comes next: the library order is fixed by the seed).');
    }
    this.run(redo ? 'redo' : 'undo');
  }
  rewindTo(node: number): void {
    if (!settings.rewinds) return this.showError('Rewinds are off: turn on "Allow rewinds" in the settings.');
    this.run('before ' + node);
  }

  // ---- the opponent ----

  /** Until when the board is still showing the last change (combat's blows in the air): the
   * computer doesn't answer before, so the game never moves on under a flight (a creature that
   * lands where the board has since changed). */
  #holdUntil = 0;

  /** The board shows the last change for `ms` more (lib/animate's blows): the computer waits. */
  holdFor(ms: number): void {
    if (ms <= 0) return;
    this.#holdUntil = Math.max(this.#holdUntil, performance.now() + ms);
    this.#scheduleComputer();
  }

  #scheduleComputer(): void {
    clearTimeout(this.#aiTimer);
    this.aiThinking = false;
    if (this.remote) return;
    const w = this.watch;
    if (w && (w.paused || this.history)) return;
    const held = Math.max(0, this.#holdUntil - performance.now());
    if (w && this.state && !this.state.pending) {
      this.#aiTimer = setTimeout(() => this.nextWatched(), Math.max(4000, held));
      return;
    }
    if (!this.computerDecides) return;
    this.aiThinking = true;
    this.#aiTimer = setTimeout(() => this.#computerMoves(), Math.max(held, w ? this.#watchDelay(w.speed) : settings.aiDelay));
  }

  /** Watching, routine answers go by quickly and what changes the board slowly. */
  #watchDelay(speed: number): number {
    const p = this.state?.pending;
    const routine = !!p && p.options.length <= 1;
    return (routine || !p ? 250 : 900) / speed;
  }

  #computerMoves(): void {
    this.aiThinking = false;
    // The computer chooses by what auto-pay can pay (`auto`): the marks now, before it decides.
    const s = settings.autoPay ? this.marksNow() : this.state;
    if (!s?.pending || !this.computerDecides) return;
    if (!this.watch) return this.#computerAnswers(s);
    try {
      this.#computerAnswers(s);
      // An answer the engine refused would leave the game where it was.
      if (this.state === s) this.run('agent 1');
    } catch (e) {
      // The engine panicked: stop here, with the game as it was, to report it.
      this.watch.paused = true;
      this.watch.crash = e instanceof Error ? e.message : String(e);
    }
  }

  #computerAnswers(s: State): void {
    const p = s.pending!;
    if (!this.watch && this.who[p.decider] === 'random') return this.run('agent 1');
    const step = `${s.turn}|${s.step}`;
    // A backstop for loops the heuristics don't foresee: past 150 decisions in one step, the
    // random agent answers (it always moves the game on eventually).
    this.#aiCount = this.#aiStep === step ? this.#aiCount + 1 : 0;
    this.#aiStep = step;
    if (this.#aiCount > 150) return this.run('agent 1');
    const c = chooseFor(s, p.decider, this.#poolByName, (obj) => this.#aiFailed.has(`${step}|${obj}`), settings.autoPay);
    if (c.why) {
      this.aiIntent = c.why;
      this.aiSeat = p.decider;
    }
    // What it starts (casting, activating) can be rolled back further on (no legal target for
    // the mode it picked, a cost it can't pay): then it doesn't try that card again this step,
    // or it would loop.
    const opt = p.options.find((o) => o.i === c.i);
    if (opt?.obj && ['cast', 'activate', 'play'].includes(opt.cat)) this.#aiStarted = `${step}|${opt.obj}`;
    this.run('respond ' + c.i);
    if (this.#aiStarted && this.state?.recent?.some((r) => r.text === '(cancelled)')) {
      this.#aiFailed.add(this.#aiStarted);
      this.#aiStarted = '';
    }
  }

  // ---- watch mode ----

  startWatch(): void {
    if (this.remote) return;
    this.exitHistory();
    this.passTurn = null;
    this.watch = { paused: false, games: 0, speed: 1, crash: '' };
    this.nextWatched();
  }

  nextWatched(): void {
    const w = this.watch;
    if (!w) return;
    this.exitHistory();
    w.paused = false;
    w.crash = '';
    w.games++;
    const seat = () => ({ deck: this.randomDeck(), who: 'computer' as const });
    this.newGame(1 + Math.floor(Math.random() * 1e6), [seat(), seat()], true);
  }

  /** Watching again the game on the board (a watched game reopened), paused at its next decision. */
  resumeWatch(): void {
    if (this.remote) return;
    this.watch = { paused: true, games: 1, speed: 1, crash: '' };
    this.#scheduleComputer();
  }

  stopWatch(): void {
    if (!this.watch) return;
    clearTimeout(this.#aiTimer);
    this.watch = null;
    this.aiThinking = false;
    this.refresh();
  }

  pauseWatch(paused: boolean): void {
    if (!this.watch || this.watch.crash) return;
    this.watch.paused = paused;
    this.#scheduleComputer();
  }

  /** Paused: one decision. */
  stepWatch(): void {
    if (!this.watch || this.history || this.watch.crash) return;
    this.watch.paused = true;
    clearTimeout(this.#aiTimer);
    this.#computerMoves();
  }

  // ---- history mode ----
  // The game so far as a timeline of the answers on the current path. Seeking jumps the
  // session (the engine replays from a snapshot); leaving returns to the live position.

  enterHistory(): void {
    if (!this.state || this.history) return;
    const p = call<{ path: PathNode[]; current: number }>('path');
    if (isError(p)) return this.showError(p.error);
    clearTimeout(this.#aiTimer);
    const nodes: PathNode[] = [[0, 0, 0, false, 'Start of the game'], ...p.path];
    const steps = nodes
      .map((_, i) => i)
      .filter((i) => i === 0 || i === nodes.length - 1 || !/^Pass( priority)?$/.test(nodes[i][4]));
    this.history = { nodes, steps, pos: steps.length - 1, live: p.current };
    this.recent = this.#historyRecent();
    this.played = [];
    this.tick++;
  }

  #historyRecent(): Recent[] {
    const h = this.history;
    if (!h) return [];
    return h.steps.slice(Math.max(1, h.pos - 2), h.pos + 1).map((i) => {
      const n = h.nodes[i];
      return { text: `T${n[1]} · Player ${n[2] + 1}: ${n[4]}`, ids: [] };
    });
  }

  seek(k: number, keepPlaying = false): void {
    const h = this.history;
    if (!h) return;
    if (!keepPlaying) this.pause();
    h.pos = Math.max(0, Math.min(h.steps.length - 1, k));
    const r = call<State>(`jump ${h.nodes[h.steps[h.pos]][0]}`);
    if (isError(r)) return this.showError(r.error);
    this.recent = this.#historyRecent();
    this.played = [];
    this.state = this.#viewed(r);
    this.tick++;
  }

  step(d: number): void {
    if (this.history) this.seek(this.history.pos + d);
  }

  play(speed: number): void {
    const h = this.history;
    if (!h) return;
    if (this.playing) return this.pause();
    if (h.pos >= h.steps.length - 1) this.seek(0);
    this.playing = true;
    this.#playTimer = setInterval(() => {
      const hh = this.history;
      if (!hh || hh.pos >= hh.steps.length - 1) return this.pause();
      this.seek(hh.pos + 1, true);
    }, 950 / speed);
  }

  pause(): void {
    clearInterval(this.#playTimer);
    this.playing = false;
  }

  exitHistory(): void {
    const h = this.history;
    if (!h) return;
    this.pause();
    this.history = null;
    const r = call<State>(`jump ${h.live}`);
    if (isError(r)) return this.showError(r.error);
    this.recent = r.recent ?? [];
    this.state = this.#viewed(r);
    this.tick++;
    this.#scheduleComputer();
    this.remote?.back();
  }
}

export const game = new Game();
