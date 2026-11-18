// Deck lists ("4 Shock" lines) and the decks saved in this browser.
import { PRESETS } from './presets';

export type DeckList = Map<string, number>;

export function parseDeck(text: string): DeckList {
  const m: DeckList = new Map();
  for (const raw of text.split('\n')) {
    const l = raw.trim();
    if (!l || l.startsWith('#')) continue;
    const r = /^(\d+)\s+(.+)$/.exec(l);
    const [n, name] = r ? [parseInt(r[1]), r[2].trim()] : [1, l];
    m.set(name, (m.get(name) ?? 0) + n);
  }
  return m;
}

export function formatDeck(d: DeckList): string {
  return [...d].filter(([, n]) => n > 0).map(([name, n]) => `${n} ${name}`).join('\n');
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
