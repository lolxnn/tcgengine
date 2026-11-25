// Deck lists ("4 Shock" lines; "Commander: Name", or lines under a "Commander" heading, for
// the commanders: crates/tcg-play `parse_deck`) and the decks saved in this browser.
import { PRESETS } from './presets';

export type DeckList = Map<string, number>;

/** The list's entries, the commanders apart. */
function entries(text: string): { main: DeckList; commanders: string[] } {
  const main: DeckList = new Map();
  const commanders: string[] = [];
  let heading = false;
  for (const raw of text.split('\n')) {
    let l = raw.trim();
    if (l.startsWith('#')) continue;
    if (!l) {
      heading = false;
      continue;
    }
    if (/^commanders?:?$/i.test(l)) {
      heading = true;
      continue;
    }
    if (/^(deck|main|mainboard|maindeck|battlefield):?$/i.test(l)) {
      heading = false;
      continue;
    }
    const named = /^commander\s*:\s*(.+)$/i.exec(l);
    if (named) l = named[1].trim();
    const r = /^(\d+)\s+(.+)$/.exec(l);
    const [n, name] = r ? [parseInt(r[1]), r[2].trim()] : [1, l];
    if (named || heading) commanders.push(name);
    else main.set(name, (main.get(name) ?? 0) + n);
  }
  // A commander also listed with the others is one card (903.5b).
  for (const c of commanders) {
    const n = main.get(c);
    if (n === 1) main.delete(c);
    else if (n) main.set(c, n - 1);
  }
  return { main, commanders };
}

/** Every card of the list, the commanders too. */
export function parseDeck(text: string): DeckList {
  const { main, commanders } = entries(text);
  for (const c of commanders) main.set(c, (main.get(c) ?? 0) + 1);
  return main;
}

export const commandersOf = (text: string): string[] => entries(text).commanders;

/** The list with these commanders (none: not a Commander deck). */
export function setCommanders(text: string, names: string[]): string {
  return formatDeck(parseDeck(text), names);
}

/** `commanders` are among the list's cards. */
export function formatDeck(d: DeckList, commanders: string[] = []): string {
  const left = new Map(d);
  for (const c of commanders) left.set(c, (left.get(c) ?? 1) - 1);
  const cards = [...left].filter(([, n]) => n > 0).map(([name, n]) => `${n} ${name}`);
  return [...commanders.map((c) => `Commander: ${c}`), ...cards].join('\n');
}

export const deckSize = (d: DeckList) => [...d.values()].reduce((a, b) => a + b, 0);

const KEY = 'tcg-decks';

class Decks {
  saved = $state<Record<string, string>>({});

  constructor() {
    try {
      this.saved = JSON.parse(localStorage.getItem(KEY) ?? '{}');
    } catch {
      this.saved = {};
    }
  }

  #persist(): void {
    try {
      localStorage.setItem(KEY, JSON.stringify(this.saved));
    } catch {
      // Not saved.
    }
  }

  save(name: string, text: string): void {
    this.saved = { ...this.saved, [name]: text };
    this.#persist();
  }

  remove(name: string): void {
    const { [name]: _, ...rest } = this.saved;
    this.saved = rest;
    this.#persist();
  }

  /** Presets first, then the player's own decks. */
  all(): [string, string][] {
    return [...Object.entries(PRESETS), ...Object.entries(this.saved).map(([k, v]) => [`★ ${k}`, v] as [string, string])];
  }
}

export const decks = new Decks();
