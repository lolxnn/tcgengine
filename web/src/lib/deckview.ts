// What the deck screens show of a deck (docs/architectures/web.md §4.2): its cards grouped (by mana
// value, type, color, or not), its counts and colored symbols, what the editor can tell is wrong
// with it, its face (the art that stands for it). Pure functions of a deck and the card pool.
import type { Deck } from './store/types';
import type { PoolCard } from './types';

export type GroupBy = 'mv' | 'type' | 'color' | 'none';
export type Entry = { name: string; count: number; card: PoolCard | undefined };
export type Group = { key: string; label: string; entries: Entry[]; count: number };

export const BASICS: Record<string, string> = { W: 'Plains', U: 'Island', B: 'Swamp', R: 'Mountain', G: 'Forest' };
export const BASIC_NAMES = new Set([...Object.values(BASICS), 'Wastes']);
const TYPES = ['Creature', 'Planeswalker', 'Battle', 'Instant', 'Sorcery', 'Artifact', 'Enchantment', 'Land'];
const COLOR_NAMES: Record<string, string> = { W: 'White', U: 'Blue', B: 'Black', R: 'Red', G: 'Green' };

export const poolIndex = (pool: PoolCard[]): Map<string, PoolCard> => new Map(pool.map((c) => [c.name, c]));

const isLand = (e: Entry): boolean => e.card?.land ?? BASIC_NAMES.has(e.name);

/** By mana value, then name. */
const order = (a: Entry, b: Entry): number => (a.card?.mv ?? 0) - (b.card?.mv ?? 0) || a.name.localeCompare(b.name);

/** The cards in groups, in their order; empty groups left out. */
export function groupCards(cards: [string, number][], byName: Map<string, PoolCard>, by: GroupBy): Group[] {
  const entries: Entry[] = cards.filter(([, n]) => n > 0).map(([name, count]) => ({ name, count, card: byName.get(name) }));
  const keyed: [key: string, label: string, test: (e: Entry) => boolean][] =
    by === 'mv'
      ? [
          ['land', 'Lands', isLand],
          ...[0, 1, 2, 3, 4].map((v): [string, string, (e: Entry) => boolean] => [`${v}`, `${v} mana`, (e) => !isLand(e) && (e.card?.mv ?? 0) === v]),
          ['5', '5+ mana', (e) => !isLand(e) && (e.card?.mv ?? 0) >= 5],
        ]
      : by === 'type'
        ? TYPES.map((t): [string, string, (e: Entry) => boolean] => [t, t === 'Sorcery' ? 'Sorceries' : `${t}s`, (e) => (e.card ? firstType(e.card) === t : t === 'Land' && isLand(e))])
        : by === 'color'
          ? [
              ...'WUBRG'.split('').map((c): [string, string, (e: Entry) => boolean] => [c, COLOR_NAMES[c], (e) => !isLand(e) && e.card?.colors === c]),
              ['multi', 'Multicolor', (e) => !isLand(e) && (e.card?.colors.length ?? 0) > 1],
              ['colorless', 'Colorless', (e) => !isLand(e) && !!e.card && e.card.colors.length === 0],
              ['land', 'Lands', isLand],
            ]
          : [['all', 'Cards', () => true]];
  const left = new Set(entries);
  const groups: Group[] = [];
  for (const [key, label, test] of keyed) {
    const list = [...left].filter(test).sort(order);
    for (const e of list) left.delete(e);
    if (list.length) groups.push({ key, label, entries: list, count: list.reduce((a, e) => a + e.count, 0) });
  }
  // Cards not in the pool (a list from elsewhere): shown apart, so they can be taken out.
  if (left.size) groups.push({ key: 'unknown', label: 'Not playable here', entries: [...left].sort(order), count: [...left].reduce((a, e) => a + e.count, 0) });
  return groups;
}

/** A card's first type in TYPES order (a creature land is a creature, as it's played). */
function firstType(c: PoolCard): string {
  return TYPES.find((t) => c.types.includes(t)) ?? 'Other';
}

/** Creatures, other spells, lands; colored mana symbols in the spells' costs, by color. */
export function deckStats(cards: [string, number][], byName: Map<string, PoolCard>) {
  let creatures = 0;
  let spells = 0;
  let lands = 0;
  const pips: Record<string, number> = { W: 0, U: 0, B: 0, R: 0, G: 0 };
  for (const [name, n] of cards) {
    const c = byName.get(name);
    if (c?.land || (!c && BASIC_NAMES.has(name))) lands += n;
    else if (c?.types.includes('Creature')) creatures += n;
    else spells += n;
    if (c && !c.land) for (const x of c.cost.matchAll(/\{([WUBRG])(?:\/[WUBRGP2])?\}/g)) pips[x[1]] += n;
  }
  return { creatures, spells, lands, pips };
}

/** What the editor can see is wrong with the deck, in words (the engine's own check runs when a game
 * starts: copy limits and their exceptions are left to it). */
