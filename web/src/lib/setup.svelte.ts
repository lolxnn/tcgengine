// The new-game setup's choices (docs/architectures/web.md §4.3): the seats in turn order, each who
// plays it and its deck (a library deck's id, a preset's, or a random one). Kept in this browser as
// a convenience: the next setup starts from the last one.
import type { Who } from './game.svelte';

/** A library deck's id (`preset:…` for a preset), or a random deck made when the game starts. */
export type DeckPick = string;
export const RANDOM = 'random';
export const RANDOM_COMMANDER = 'random-commander';

export interface SeatSetup {
  who: Exclude<Who, 'remote'>;
  deck: DeckPick;
}

const KEY = 'tcg-setup';
export const MIN_SEATS = 2;
export const MAX_SEATS = 6;

// The owner's Henzie deck against the Inspirit and Maelstrom Wanderer decks: a Commander game.
const DEFAULTS: SeatSetup[] = [
  { who: 'local', deck: 'preset:Commander: Henzie' },
  { who: 'computer', deck: 'preset:Commander: Inspirit' },
  { who: 'computer', deck: 'preset:Commander: Maelstrom Wanderer' },
];

function load(): SeatSetup[] {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? 'null');
    if (Array.isArray(raw) && raw.length >= MIN_SEATS && raw.every((s) => s && typeof s.deck === 'string' && typeof s.who === 'string')) return raw;
  } catch {
    // None kept.
  }
  return DEFAULTS.map((s) => ({ ...s }));
}

class Setup {
  seats = $state<SeatSetup[]>(load());

  save(): void {
    try {
      localStorage.setItem(KEY, JSON.stringify(this.seats));
    } catch {
      // Not kept.
    }
  }

  add(): void {
    if (this.seats.length >= MAX_SEATS) return;
    // Another opponent like the last one, with a random deck.
    this.seats.push({ who: this.seats.at(-1)?.who === 'local' ? 'local' : 'computer', deck: RANDOM });
    this.save();
  }

  remove(i: number): void {
    if (this.seats.length <= MIN_SEATS) return;
    this.seats.splice(i, 1);
    this.save();
  }
}

export const setup = new Setup();
