// What a card's preview says beyond its image (shared by the desktop hover preview and the
// phone card sheet): for a spell or ability on the stack, what it targets and when it resolves;
// printed against current characteristics (the 613 layers' result); counters and damage; and in
// a hand, why it can't be played now.
import type { Obj, Option, PoolCard, State } from './types';

export interface InfoLine {
  k: 'src' | 'tgt' | 'mod' | 'why' | 'wait';
  t: string;
  r?: string;
}

export function findObj(s: State, id: string): Obj | undefined {
  return [...s.battlefield, ...s.stack, ...s.exile, ...s.players.flatMap((p) => [...p.hand, ...p.graveyard, ...p.command])].find((x) => x.id === id);
}

export function cardInfo(s: State, id: string, pool: PoolCard[], options: Option[]): InfoLine[] {
  const o = findObj(s, id);
  if (!o) return [];
  const nameOf = (t: string) => (/^p\d+$/.test(t) ? `Player ${+t.slice(1) + 1}` : (findObj(s, t)?.name ?? 'something'));
  const lines: InfoLine[] = [];
  if (s.stack.some((x) => x.id === o.id)) {
    if (o.ability) lines.push({ k: 'src', t: `An ability of ${o.name?.replace(/ \(ability\)$/, '')}` });
    lines.push({ k: 'src', t: `Controlled by Player ${o.controller + 1}` });
    if (o.targets.length) lines.push({ k: 'tgt', t: `Targets: ${o.targets.map(nameOf).join(', ')}`, r: '115.1' });
    const pos = s.stack.length - 1 - s.stack.findIndex((x) => x.id === o.id);
    lines.push({ k: 'src', t: pos === 0 ? 'Resolves next (top of the stack)' : `Resolves after ${pos} other${pos > 1 ? 's' : ''} above it` });
  }
  const printed = pool.find((c) => c.name === o.name);
  if (printed?.pt && o.power !== null && printed.pt !== `${o.power}/${o.toughness}`)
    lines.push({ k: 'mod', t: `Printed ${printed.pt} → now ${o.power}/${o.toughness}`, r: '613' });
  if (printed && o.types && s.battlefield.includes(o)) {
    const now = o.types.split(' ').filter((w) => !`${printed.types} ${printed.subtypes}`.includes(w));
    if (now.length) lines.push({ k: 'mod', t: `Now also: ${now.join(' ')}`, r: '613' });
  }
  if (o.counters.length) lines.push({ k: 'mod', t: `Counters: ${o.counters.map(([k, n]) => `${n} ${k}`).join(', ')}`, r: '122.1' });
  if (o.damage) lines.push({ k: 'mod', t: `${o.damage} damage marked this turn`, r: '120.3' });
  const tax = s.players.flatMap((p) => p.commanders).find((c) => String(c[0]) === String(o.key));
  if (tax) lines.push({ k: 'src', t: tax[2] ? `Commander: costs {${tax[2]}} more from the command zone` : 'Commander', r: '903.8' });
  const why = s.why?.[o.id];
  // While cards are chosen on the table (a discard, a cost), whether one could be played is beside
  // the point.
  if (s.pending?.select) return lines;
  if (why) {
    const p = s.pending;
    const waiting = p && (p.type !== 'priority' || p.decider !== o.controller);
    lines.push({ k: 'why', t: waiting ? `Not now: ${why[0].toLowerCase()}` : why[0], r: why[1] });
  } else if (s.players.some((p) => p.hand.includes(o)) && !options.length && s.pending) {
    lines.push({ k: 'wait', t: 'Playable when its owner has priority' });
  }
  return lines;
}
