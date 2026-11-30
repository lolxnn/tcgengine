// Cards the decider may cast or play from another zone, shown with their hand as see-through
// "ghosts" (as MTG Arena does: components/table/Hand.svelte), labelled with where they are and what
// lets them (the session's `pending.from`, 601.3). They are played there, not from the picker.
import type { Pending } from './types';

/** At most this many are shown with the hand (the rest stay in the decision's picker). */
export const GHOSTS = 10;

/** The cards the hand shows as ghosts, at the decider's priority: a top card of their library, a
 * card in exile or a graveyard. The command zone has its own place on the table. */
export function ghostIds(p: Pending | null | undefined): string[] {
  if (!p || p.type !== 'priority') return [];
  return Object.entries(p.from ?? {})
    .filter(([, [zone]]) => zone !== 'command')
    .slice(0, GHOSTS)
    .map(([id]) => id);
}
