// A choice of objects (arch: web.decisions): the ones chosen so far, in the order chosen, and sending them.
// The engine asks for one object at a time; the page gathers the choice and answers them in a row
// (game.answerSequence), so a choice is one step to undo. Shared by the table (cards chosen where
// they are: the hand, the battlefield) and the choice dialog (cards the table doesn't show).
import { game } from './game.svelte';
import type { Option, State } from './types';

/** Where an arrangement's cards go (401.4): on top (the last chosen ends on top), at the bottom
 * (the first chosen is the very bottom), or anywhere (""); `null`: the order doesn't matter. */
export type Place = 'top' | 'bottom' | '' | null;

class Selection {
  #ids = $state<string[]>([]);
  /** The decision the selection belongs to (a new one starts empty). */
  #for = $state(-1);

  /** The objects chosen for the pending decision, in order. */
  get ids(): string[] {
    return this.#for === (game.state?.answers ?? -2) ? this.#ids : [];
  }

  /** Its place in the order (1-based), or 0. */
  numberOf(id: string): number {
    return this.ids.indexOf(id) + 1;
  }

  /** Chosen, or not any more; at most `count` (one: the new one replaces it). */
  toggle(id: string, count: number): void {
    const ids = this.ids;
    if (ids.includes(id)) this.#ids = ids.filter((x) => x !== id);
    else if (count === 1) this.#ids = [id];
    else if (ids.length < count) this.#ids = [...ids, id];
    this.#for = game.state?.answers ?? -1;
  }

  clear(): void {
    this.#ids = [];
  }

  /** Move the `i`th chosen one earlier (`d` -1) or later (+1) in the order. */
  move(i: number, d: number): void {
    const ids = [...this.ids];
    const j = i + d;
    if (j < 0 || j >= ids.length) return;
    [ids[i], ids[j]] = [ids[j], ids[i]];
    this.#ids = ids;
  }

  /** Whether the choice can be sent: exactly `count`, or with `upto` any number up to it (`needed`:
   * fewer when fewer can be chosen). */
  ready(count: number, upto: boolean, needed = count): boolean {
    const n = this.ids.length;
    return upto ? n <= count : n === Math.min(count, needed) && n > 0;
  }

  /** Send the choice: each object in turn (an arrangement on top: the last chosen goes on last),
   * then "done" when fewer than `count` were chosen of an "up to". */
  confirm(count: number, upto: boolean, place: Place): void {
    const picks = place === 'top' ? [...this.ids].reverse() : [...this.ids];
    const steps: ((s: State) => ReturnType<typeof byObj> | undefined)[] = picks.map((id) => (s: State) => byObj(s, id));
    if (upto && picks.length < count) steps.push((s: State) => s.pending?.options.find((o) => o.cat === 'done'));
    this.#ids = [];
    game.answerSequence(steps);
  }
}

function byObj(s: State, id: string) {
  return s.pending?.options.find((o) => o.obj === id);
}

export const selection = new Selection();

/** The pending choice made on the table, if there is one, with what it needs. */
export function tableChoice() {
  const p = game.state?.pending;
  if (!p?.select || game.locked || game.history) return null;
  const choosable = p.options.filter((o) => o.cat === 'pick' && o.obj).length;
  const { count, upto, place, prompt } = p.select;
  return { count, upto, place, prompt, choosable, ready: selection.ready(count, upto, choosable) };
}

/** Confirm the table's choice (the decision box's button, or Space). */
export function confirmTableChoice(): boolean {
  const c = tableChoice();
  if (!c || !c.ready) return false;
  selection.confirm(c.count, c.upto, c.place);
  return true;
}

/** A yes or no about cards on the table (keep this hand): its usual answer, the main button and
 * Space (the other is the exception: a mulligan, not exerting). */
const USUAL = new Set(['Yes', 'Keep this hand', 'Exert it']);
export function usualAnswer(options: Option[]): Option | undefined {
  return options.find((o) => USUAL.has(o.label));
}

