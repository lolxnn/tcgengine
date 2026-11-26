// What the pending decision asks of you, worked out once for whatever shows it: the table's ask
// bar (components/table/AskBar.svelte) and the phone's decision box (components/Decision.svelte).
// Board actions are made by clicking the cards; this is the rest: the main answer, the loose
// options, the cards offered from hidden zones, the cost still owed.
import { game } from './game.svelte';
import { settings } from './settings.svelte';
import { ui } from './ui.svelte';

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
  attackers: 'Click creatures to attack with them, then confirm.',
  blockers: 'Click a creature to block with it, then confirm.',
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
  /** The main answer's words. */
  primaryLabel = $derived(this.p && this.primary ? (PRIMARY[this.p.type] ?? this.primary.label) : '');
  // Cards the board doesn't show (a library looked at, a graveyard, exile) come with a picker.
  #pickIds = $derived(new Set((this.p?.cards ?? []).map((c) => c.id)));
  pickOpts = $derived(this.p ? this.p.options.filter((o) => o.obj && this.#pickIds.has(o.obj)) : []);
  loose = $derived(
    this.p ? this.p.options.filter((o) => !game.onBoard(o) && o !== this.primary && !(o.obj && this.#pickIds.has(o.obj))) : [],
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
      h = "Auto-pay can't pay this cost with the mana available: Cancel, or tap other sources.";
    else if (this.responding) h = `Respond during Player ${s.active + 1}'s turn, or pass.`;
    else if (p.cards?.length && p.type !== 'priority') h = 'Choose among these cards:';
    else if (p.type === 'choose' && !this.boardActs.length) h = 'Choose:';
    else h = HINT[p.type] ?? '';
    // Phones are tapped, not clicked.
    return ui.touch || ui.compact ? h.replace(/\bClick\b/g, 'Tap').replace(/\bclick\b/g, 'tap') : h;
  });
  /** The decider's mana pool as symbols ("{G}{G}{R}"). */
  pool = $derived(this.s && this.p ? this.s.players[this.p.decider].pool.map((n, c) => `{${'WUBRGC'[c]}}`.repeat(n)).join('') : '');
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
