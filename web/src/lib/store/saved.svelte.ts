// The game on the board, kept in the game store (docs/architectures/web.md §5.2): created when a game
// starts here, written after every answer, reopened by /play/g/[id]. One tab at a time holds a game
// (a Web Lock); the write itself is guarded, so two tabs can never fork it.
//
// Undo, redo and jumps make the answers shorter or different, not only longer: each write replaces
// what differs from the last one written (the common start stays), in one transaction.
import { goto } from '$app/navigation';
import { resolve } from '$app/paths';
import { call, engineVersion, isError } from '../engine';
import { outcomeText } from '../format';
import { game } from '../game.svelte';
import { settings } from '../settings.svelte';
import type { State } from '../types';
import { games, joinReplay, newGameId, splitReplay } from './games.svelte';
import type { GameHeader, GameMode, Seat } from './types';

type Opened = 'ok' | 'missing' | 'busy' | 'stale';

/** The deck lists in a replay's head, in seat order (`deck0` … `deckN`, versions 1 and 2). */
function deckTexts(head: string): string[] {
  const parts = head.split(/\ndeck\d+\n/);
  parts.shift();
  return parts.map((d, i) => (i === parts.length - 1 ? d.replace(/\n$/, '') : d));
}

function summaryOf(s: State): GameHeader['summary'] {
  return { turn: s.turn, life: s.players.map((p) => p.life), lines: s.log.slice(-4).map((l) => l.t) };
}

class Saved {
  /** The game on the board, when it is a saved one. */
  id = $state<string | null>(null);
  header = $state.raw<GameHeader | null>(null);
  /** It can't be written here any more: another tab took it, or wrote to it. */
  lost = $state<'' | 'taken' | 'changed'>('');
  /** The current build: the engine and pool's hash. */
  build = $state('');

  #answers: string[] = [];
  #queue: Promise<unknown> = Promise.resolve();
  #release: (() => void) | null = null;
  /** For the next game started from a replay link: the link's hash (so it is found again). */
  nextSource = '';
  /** The next game started doesn't change the page (a quiet import). */
  quiet = false;

  /** For the next game started here: the library deck each seat was picked from (its id), so the
   * game's header remembers it. */
  nextDecks: string[] = [];

  constructor() {
    game.onStart = (kind) => this.#started(kind);
    game.onAnswer = () => this.#changed();
    // Who plays a seat changed mid-game: the header keeps it (a reopened game plays on the same way).
    game.onWho = () => {
      const h = this.header;
      if (!h || !this.id || game.remote) return;
      const seats = h.seats.map((x, i) => ({ ...x, who: game.who[i] ?? x.who }));
      const mode: GameMode = h.mode === 'watch' || h.mode === 'replay' ? h.mode : seats.every((x) => x.who === 'local') ? 'hotseat' : 'computer';
      this.header = { ...h, seats, mode };
      const id = this.id;
      this.#then(() => games.patch(id, { seats, mode }));
    };
    void game.ready.then(async () => {
      if (!game.loading && !game.error) this.build = await engineVersion();
    });
  }

