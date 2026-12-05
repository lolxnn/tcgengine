// What the game store keeps (docs/architectures/web.md §5.2): a header per game, small and read by
// every list, and one record per answer. Only optional fields are ever added (§5.4).

export type GameMode = 'hotseat' | 'computer' | 'watch' | 'replay';

export interface Seat {
  who: 'local' | 'computer' | 'random' | 'remote';
  name: string;
  /** The library deck it was picked from, if any (it may since have changed or gone). */
  deck?: string;
  /** The list as it was when the game started: what counts. */
  deckText: string;
}

export interface GameHeader {
  id: string;
  mode: GameMode;
  created: number;
  updated: number;
  /** A soft delete: the header stays (its answers are removed), so a sync can't bring it back. */
  deleted?: number;
  seats: Seat[];
  /** The engine's seed, a u64: a string (a JS number loses it above 2^53). */
  seed: string;
  /** The replay text's head: everything before its `answers` line (seed and decks), as the engine
   * wrote it, so the game is rebuilt from exactly what it was started with. */
  head: string;
  /** The build (§5.6): the hash of the engine and the card pool it is played with. */
  build: string;
  /** How many answers it has: the guard of every write (an answer i is written only at i). */
  answers: number;
  /** The state's hash after the last answer: replaying it must come back to it. */
  hash: string;
  turn: number;
  /** The seat that must act; absent when the game is over. */
  pending?: number;
  result?: string;
  /** Kept up as it is played: what is shown of a game no build here can replay. */
  summary: { turn: number; life: number[]; lines: string[] };
  /** Mode 'replay': the hash of the replay it was opened from. */
  source?: string;
  /** Mode 'watch': kept by the player, listed with the others. */
  kept?: true;
}

/** A deck of the library (docs/architectures/web.md §5.1). The text list ("4 Shock",
 * "Commander: Name") stays the format for import, export and the engine; presets are decks in the
 * code (lib/presets.ts), never stored. */
export interface Deck {
  /** A random id (decks from two devices merge without clashes); a preset's is `preset:<name>`. */
  id: string;
  name: string;
  format: 'constructed' | 'commander';
  /** Card names, also counted in `cards` (903.5b). */
  commanders: string[];
  cards: [name: string, count: number][];
  /** Cards beside the deck, not played with it (absent: none). */
  sideboard?: [name: string, count: number][];
  created: number;
  updated: number;
  /** A soft delete: only the id and dates are kept, so a sync can't bring it back. */
  deleted?: number;
  /** The preset it was copied from. */
  from?: string;
}

export interface AnswerRecord {
  game: string;
  i: number;
  /** The answer as the replay writes it: the option's index, `*` first when it was automatic. */
  a: string;
  /** The state's hash after it, on the answer that starts a turn. */
  hash?: string;
}

/** The message other tabs get when the store changes. */
export interface StoreMessage {
  v: 1;
  kind: 'games';
  id?: string;
}