export function deckProblems(d: Deck, byName: Map<string, PoolCard>): string[] {
  const out: string[] = [];
  const size = d.cards.reduce((a, [, n]) => a + n, 0);
  const commander = d.commanders.length > 0;
  // 903.5a: exactly 100 cards, the commanders included; 100.2a: at least 60.
  if (commander && size !== 100) out.push(`${size} of 100 cards`);
  if (!commander && size < 60) out.push(`${size} of at least 60 cards`);
  const unknown = byName.size ? d.cards.filter(([n]) => !byName.has(n) && !BASIC_NAMES.has(n)).map(([n]) => n) : [];
  if (unknown.length) out.push(`Not playable here: ${unknown.join(', ')}`);
  // 903.5c: every card within the commanders' color identity.
  if (commander && byName.size) {
    const identity = new Set(d.commanders.flatMap((c) => [...(byName.get(c)?.identity ?? '')]));
    const outside = d.cards.filter(([n]) => [...(byName.get(n)?.identity ?? '')].some((x) => !identity.has(x))).map(([n]) => n);
    if (outside.length) out.push(`Outside the commander's colors: ${outside.join(', ')}`);
    // 903.3, 702.124: one card that can be a commander, or two that pair.
    const [a, b] = d.commanders.map((c) => byName.get(c));
    if (a && b && !canPair(a, b)) out.push(`${a.name} and ${b.name} can't be commanders together`);
    else if (a && !b && !a.commander) out.push(`${a.name} can't be a commander by itself`);
  }
  return out;
}

/** A card's partner abilities (702.124a), read from its Oracle text, reminder text left out: "partner",
 * "partner—friends forever", "partner with NAME", "choose a background", "doctor's companion". */
export function partnerAbilities(c: PoolCard): string[] {
  const out: string[] = [];
  for (const line of c.text.split('\n')) {
    for (const part of line.replace(/\s*\(.*?\)\s*/g, '').split(/,\s*/)) {
      const p = part.trim().toLowerCase();
      if (/^(partner(\s*[—-].+| with .+)?|choose a background|doctor's companion)$/.test(p)) out.push(p.replace(/\s*[—-]\s*/, '—'));
    }
  }
  return out;
}

const isBackground = (c: PoolCard) => /\bLegendary\b/.test(c.types) && /\bEnchantment\b/.test(c.types) && c.subtypes.split(' ').includes('background');
// 702.124m: a legendary Time Lord Doctor creature with no other creature types.
const isDoctor = (c: PoolCard) =>
  /\bLegendary\b/.test(c.types) && /\bCreature\b/.test(c.types) && c.subtypes.split(' ').sort().join(' ') === 'doctor time-lord';

/** Whether `a` and `b` can be a deck's two commanders (702.124h–m): both with partner, both with the
 * same partner—[text], each "partner with" the other's name, "choose a Background" and a legendary
 * Background, or "Doctor's companion" and a Time Lord Doctor. Different abilities don't combine (702.124f).
 * The engine checks it again when a game starts. */
export function canPair(a: PoolCard, b: PoolCard): boolean {
  if (a.name === b.name) return false;
  const pa = partnerAbilities(a);
  const pb = partnerAbilities(b);
  const one = (x: PoolCard, px: string[], y: PoolCard, py: string[]) =>
    px.some(
      (p) =>
        (p === 'partner' && py.includes('partner')) ||
        (p.startsWith('partner—') && py.includes(p)) ||
        (p === `partner with ${y.name.toLowerCase()}` && py.includes(`partner with ${x.name.toLowerCase()}`)) ||
        (p === 'choose a background' && isBackground(y)) ||
        (p === "doctor's companion" && isDoctor(y)),
    );
  return one(a, pa, b, pb) || one(b, pb, a, pa);
}

/** The art that stands for a deck: its commander's, else its first creature's (by name). */
export function deckFace(d: Pick<Deck, 'commanders' | 'cards'>, byName: Map<string, PoolCard>): PoolCard | undefined {
  const lead = d.commanders[0] ?? d.cards.find(([n]) => byName.get(n)?.types.includes('Creature'))?.[0];
  return lead ? byName.get(lead) : undefined;
}

/** A deck's colors, from its spells, in WUBRG order. */
export function deckColors(d: Pick<Deck, 'cards'>, byName: Map<string, PoolCard>): string[] {
  const seen = new Set<string>();
  for (const [name] of d.cards) {
    const c = byName.get(name);
    if (c && !c.land) for (const x of c.colors) seen.add(x);
  }
  return [...'WUBRG'].filter((x) => seen.has(x));
}

/** "4 Lightning Bolt", "4x bolt", "bolt": how many, and what to search for. */
export function parseAdd(q: string): { n: number; q: string } {
  const r = /^\s*(\d+)\s*x?\s+(.*)$/i.exec(q);
  return r ? { n: Math.max(1, parseInt(r[1])), q: r[2].trim() } : { n: 1, q: q.trim() };
}

/** The pool's cards whose name has `q`, at most `limit`: the name itself first, then names starting
 * with it as a word ("sol" → Sol Ring), names starting with it (Solitude), a word starting with it,
 * the rest; shorter names first within each. */
export function searchPool(pool: PoolCard[], q: string, limit = 40): PoolCard[] {
  const s = q.toLowerCase();
  if (!s) return [];
  const hits = pool.filter((c) => c.name.toLowerCase().includes(s));
  const word = new RegExp(`\\b${s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}`);
  const rank = (c: PoolCard) => {
    const n = c.name.toLowerCase();
    return n === s ? 0 : n.startsWith(`${s} `) || n.startsWith(`${s},`) ? 1 : n.startsWith(s) ? 2 : word.test(n) ? 3 : 4;
  };
  return hits.sort((a, b) => rank(a) - rank(b) || a.name.length - b.name.length || a.name.localeCompare(b.name)).slice(0, limit);
}