  #then(f: () => Promise<unknown>): void {
    this.#queue = this.#queue.then(f).catch((e) => game.showError(`The game wasn't saved: ${e instanceof Error ? e.message : e}`));
  }

  // ---- the lock ----

  /** Hold this game's lock (`steal`: take it from the tab that has it). False: another tab has it. */
  #lock(id: string, steal = false): Promise<boolean> {
    this.#unlock();
    if (!navigator.locks) return Promise.resolve(true);
    return new Promise((done) => {
      navigator.locks
        .request(`tcg-game-${id}`, steal ? { steal: true } : { ifAvailable: true }, (lock) => {
          if (!lock) return done(false);
          done(true);
          return new Promise<void>((free) => (this.#release = free));
        })
        // Taken by another tab (steal): this one stops writing it.
        .catch(() => {
          if (this.id === id) this.lost = 'taken';
        });
    });
  }

  #unlock(): void {
    this.#release?.();
    this.#release = null;
  }

  // ---- a game starts here ----

  #started(kind: 'new' | 'watch' | 'replay'): void {
    if (game.remote || !game.state) return;
    const { head, answers } = splitReplay(game.replayText());
    const who = game.who;
    const mode: GameMode =
      kind === 'watch' ? 'watch' : kind === 'replay' ? 'replay' : who.every((w) => w === 'local') ? 'hotseat' : 'computer';
    const decks = deckTexts(head);
    const seats: Seat[] = decks.map((deckText, i) => ({
      who: mode === 'watch' ? 'computer' : mode === 'replay' ? 'local' : (who[i] ?? 'local'),
      name: `Player ${i + 1}`,
      deckText,
      deck: this.nextDecks[i] || undefined,
    }));
    this.nextDecks = [];
    const previous = this.header;
    const s = game.state;
    const h: GameHeader = {
      id: newGameId(),
      mode,
      created: Date.now(),
      updated: Date.now(),
      seats,
      seed: /\nseed (\d+)/.exec(head)?.[1] ?? '',
      head,
      build: this.build,
      answers: answers.length,
      hash: call<{ hash: string }>('hash').hash,
      turn: s.turn,
      pending: s.pending?.decider,
      result: s.pending ? undefined : outcomeText(s.outcome),
      summary: summaryOf(s),
      source: kind === 'replay' && this.nextSource ? this.nextSource : undefined,
    };
    this.nextSource = '';
    this.id = h.id;
    this.header = h;
    this.lost = '';
    this.#answers = answers;
    const quiet = this.quiet;
    this.quiet = false;
    this.#then(async () => {
      if (!h.build) h.build = this.build = await engineVersion();
      await games.create(h, answers.map((a, i) => ({ game: h.id, i, a })));
      // Only the current watched game is kept, unless the player kept one.
      if (mode === 'watch' && previous?.mode === 'watch' && !previous.kept) await games.remove(previous.id);
    });
    void this.#lock(h.id);
    if (quiet) return;
    if (mode === 'watch') {
      if (location.pathname !== resolve('/play/watch')) void goto(resolve('/play/watch'));
    } else void goto(resolve('/play/g/[id]', { id: h.id }));
  }

  // ---- after each answer ----

  #changed(): void {
    const h = this.header;
    const s = game.state;
    if (!h || !s || game.remote || game.history || this.lost) return;
    const { answers } = splitReplay(game.replayText());
    const old = this.#answers;
    let from = 0;
    while (from < old.length && from < answers.length && old[from] === answers[from]) from++;
    if (from === old.length && from === answers.length) return;
    // Playing on from a replay makes a game of its own: a replay never changes.
    if (h.mode === 'replay') return this.#started('new');
    const hash = call<{ hash: string }>('hash').hash;
    const newTurn = s.turn !== h.turn;
    const records = answers.slice(from).map((a, k) => ({ a, hash: newTurn && from + k === answers.length - 1 ? hash : undefined }));
    const patch: Partial<GameHeader> = {
      hash,
      turn: s.turn,
      pending: s.pending?.decider,
      result: s.pending ? undefined : outcomeText(s.outcome),
      summary: summaryOf(s),
    };
    const expected = old.length;
    this.#answers = answers;
    this.header = { ...h, ...patch, answers: answers.length };
    const id = h.id;
    this.#then(async () => {
      if (await games.write(id, expected, from, records, patch)) return;
      if (this.id === id) this.lost = 'changed';
    });
  }

  // ---- a saved game reopened ----

  /** Open a saved game on the board: 'busy' if another tab has it, 'stale' if its build is gone. */
  async open(id: string, steal = false): Promise<Opened> {
    await game.ready;
    await this.#queue;
    const h = await games.get(id);
    if (!h || h.deleted) return 'missing';
    if (!(await this.#lock(id, steal))) return 'busy';
    if (!this.build) this.build = await engineVersion();
    this.id = id;
    this.header = h;
    this.lost = '';
    if (h.build !== this.build) {
      this.#answers = [];
      return 'stale';
    }
    const answers = (await games.answers(id)).map((r) => r.a);
    if (!game.openSaved(joinReplay(h.head, answers), h.seats.map((x) => x.who))) return 'stale';
    this.#answers = answers;
    // The same build replays a game to the same state: a difference is an engine bug.
    const now = call<{ hash: string }>('hash');
    if (!isError(now) && h.hash && now.hash !== h.hash)
      game.showError('This game replayed to a different position than it was saved at: please report it (R).');
    if (h.mode === 'watch') game.resumeWatch();
    return 'ok';
  }

  /** The newest watched game, if one is kept here. */
  async lastWatched(): Promise<GameHeader | undefined> {
    await games.refresh();
    return games.list.find((g) => g.mode === 'watch');
  }

  /** Keep the watched game: listed with the others, not replaced by the next. */
  keep(): void {
    const h = this.header;
    if (!h || h.mode !== 'watch') return;
    this.header = { ...h, kept: true };
    this.#then(() => games.patch(h.id, { kept: true }));
  }

  /** The game's replay text, for an export. */
  async replayOf(id: string): Promise<string | null> {
    return games.replayText(id);
  }
}

export const saved = new Saved();
