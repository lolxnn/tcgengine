// The table's regions (components/table/, kit/Split.svelte): each split's shares, changed by its handles
// and kept in this browser. A share is the player's; how small a region may get is CSS (its floor), never
// a number here (docs/architectures/web.md §6.4, "The table's regions"). The opponents' row keeps a split
// per number of opponents, so a two-player layout and a Commander one each keep theirs.

const KEY = 'tcg-table';

/** A split's shares, by region. */
export type Shares = Record<string, number>;

interface Saved {
  v: 3;
  splits: Record<string, Shares>;
}

/** The layout the page starts with. */
const DEFAULTS: Record<string, Shares> = {
  // The table and the docked panel (log, menu), side by side.
  game: { table: 0.74, side: 0.26 },
  // The board over the hand row.
  main: { board: 0.8, hand: 0.2 },
  // The players and the stack (a column; a band on a narrow board).
  board: { players: 0.78, stack: 0.22 },
  // The opponents over you.
  players: { opps: 0.46, mine: 0.54 },
  // Your hand and the ask bar.
  handrow: { hand: 0.68, ask: 0.32 },
  // On a narrow game (a phone held upright: web.md §6.4, "Phones") the same splits turn to rows, and
  // keep shares of their own: the stack's band and the ask bar take their floors (a line; a line and a
  // row of answers), whatever the board and the hand row get goes to the players and the hand.
  boardY: { players: 1, stack: 0 },
  handrowY: { hand: 1, ask: 0 },
};

function load(): Record<string, Shares> {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? 'null');
    // Another version's layout (or none): the defaults.
    if (raw?.v === 3) return { ...structuredClone(DEFAULTS), ...raw.splits };
  } catch {
    // No storage.
  }
  return structuredClone(DEFAULTS);
}

class Table {
  splits = $state<Record<string, Shares>>(load());

  /** A split's shares (a missing region's is 1: equal opponents until moved). */
  split(name: string): Shares {
    return this.splits[name] ?? {};
  }

  set(name: string, shares: Shares): void {
    this.splits = { ...this.splits, [name]: shares };
  }

  save(): void {
    try {
      localStorage.setItem(KEY, JSON.stringify({ v: 3, splits: this.splits } satisfies Saved));
    } catch {
      // Not saved.
    }
  }
}

export const table = new Table();
