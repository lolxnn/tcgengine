// The computer opponent. It decides from what the page itself sees (the state, the legal
// options with their labels, the pool's printed data), so it can only do what a player
// clicking could do; every rule is still the engine's. Each choice comes with a short
// sentence saying what it's doing, shown on its player panel.
//
// How it plays: lands first; on its own turn, the strongest spells it can cast; instants and
// flash kept for the other player's turn (removal when they attack or at their end step,
// counters when they cast); burn to the face when it's lethal, else at the best creature it
// kills; attacks when lethal through the blockers, when no blocker can kill the attacker for
// free, or with a big creature, while keeping enough blockers back to survive the swing back;
// blocks that kill or survive, and chump blocks only against lethal damage.
import type { Obj, Option, PoolCard, Seat, State } from './types';

export interface Choice {
  i: number;
  /** What it's doing, in a few words ("" for routine answers). */
  why: string;
}

const power = (o: Obj) => o.power ?? 0;
const toughness = (o: Obj) => (o.toughness ?? 0) - o.damage;
/** The opponent it plays against (n players): the living one with the least life (finishing one
 * player beats spreading damage), ties to the next in turn order. */
const target = (state: State, me: Seat): Seat => {
  const n = state.players.length;
  let best = (me + 1) % n;
  for (let k = 1; k < n; k++) {
    const s = (me + k) % n;
    const p = state.players[s];
    if (p.lost) continue;
    if (state.players[best].lost || p.life < state.players[best].life) best = s;
  }
  return best;
};
const isCreature = (o: Obj) => /Creature/.test(o.types);

const FRIENDLY = /gets \+|gains? (flying|indestructible|hexproof|trample|first strike|lifelink)|untap|regenerate|\+1\/\+1 counter|return .* to its owner's hand.*you control/i;
const REMOVAL = /destroy target|exile target|deals \d+ damage to (any target|target creature)|target creature gets -\d|-\d\/-\d/i;
const COUNTER = /counter target (spell|creature spell|noncreature spell|instant|sorcery)/i;

