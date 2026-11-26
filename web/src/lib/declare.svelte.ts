// Declaring attackers and blockers the way Arena does (508.1, 509.1): click a creature of yours,
// then what it attacks (a player, a planeswalker) or what it blocks (an attacking creature). Each
// declaration answer carries its aim (`Option.to`); a creature with one possible aim declares at
// once. The chosen creature is `ui.declaring`; a click elsewhere or Escape puts it down
// (`ui.closeMenu`), and a new decision does too.
import { untrack } from 'svelte';
import { game } from './game.svelte';
import { ui } from './ui.svelte';
import type { Option } from './types';

const DECLARE = new Set(['attack', 'block']);

class Declare {
  /** The chosen creature's answers, by what each aims at ("pN" or an object id). */
  targets = $derived.by(() => {
    const out = new Map<string, Option>();
    const d = ui.declaring;
    if (!d || game.locked || game.history) return out;
    for (const o of game.state?.pending?.options ?? []) if (o.obj === d.source && o.cat === d.kind && o.to) out.set(o.to, o);
    return out;
  });

  constructor() {
    // A new decision puts the chosen creature down.
    $effect.root(() => {
      $effect(() => {
        void game.state?.pending;
        untrack(() => (ui.declaring = null));
      });
    });
  }

  /** A creature was clicked with these answers: if they declare it (an attack, a block), choose it
   * (or declare at once, when it has one aim) and say so. */
  choose(id: string, opts: Option[]): boolean {
    const decl = opts.filter((o) => DECLARE.has(o.cat) && o.to);
    if (!decl.length) return false;
    if (decl.length === 1) {
      ui.declaring = null;
      game.respond(decl[0].i);
    } else ui.declaring = ui.declaring?.source === id ? null : { source: id, kind: decl[0].cat as 'attack' | 'block' };
    return true;
  }

  /** Something was clicked: if it is an aim of the chosen creature, declare it and say so. */
  aim(to: string): boolean {
    const o = this.targets.get(to);
    if (!o) return false;
    ui.declaring = null;
    game.respond(o.i);
    return true;
  }
}

export const declare = new Declare();
