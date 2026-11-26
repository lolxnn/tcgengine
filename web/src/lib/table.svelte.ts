// The table's panes (components/table/): how much of the board the opponents take, the hand's
// height, and each opponent's share of their row. Changed by the splitters, kept in this browser.
// Shares are per number of opponents, so a two-player layout and a Commander one each keep theirs.

const KEY = 'tcg-table';

interface Saved {
  v: 1;
  /** The opponents' row, as a share of the board's height (the rest is yours). */
  opp: number;
  /** The hand pane's height, px. */
  hand: number;
  /** Each opponent's share of their row, by the number of opponents. */
  cols: Record<string, number[]>;
}

const DEFAULTS: Saved = { v: 1, opp: 0.46, hand: 176, cols: {} };

function load(): Saved {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? 'null');
    // Another version's layout (or none): the defaults.
    if (raw?.v === 1) return { ...DEFAULTS, ...raw };
  } catch {
    // No storage.
  }
  return { ...DEFAULTS };
}

class Table {
  #saved = load();
  opp = $state(this.#saved.opp);
  hand = $state(this.#saved.hand);
  cols = $state<Record<string, number[]>>(this.#saved.cols);

  /** The shares of `n` opponents (equal until changed). */
  shares(n: number): number[] {
    const c = this.cols[n];
    return c?.length === n ? c : Array.from({ length: n }, () => 1);
  }

  /** The handle after opponent `i` moved by `dx` px, their row being `width` px wide. */
  moveColumn(n: number, i: number, dx: number, width: number): void {
    const s = [...this.shares(n)];
    const total = s.reduce((a, b) => a + b, 0);
    const d = (dx / width) * total;
    // The two neighbours keep their sum; neither goes below an eighth of the row.
    const min = total * 0.12;
    const pair = s[i] + s[i + 1];
    s[i] = Math.max(min, Math.min(pair - min, s[i] + d));
    s[i + 1] = pair - s[i];
    this.cols = { ...this.cols, [n]: s };
  }

  moveOpponents(dy: number, height: number): void {
    this.opp = Math.max(0.18, Math.min(0.72, this.opp + dy / height));
  }

  moveHand(dy: number): void {
    this.hand = Math.max(110, Math.min(380, this.hand - dy));
  }

  save(): void {
    try {
      localStorage.setItem(KEY, JSON.stringify({ v: 1, opp: this.opp, hand: this.hand, cols: this.cols } satisfies Saved));
    } catch {
      // Not saved.
    }
  }
}

export const table = new Table();