export function chooseFor(state: State, me: Seat, pool: Map<string, PoolCard>, failed: (obj: string) => boolean = () => false, autoPay = false): Choice {
  const p = state.pending!;
  // Casts and activations already tried and rolled back this step are left out; with auto-pay, so are
  // the ones it can't pay for (a source with a price, a choice in the cost: the player's, which the
  // computer doesn't make yet), rather than started and cancelled.
  const opts = p.options.filter(
    (o) =>
      !(o.obj && ['cast', 'activate', 'play'].includes(o.cat) && failed(o.obj)) &&
      !(autoPay && ['cast', 'activate'].includes(o.cat) && o.auto === false),
  );
  const by = (cat: string) => opts.filter((o) => o.cat === cat);
  const pass = opts.find((o) => o.cat === 'pass' || o.cat === 'done');
  const done = (why = ''): Choice => ({ i: (pass ?? opts[0]).i, why });
  const find = (id: string | null): Obj | undefined => {
    if (!id) return undefined;
    return (
      state.battlefield.find((o) => o.id === id) ??
      state.stack.find((o) => o.id === id) ??
      state.players.flatMap((pl) => [...pl.hand, ...pl.graveyard, ...pl.command]).find((o) => o.id === id)
    );
  };
  const mv = (o: Obj | undefined) => (o?.name ? (pool.get(o.name)?.mv ?? 0) : 0);
  // A card's worth: mana value, body, and being a planeswalker.
  const worth = (o: Obj | undefined) =>
    !o ? 0 : mv(o) * 2 + power(o) + (o.toughness ?? 0) + (/Planeswalker/.test(o.types) ? 8 : 0);
  const mine = (o: Obj) => o.controller === me;
  const theirs = state.battlefield.filter((o) => !mine(o) && isCreature(o));
  const ours = state.battlefield.filter((o) => mine(o) && isCreature(o));
  const foe = target(state, me);
  const myLife = state.players[me].life;
  const theirLife = state.players[foe].life;
  const damageOf = (o: Obj | undefined) => parseInt(/deals (\d+) damage/i.exec(o?.text ?? '')?.[1] ?? '0');

  switch (p.type) {
    case 'priority': {
      const land = by('play')[0];
      if (land) return { i: land.i, why: `Playing ${find(land.obj)?.name ?? 'a land'}` };
      const myTurn = state.active === me;
      const mainEmpty = myTurn && state.stack.length === 0 && /Main/.test(state.step ?? '');
      const casts = by('cast').map((o) => ({ o, c: find(o.obj) })).filter((x) => x.c);
      const instant = (c: Obj) => /Instant/.test(c.types) || /\bFlash\b/.test(c.text);
      const top = state.stack[state.stack.length - 1];
      // Counter what the other player casts, if it's worth it.
      if (top && top.controller !== me && !top.ability) {
        const counter = casts.find((x) => COUNTER.test(x.c!.text));
        if (counter && worth(top) >= 4) return { i: counter.o.i, why: `Countering ${top.name}` };
      }
      // Burn to the face when it's lethal.
      const lethalBurn = casts.find((x) => /any target|target player|each opponent/i.test(x.c!.text) && damageOf(x.c) >= theirLife);
      if (lethalBurn) return { i: lethalBurn.o.i, why: `${lethalBurn.c!.name} for the win` };
      // Removal on their turn when they attack or at their end step; on ours before combat
      // when they have a real threat.
      const threat = [...theirs].sort((a, b) => worth(b) - worth(a))[0];
      const removal = casts.filter((x) => REMOVAL.test(x.c!.text) && !FRIENDLY.test(x.c!.text));
      const removalTime = myTurn ? mainEmpty && !!threat && worth(threat) >= 6 : /DeclareAttackers|End/.test(state.step ?? '') && !!threat;
      if (removal.length && removalTime) return { i: removal[0].o.i, why: `Removing ${threat?.name ?? 'a threat'}` };
      // On its own main phase with an empty stack: the strongest non-reactive spell.
      if (mainEmpty) {
        const proactive = casts
          .filter((x) => !COUNTER.test(x.c!.text) && !(instant(x.c!) && REMOVAL.test(x.c!.text)))
          .sort((a, b) => worth(b.c) - worth(a.c))[0];
        if (proactive) return { i: proactive.o.i, why: `Casting ${proactive.c!.name}` };
      }
      // Abilities that aren't mana, sometimes, on its own turn (not every pass, to avoid loops).
      const acts = by('activate').filter((o) => !/^Pay to ignore/.test(o.label));
      if (acts.length && mainEmpty && Math.random() < 0.4) {
        const a = acts[Math.floor(Math.random() * acts.length)];
        return { i: a.i, why: `Using ${find(a.obj)?.name ?? 'an ability'}` };
      }
      return done();
    }
    case 'attackers': {
      const blockers = theirs.filter((o) => !o.tapped);
      const candidates = by('attack')
        .filter((o) => /Player/.test(o.label))
        .map((o) => ({ o, a: find(o.obj)! }))
        .filter((x) => x.a && !x.a.attacking)
        .sort((x, y) => power(y.a) - power(x.a));
      if (!candidates.length) return done();
      // Lethal through the blockers: each blocker stops one of the biggest attackers.
      const all = [...candidates.map((x) => power(x.a)), ...ours.filter((o) => o.attacking).map(power)].sort((a, b) => b - a);
      const through = all.slice(blockers.length).reduce((t, x) => t + x, 0);
      if (through >= theirLife) return { i: candidates[0].o.i, why: `Attacking with everything: ${through} damage gets through` };
      // Keep back enough to survive their swing back.
      const theirPower = theirs.reduce((t, o) => t + power(o), 0);
      const staying = ours.filter((o) => !o.attacking);
      for (const { o, a } of candidates) {
        const left = staying.filter((x) => x !== a);
        const absorbed = left.length ? [...theirs].sort((x, y) => power(y) - power(x)).slice(0, left.length).reduce((t, x) => t + power(x), 0) : 0;
        if (theirPower - absorbed >= myLife && left.length < staying.length) continue;
        const killers = blockers.filter((b) => power(b) >= toughness(a) && toughness(b) > power(a));
        const trades = blockers.filter((b) => power(b) >= toughness(a));
        if (!killers.length && (!trades.length || power(a) >= 3)) {
          return { i: o.i, why: trades.length ? `Attacking with ${a.name}: a block would trade` : `Attacking with ${a.name}: nothing can block it profitably` };
        }
      }
      const held = ours.filter((o) => !o.attacking).length;
      return done(held ? `Holding back ${held === 1 ? ours.find((o) => !o.attacking)!.name : `${held} creatures`} to block` : '');
    }
    case 'blockers': {
      const attackers = state.battlefield.filter((o) => o.attacking);
      const blocked = new Set(state.battlefield.flatMap((o) => o.blocking));
      const unblocked = attackers.filter((a) => !blocked.has(a.id));
      const incoming = unblocked.reduce((t, a) => t + power(a), 0);
      const dying = incoming >= myLife;
      // Each attacker for the best blocker against it.
      const options = by('block')
        .map((o) => {
          const b = find(o.obj);
          const a = attackers.find((x) => o.label.includes(`blocks ${x.name}`));
          return { o, b, a };
        })
        .filter((x) => x.b && x.a && !x.b.blocking.length && !blocked.has(x.a.id));
      let best: { o: Option; why: string; score: number } | null = null;
      for (const { o, b, a } of options) {
        const survives = toughness(b!) > power(a!);
        const kills = power(b!) >= toughness(a!);
        let score = -1;
        let why = '';
        if (kills && survives) [score, why] = [10 + worth(a), `${b!.name} blocks and kills ${a!.name}`];
        else if (survives) [score, why] = [5 + power(a!), `${b!.name} blocks ${a!.name} safely`];
        else if (kills && worth(b) <= worth(a) + 2) [score, why] = [4 + worth(a) - worth(b), `${b!.name} trades with ${a!.name}`];
        else if (dying) [score, why] = [1 + power(a!) - worth(b) / 10, `Chump-blocking ${a!.name} with ${b!.name}: the attack is lethal`];
        if (score > 0 && (!best || score > best.score)) best = { o, why, score };
      }
      if (best) return { i: best.o.i, why: best.why };
      return done(unblocked.length ? `Taking ${incoming} damage` : '');
    }
    case 'target': {
      const spell = state.stack[state.stack.length - 1];
      const friendly = !!spell && FRIENDLY.test(spell.text);
      const dmg = damageOf(spell);
      const picks = opts.filter((o) => o.cat === 'pick');
      const ownerOf = (o: Option): Seat | null => {
        if (!o.obj) return null;
        if (/^p\d+$/.test(o.obj)) return Number(o.obj.slice(1)) as Seat;
        return find(o.obj)?.controller ?? null;
      };
      const want = friendly ? me : foe;
      const side = picks.filter((o) => ownerOf(o) === want);
      const name = (o: Option) => (o.obj && /^p\d+$/.test(o.obj) ? `Player ${+o.obj.slice(1) + 1}` : (find(o.obj)?.name ?? 'it'));
      // Damage: face when lethal; else the best creature it kills; else face.
      if (dmg && !friendly) {
        const face = side.find((o) => o.obj === `p${foe}`);
        if (face && dmg >= theirLife) return { i: face.i, why: `Aiming at Player ${foe + 1} for the win` };
        const kill = side
          .filter((o) => { const c = find(o.obj); return c && isCreature(c) && toughness(c) <= dmg; })
          .sort((a, b) => worth(find(b.obj)) - worth(find(a.obj)))[0];
        if (kill) return { i: kill.i, why: `Aiming at ${name(kill)}` };
        if (face) return { i: face.i, why: `Aiming at Player ${foe + 1}` };
      }
      const ranked = side.sort((a, b) => worth(find(b.obj)) - worth(find(a.obj)));
      const pick = ranked[0] ?? picks[0];
      if (!pick) return done();
      return { i: pick.i, why: `Targeting ${name(pick)}` };
    }
    default: {
      // Auto-pay found no way to pay: cancel, rather than tapping sources one by one.
      const cancel = opts.find((o) => o.cat === 'cancel');
      if (p.type === 'mana' && autoPay && cancel) return { i: cancel.i, why: '' };
      // Costs and other choices: the first real option (the engine only offers legal ones).
      const real = opts.filter((o) => o.cat !== 'cancel');
      const choice = real.find((o) => o.cat !== 'pass' && o.cat !== 'done') ?? real[0] ?? opts[0];
      return { i: choice.i, why: '' };
    }
  }
}
