// Piles of identical permanents: what one is, and how wide. Permanents.svelte draws them and
// Battlefield.svelte sizes its rows by them, both from here (two counts that disagree shrink a row
// to slivers: thirty piled tokens counted as thirty cards).
//
// A pile fans like cards laid one on another: its top FANNED cards each a fifth of a card right of
// the one under it, the rest exactly under the lowest of those (Permanents.svelte, by
// :nth-last-child), so a pile of thirty tokens takes the room of four cards and reads as a pile; its
// count (×30) says how many.
import type { Obj } from './types';

/** Each fanned card's step, in card widths (Permanents.svelte: --fan). */
const STEP = 0.2;
/** How many cards of a pile are fanned over the first (Permanents.svelte: nth-last-child(-n + 3)). */
const FANNED = 3;

/**
 * The piles of `list` in first-seen order (keyed by their first card: a card changing state leaves
 * its pile). Cards attached to a permanent on the battlefield are left out (they go with it); a
 * card that is a host, in combat or targeting is its own pile. `cats`: the kinds of what can be done
 * with a card now (cards that can do different things don't pile).
 */
export function pilesOf(list: Obj[], battlefield: Obj[], cats: (o: Obj) => string = () => ''): Obj[][] {
  const ids = new Set(battlefield.map((o) => o.id));
  const hosts = new Set(battlefield.map((o) => o.attached).filter((x): x is string => !!x));
  const m = new Map<string, Obj[]>();
  for (const o of list) {
    if (o.attached && ids.has(o.attached)) continue;
    const k =
      hosts.has(o.id) || o.attacking || o.blocking.length || o.targets.length
        ? `solo:${o.id}`
        : [o.name, o.tapped, o.power, o.toughness, o.damage, o.token, JSON.stringify(o.counters), cats(o)].join('|');
    const p = m.get(k);
    if (p) p.push(o);
    else m.set(k, [o]);
  }
  return [...m.values()];
}

/** How many card widths `piles` need side by side: a tapped card is wider; a host shows a part of
 * what is attached to it. */
export function widthOf(piles: Obj[][], battlefield: Obj[]): number {
  const hosts = new Set(battlefield.map((o) => o.attached).filter(Boolean));
  return Math.max(
    1,
    piles.reduce((n, p) => {
      const one = p[0].tapped ? 1.4 : 1;
      return n + one * (1 + Math.min(p.length - 1, FANNED) * STEP) + (hosts.has(p[0].id) ? 0.3 : 0);
    }, 0),
  );
}
