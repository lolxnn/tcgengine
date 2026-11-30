// What the pending decision asks of you, worked out for the table's ask bar
// (components/table/AskBar.svelte), at every window size.
// Board actions are made by clicking the cards; this is the rest: the main answer, the loose
// options, the cards offered from hidden zones, the cost still owed.
import { game } from './game.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';
import { ghostIds } from './ghosts';

const PRIMARY: Record<string, string> = {
  priority: 'Pass priority',
  attackers: 'Confirm attackers',
  blockers: 'Confirm blockers',
  mana: 'Done with mana',
  pay: 'Done',
  target: 'Done choosing targets',
  choose: 'Done',
};
const HINT: Record<string, string> = {
  priority: 'Click a highlighted card to play it, or pass.',
  attackers: 'Click a creature, then the player or planeswalker it attacks. Confirm when done.',
  blockers: 'Click a creature of yours, then the attacker it blocks. Confirm when done.',
  mana: 'Click lands to tap them for mana, then Done. Auto-pay does this for you.',
  pay: 'Choose how to pay.',
  target: 'Click a highlighted card or life total.',
  choose: 'Click a highlighted card or choose here.',
};
/** Past this many loose options, a search box. */
export const LONG = 12;
/** One per component that shows the decision (`search` is its own). */
export class Ask {
  search = $state('');

  s = $derived(game.state);
  p = $derived(this.s?.pending ?? null);
  primary = $derived(this.p?.options.find((o) => o.cat === 'pass' || o.cat === 'done'));
  /** The main answer's words (also when it isn't offered yet: `mustFirst`). */
  primaryLabel = $derived(this.p ? (PRIMARY[this.p.type] ?? this.primary?.label ?? '') : '');
  /** Declaring attackers or blockers with no confirm offered: a requirement comes first. */
  mustFirst = $derived(!!this.p && !this.primary && (this.p.type === 'attackers' || this.p.type === 'blockers'));
  // Cards the board doesn't show (a library looked at, a graveyard, exile) come with a picker; those
  // the hand shows as ghosts (`ghostIds`) are played from there instead.
  #ghosts = $derived(new Set(ghostIds(this.p)));
  #pickIds = $derived(new Set((this.p?.cards ?? []).map((c) => c.id).filter((id) => !this.#ghosts.has(id))));
  /** The picker's cards: the decision's cards the hand doesn't show as ghosts. */
  pickCards = $derived((this.p?.cards ?? []).filter((c) => !this.#ghosts.has(c.id)));
  pickOpts = $derived(this.p ? this.p.options.filter((o) => o.obj && this.#pickIds.has(o.obj)) : []);
  loose = $derived(
    this.p
      ? this.p.options.filter(
          (o) => !game.onBoard(o) && o !== this.primary && !(o.obj && (this.#pickIds.has(o.obj) || this.#ghosts.has(o.obj))),
        )
      : [],
  );
  shownLoose = $derived.by(() => {
    if (this.loose.length <= LONG) return this.loose;
    const q = this.search.trim().toLowerCase();
    const matches = q ? this.loose.filter((o) => o.label.toLowerCase().includes(q) || o.cat === 'cancel') : this.loose;
    return matches.slice(0, 60);
  });
  boardActs = $derived(this.p ? this.p.options.filter((o) => game.onBoard(o) && o.cat !== 'mana') : []);
  responding = $derived(!!this.p && !!this.s && this.p.type === 'priority' && this.p.decider !== this.s.active);
  idle = $derived(!!this.p && this.p.type === 'priority' && this.p.options.every((o) => o.cat === 'pass' || o.cat === 'mana'));
  /** The question, short. */
  question = $derived(this.p ? (this.p.type === 'priority' ? (this.responding ? 'Respond?' : 'Your move') : this.p.kind) : '');
  hint = $derived.by(() => {
    const p = this.p;
    const s = this.s;
    if (!p || !s) return '';
    let h: string;
    if (this.idle)
      h = this.responding ? `Nothing to respond with. Pass to let Player ${s.active + 1} continue.` : 'Nothing you can play right now. Pass to continue the turn.';
    else if (s.paying && settings.autoPay && (p.type === 'mana' || p.type === 'pay'))
      // Auto-pay stopped: no plan with the sources it uses (crates/tcg-play auto.rs). A source with a
      // price (a sacrifice, life, damage, a creature tapped) is never its choice: dashed, the player's.
      h = p.options.some((o) => o.cat === 'mana' && o.auto === false)
        ? 'Auto-pay leaves the sources with a price to you (dashed: damage, life, a sacrifice, a creature): tap what you choose, or Cancel.'
        : "Auto-pay can't pay this cost with the mana available: Cancel, or tap other sources.";
    // A creature chosen to attack or block (lib/declare): what to click next.
    else if (ui.declaring) h = ui.declaring.kind === 'attack' ? 'Now click the player or planeswalker it attacks (click it again to put it down).' : 'Now click the attacker it blocks (click it again to put it down).';
    else if (this.responding) h = `Respond during Player ${s.active + 1}'s turn, or pass.`;
    // A choice of cards on the table (lib/select): its prompt, and how.
    else if (p.select)
      h =
        p.select.count === 1 && !p.select.upto && p.select.place === null
          ? 'Click it where it is.'
          : p.select.count === 1
            ? 'Click it where it is, then confirm.'
            : 'Click them where they are, then confirm.';
    else if (p.about.length) h = 'The cards it is about are outlined.';
    else if (p.cards?.length && p.type !== 'priority') h = 'Choose among these cards:';
    else if (p.type === 'choose' && !this.boardActs.length) h = 'Choose:';
    // 508.1d, 509.1c: a requirement isn't met yet (a creature that must attack or block), so
    // confirming isn't offered until it is.
    else if (this.mustFirst) h = p.type === 'attackers' ? 'Some creatures must attack: declare them, then confirm.' : 'Some creatures must block: declare them, then confirm.';
    else h = HINT[p.type] ?? '';
    // Phones are tapped, not clicked.
    return ui.touch || ui.compact ? h.replace(/\bClick\b/g, 'Tap').replace(/\bclick\b/g, 'tap') : h;
  });
  /** The decider's mana pool, unrestricted and restricted (W U B R G C each); null when empty. */
  pool = $derived.by(() => {
    const pl = this.s && this.p ? this.s.players[this.p.decider] : null;
    return pl && [...pl.pool, ...pl.restricted].some((n) => n > 0) ? { pool: pl.pool, restricted: pl.restricted } : null;
  });
  /** Mana sources that can still help pay. */
  sources = $derived(this.p ? this.p.options.filter((o) => o.cat === 'mana').length : 0);
  canPassTurn = $derived(!!this.p && this.p.type === 'priority' && !!this.primary && !this.s?.stack.length);

  constructor() {
    // A new decision clears the search.
    $effect(() => {
      void this.p?.kind;
      this.search = '';
    });
  }
}
