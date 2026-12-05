// The deck library (docs/architectures/web.md §4.2, §5.1): the player's decks in the browser's
// database, the presets beside them (in the code, read-only: "Copy" makes one the player's). A deck
// is edited at /decks/[id] and saved as it changes; a game's setup picks from here.
import { commandersOf, deckSize, formatDeck, parseDeck, sideboardOf } from '../decks.svelte';
import { PRESETS } from '../presets';
import { db } from './db';
import type { Deck } from './types';

/** The deck a game is played with, as its text list (the engine's format): no sideboard. */
export const textOf = (d: Pick<Deck, 'cards' | 'commanders'>): string => formatDeck(new Map(d.cards), d.commanders);

/** The whole list, its sideboard too: what export and import read and write. */
export const listOf = (d: Pick<Deck, 'cards' | 'commanders' | 'sideboard'>): string =>
  formatDeck(new Map(d.cards), d.commanders, new Map(d.sideboard ?? []));

/** A deck's cards from a text list. */
export function cardsOf(text: string): Pick<Deck, 'cards' | 'commanders' | 'format' | 'sideboard'> {
  const commanders = commandersOf(text);
  const side = [...sideboardOf(text)];
  return {
    cards: [...parseDeck(text)],
    commanders,
    format: commanders.length ? 'commander' : 'constructed',
    ...(side.length ? { sideboard: side } : {}),
  };
}

export const sizeOf = (d: Pick<Deck, 'cards'>): number => deckSize(new Map(d.cards));

export const isPreset = (id: string): boolean => id.startsWith('preset:');

/** The presets as decks (never stored). */
export const PRESET_DECKS: Deck[] = Object.entries(PRESETS).map(([name, text]) => ({
  id: `preset:${name}`,
  name,
  ...cardsOf(text),
  created: 0,
  updated: 0,
}));

const newId = (): string => crypto.randomUUID();

/** Decks saved by the old deck builder (localStorage), moved here once. */
const OLD_KEY = 'tcg-decks';

class Library {
  /** The player's decks, the newest first (not the deleted ones). */
  list = $state.raw<Deck[]>([]);
  loaded = $state(false);
  #migrated = false;

  async refresh(): Promise<void> {
    await this.#migrate();
    const all = await (await db()).getAll('decks');
    this.list = all.filter((d) => !d.deleted).sort((a, b) => b.updated - a.updated);
    this.loaded = true;
  }

  /** A deck by id: a preset, or the player's. */
  async get(id: string): Promise<Deck | undefined> {
    if (isPreset(id)) return PRESET_DECKS.find((d) => d.id === id);
    const d = await (await db()).get('decks', id);
    return d && !d.deleted ? d : undefined;
  }

  /** A new deck of the player's, from a text list (empty: a deck to build). */
  async create(name: string, text = '', from?: string): Promise<Deck> {
    const now = Date.now();
    const d: Deck = { id: newId(), name: this.#freeName(name), ...cardsOf(text), created: now, updated: now, from };
    await (await db()).put('decks', d);
    await this.refresh();
    return d;
  }

  /** A copy of any deck (a preset becomes the player's own). */
  async copy(d: Deck): Promise<Deck> {
    return this.create(isPreset(d.id) ? d.name : `${d.name} (copy)`, listOf(d), isPreset(d.id) ? d.name : d.from);
  }

  /** Saves the player's deck as it is now (presets are never saved). */
  async save(d: Deck): Promise<void> {
    if (isPreset(d.id)) return;
    await (await db()).put('decks', { ...$state.snapshot(d), updated: Date.now() } as Deck);
    await this.refresh();
  }

  /** Deleted: only its id and dates stay, so a later sync can't bring it back. */
  async remove(id: string): Promise<void> {
    if (isPreset(id)) return;
    const d = await (await db()).get('decks', id);
    if (!d) return;
    const now = Date.now();
    await (await db()).put('decks', { id, name: '', format: d.format, commanders: [], cards: [], created: d.created, updated: now, deleted: now });
    await this.refresh();
  }

  /** A name no other deck of the player's has ("Name", then "Name 2"…). */
  #freeName(name: string): string {
    const base = name.trim() || 'New deck';
    const taken = new Set(this.list.map((d) => d.name));
    if (!taken.has(base)) return base;
    for (let k = 2; ; k++) if (!taken.has(`${base} ${k}`)) return `${base} ${k}`;
  }

  async #migrate(): Promise<void> {
    if (this.#migrated) return;
    this.#migrated = true;
    let old: Record<string, string> = {};
    try {
      old = JSON.parse(localStorage.getItem(OLD_KEY) ?? '{}');
    } catch {
      return;
    }
    const entries = Object.entries(old);
    if (!entries.length) return;
    const d = await db();
    const now = Date.now();
    for (const [name, text] of entries) await d.put('decks', { id: newId(), name, ...cardsOf(text), created: now, updated: now });
    try {
      localStorage.removeItem(OLD_KEY);
    } catch {
      // Moved anyway: kept twice at worst.
    }
  }
}

export const library = new Library();
