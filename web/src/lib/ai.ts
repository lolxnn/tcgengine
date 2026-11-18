// A simple computer opponent. It decides from what the page itself sees (the state and the
// legal options with their labels), so it can only do what a player clicking could do; every
// rule is still the engine's. It isn't smart, but it plays a sensible game: lands first, the
// most expensive thing it can cast, attacks that don't lose creatures (or that are lethal),
// blocks that trade or survive, and removal and burn aimed at the opponent.
import type { Obj, Option, Seat, State } from './types';

const power = (o: Obj) => o.power ?? 0;
const toughness = (o: Obj) => (o.toughness ?? 0) - o.damage;
const opp = (s: Seat): Seat => (s === 0 ? 1 : 0);

function find(state: State, id: string | null): Obj | undefined {
  if (!id) return undefined;
  return (
    state.battlefield.find((o) => o.id === id) ??
    state.stack.find((o) => o.id === id) ??
    state.players.flatMap((p) => [...p.hand, ...p.graveyard]).find((o) => o.id === id)
  );
}

/** Mana value of a card in hand, read from the pool card's text-less view: its P/T as a proxy. */
function value(o: Obj | undefined): number {
  if (!o) return 0;
  return (o.power ?? 0) + (o.toughness ?? 0) + (o.types.includes('Planeswalker') ? 8 : 0) + (o.text.length > 120 ? 2 : 0);
}

/** Pump, protection and similar: spells and abilities meant for one's own creatures. */
const FRIENDLY = /gets \+|gains? (flying|indestructible|hexproof|trample|first strike|lifelink)|untap|return .* to its owner's hand.*you control|regenerate|\+1\/\+1 counter/i;

export function chooseFor(state: State, me: Seat): number {
  const p = state.pending!;
  const opts = p.options;
  const by = (cat: string) => opts.filter((o) => o.cat === cat);
  const pass = opts.find((o) => o.cat === 'pass' || o.cat === 'done');
  const first = (xs: Option[]) => (xs.length ? xs[0].i : (pass ?? opts[0]).i);

  switch (p.type) {
    case 'priority': {
      const land = by('play');
      if (land.length) return land[0].i;
      // Cast the biggest thing (by what it is) on its own turn; instants also on the other's.
      const casts = by('cast')
        .map((o) => ({ o, v: value(find(state, o.obj)) }))
        .sort((a, b) => b.v - a.v);
      const mine = state.active === me && state.stack.length === 0;
      const instant = (o: Option) => /Instant|flash/i.test(find(state, o.obj)?.types ?? '') || /Flash/.test(find(state, o.obj)?.text ?? '');
      const pick = casts.find(({ o }) => mine || instant(o));
      if (pick) return pick.o.i;
      // Abilities that aren't mana, sometimes (not every turn, to avoid looping on them).
      const acts = by('act').filter((o) => !/^Pay to ignore/.test(o.label));
      if (acts.length && mine && Math.random() < 0.5) return acts[Math.floor(Math.random() * acts.length)].i;
      return first([]);
    }
    case 'attackers': {
      const foes = state.battlefield.filter((o) => o.controller === opp(me) && /Creature/.test(o.types) && !o.tapped);
      const oppLife = state.players[opp(me)].life;
      const attackers = by('attack');
      const total = attackers.reduce((t, o) => t + power(find(state, o.obj)!), 0);
      // Everything in when the total power is lethal (blockers aside).
      const lethal = total >= oppLife;
      for (const o of attackers) {
        const a = find(state, o.obj);
        if (!a || a.attacking) continue;
        if (!/Player/.test(o.label)) continue; // a player, not a planeswalker, by default
        const safe = foes.every((f) => power(f) < toughness(a) || toughness(f) <= power(a));
        if (lethal || safe || power(a) >= 3) return o.i;
      }
      return first([]);
    }
    case 'blockers': {
      const attackers = state.battlefield.filter((o) => o.attacking);
      const incoming = attackers.reduce((t, a) => t + power(a), 0);
      const dying = incoming >= state.players[me].life;
      for (const o of by('block')) {
        const b = find(state, o.obj);
        if (!b || b.blocking.length) continue;
        const a = attackers.find((x) => o.label.includes(`blocks ${x.name}`)) ?? attackers[0];
        if (!a) continue;
        const survives = toughness(b) > power(a);
        const kills = power(b) >= toughness(a);
        if (survives || (kills && value(b) <= value(a) + 2) || dying) return o.i;
      }
      return first([]);
    }
    case 'target': {
      const spell = state.stack[state.stack.length - 1];
      const friendly = !!spell && FRIENDLY.test(spell.text);
      const picks = opts.filter((o) => o.cat === 'pick');
      const ownerOf = (o: Option): Seat | null => {
        if (!o.obj) return null;
        if (o.obj === 'p0' || o.obj === 'p1') return Number(o.obj[1]) as Seat;
        return find(state, o.obj)?.controller ?? null;
      };
      const want = friendly ? me : opp(me);
      // The biggest creature of the side it's meant for; a player if nothing better.
      const ranked = picks
        .filter((o) => ownerOf(o) === want)
        .sort((a, b) => value(find(state, b.obj)) - value(find(state, a.obj)));
      return first(ranked.length ? ranked : picks);
    }
    default: {
      // Costs and other choices: the first real option (the engine only offers legal ones).
      const real = opts.filter((o) => o.cat !== 'cancel');
      const choice = real.find((o) => o.cat !== 'pass' && o.cat !== 'done') ?? real[0] ?? opts[0];
      return choice.i;
    }
  }
}
