// Animations between two renders (FLIP with the Web Animations API). Before the DOM updates,
// `snapshot` records where every card (`[data-key]`) and zone anchor (`[data-zone]`) is; after,
// `animate` compares: a card that moved flies from where it was; one that appeared comes from
// the zone it was in (library, graveyard, exile, a hidden hand) or materializes (a token, an
// ability); one that left flies to its new zone or dissolves. Damage, life and counters float
// up, attacks lunge, a new turn gets a banner. Cards are matched by `key` (the card's instance:
// the object changes when it changes zones, the card doesn't).
import { blows, ghostOf, plan, strike } from './combat';
import { droppedRect } from './flight';
import type { Chance, Obj, Seat, State } from './types';

interface CardSnap {
  /** Where it was on screen (its center is what counts: a card mid-turn has a turned box). */
  r: DOMRect;
  html: string;
  tapped: boolean;
  /** Its own size, upright (its layout box: no rotation, no scale, whatever is animating). */
  w: number;
  h: number;
}
export interface Snapshot {
  cards: Map<string, CardSnap>;
  zones: Record<string, DOMRect>;
}

/** A card arriving: a damped spring's response (it overshoots its place by a hair and settles, so it
 * lands with weight), as a CSS `linear()` easing; the old curve where `linear()` isn't supported. */
const EASE = springEasing(0.72, 9);

function springEasing(zeta: number, w: number): string {
  if (typeof CSS === 'undefined' || !CSS.supports('animation-timing-function', 'linear(0, 1)')) return 'cubic-bezier(.22,.9,.25,1)';
  // x(t) for a unit step, t in [0, 1] (w in rad per unit time), underdamped.
  const wd = w * Math.sqrt(1 - zeta * zeta);
  const pts: string[] = [];
  for (let i = 0; i <= 40; i++) {
    const t = i / 40;
    const x = 1 - Math.exp(-zeta * w * t) * (Math.cos(wd * t) + ((zeta * w) / wd) * Math.sin(wd * t));
    pts.push((i === 40 ? 1 : x).toFixed(4));
  }
  return `linear(${pts.join(', ')})`;
}

export function snapshot(root: ParentNode): Snapshot {
  const cards = new Map<string, CardSnap>();
  for (const el of root.querySelectorAll<HTMLElement>('[data-board] [data-key]'))
    cards.set(el.dataset.key!, {
      r: droppedRect(el.dataset.key!) ?? el.getBoundingClientRect(),
      html: el.outerHTML,
      tapped: el.classList.contains('tapped'),
      w: el.offsetWidth,
      h: el.offsetHeight,
    });
  return { cards, zones: zones(root) };
}

function zones(root: ParentNode): Record<string, DOMRect> {
  const z: Record<string, DOMRect> = {};
  for (const el of root.querySelectorAll<HTMLElement>('[data-zone]')) z[el.dataset.zone!] = el.getBoundingClientRect();
  return z;
}

interface Place {
  zone: 'hand' | 'gy' | 'bf' | 'stack' | 'exile' | 'cmd';
  player: Seat;
  o: Obj;
}

function places(s: State): Map<string, Place> {
  const m = new Map<string, Place>();
  s.players.forEach((p, i) => {
    for (const o of p.hand) m.set(String(o.key), { zone: 'hand', player: i as Seat, o });
    for (const o of p.graveyard) m.set(String(o.key), { zone: 'gy', player: i as Seat, o });
    for (const o of p.command) m.set(String(o.key), { zone: 'cmd', player: i as Seat, o });
  });
  for (const o of s.battlefield) m.set(String(o.key), { zone: 'bf', player: o.controller, o });
  for (const o of s.stack) m.set(String(o.key), { zone: 'stack', player: o.controller, o });
  for (const o of s.exile) m.set(String(o.key), { zone: 'exile', player: o.controller, o });
  return m;
}

const center = (r: DOMRect) => ({ x: r.left + r.width / 2, y: r.top + r.height / 2 });

function anchor(p: Place | undefined, z: Record<string, DOMRect>): DOMRect | undefined {
  if (!p) return undefined;
  if (p.zone === 'gy') return z['gy' + p.player];
  if (p.zone === 'hand') return z['hand' + p.player];
  // Each player's exile on the table; one shared exile on phones.
  if (p.zone === 'exile') return z['exile' + p.player] ?? z.exile;
  if (p.zone === 'cmd') return z['cmd' + p.player];
  return undefined;
}

export interface Effects {
  float(at: { x: number; y: number }, text: string, kind: 'dmg' | 'gain' | 'ctr' | 'poison'): void;
  banner(text: string): void;
  /** What chance decided (a die, a coin, who chooses who goes first), played on the table from
   * `delay` ms; how long it takes (ms). */
  chance(c: Chance, delay: number): number;
}

/** Each chance event in turn, after `from` ms (the blows), one after another; when the last ends,
 * which the game waits for. */
export function chances(after: State, fx: Effects, from = 0): number {
  return after.chance.reduce((t, c) => t + fx.chance(c, t), from);
}

/** Animates the change; returns how long the blows fly (ms), which the game waits for. */
export function animate(root: ParentNode, snap: Snapshot, before: State, after: State, speed: number, fx: Effects): number {
  const dur = (ms: number) => ms / Math.max(speed, 0.1);
  const old = places(before);
  const now = places(after);
  const z = zones(root);
  const seen = new Set<string>();
  // Combat damage is shown by the blows (combat.ts): its damage numbers, shakes and deaths wait for them.
  const hits = blows(before, after);
  const blown = plan(hits);

  for (const el of root.querySelectorAll<HTMLElement>('[data-board] [data-key]')) {
    const k = el.dataset.key!;
    seen.add(k);
    const r = el.getBoundingClientRect();
    const was = snap.cards.get(k);
    const tapped = el.classList.contains('tapped');
    const rot = tapped ? '90deg' : '0deg';
    // A creature that strikes moves in its blow's flight (combat.ts): it flies home to this place,
    // lying as it does here; no second move of its own.
    if (was && blown.keys.has(k)) continue;
    if (was) {
      const dx = center(was.r).x - center(r).x;
      const dy = center(was.r).y - center(r).y;
      // Sizes from the layout boxes (upright, unscaled): a box read mid-turn is no size at all.
      const s0 = was.w / (el.offsetWidth || 1);
      const rot0 = was.tapped ? '90deg' : '0deg';
      if (Math.abs(dx) + Math.abs(dy) > 1 || rot0 !== rot || Math.abs(s0 - 1) > 0.02)
        el.animate(
          [
            { translate: `${dx}px ${dy}px`, rotate: rot0, scale: s0, zIndex: 20 },
            { translate: '0 0', rotate: rot, scale: 1, zIndex: 20 },
          ],
          { duration: dur(Math.abs(dx) + Math.abs(dy) > 300 ? 560 : 420), easing: EASE },
        );
    } else {
      const from = old.get(k);
      let a = anchor(from, snap.zones);
      const p = now.get(k);
      // A card that wasn't anywhere visible came from its owner's library (a draw, a reveal).
      if (!from && p && (p.zone === 'hand' || (p.zone === 'bf' && !p.o.token))) a = snap.zones['lib' + p.player];
      if (a) {
        const c = center(a);
        const m = center(r);
        el.animate(
          [
            { translate: `${c.x - m.x}px ${c.y - m.y}px`, scale: 0.25, opacity: 0, rotate: rot },
            { offset: 0.35, opacity: 1 },
            { translate: '0 0', scale: 1, opacity: 1, rotate: rot },
          ],
          { duration: dur(520), easing: EASE },
        );
      } else {
        el.animate(
          [
            { scale: 0.2, opacity: 0, filter: 'brightness(3) blur(6px)', rotate: rot },
            { offset: 0.6, scale: 1.08, opacity: 1, filter: 'brightness(1.6) blur(0)' },
            { scale: 1, filter: 'none', rotate: rot },
          ],
          { duration: dur(560), easing: EASE },
        );
      }
    }
    const po = old.get(k)?.o;
    const no = now.get(k)?.o;
    if (po && no) {
      if (no.damage > po.damage && !blown.hit.has(no.id)) {
        fx.float(center(r), `-${no.damage - po.damage}`, 'dmg');
        el.animate([{ translate: '0 0' }, { translate: '-6px 0' }, { translate: '6px 0' }, { translate: '-3px 0' }, { translate: '0 0' }], {
          duration: dur(360),
          composite: 'add',
        });
        el.animate([{ filter: 'brightness(2.2) sepia(1) hue-rotate(-40deg) saturate(4)' }, { filter: 'none' }], { duration: dur(500) });
      }
      const n = (l: [string, number][]) => l.reduce((t, [, x]) => t + x, 0);
      const d = n(no.counters) - n(po.counters);
      if (d) fx.float({ x: center(r).x, y: r.top + 18 }, `${d > 0 ? '+' : '−'}${Math.abs(d)} ●`, 'ctr');
    }
  }

  // Cards that left the board: a ghost flies to where they went, or dissolves.
  for (const [k, was] of snap.cards) {
    if (seen.has(k) || blown.keys.has(k) || hits.some((b) => before.battlefield.some((o) => o.id === b.target && String(o.key) === k))) continue;
    const g = ghostOf(was);
    const a = anchor(now.get(k), z);
    const anim = a
      ? g.animate(
          [
            { translate: '0 0', scale: 1, opacity: 1 },
            { translate: `${center(a).x - center(was.r).x}px ${center(a).y - center(was.r).y}px`, scale: 0.2, opacity: 0.2 },
          ],
          { duration: dur(560), easing: 'cubic-bezier(.5,0,.6,1)' },
        )
      : g.animate([{ scale: 1, opacity: 1, filter: 'none' }, { scale: 1.25, opacity: 0, filter: 'brightness(3) blur(8px)' }], {
          duration: dur(520),
          easing: 'ease-out',
        });
    anim.onfinish = () => g.remove();
  }

  // Life totals and poison.
  after.players.forEach((p, i) => {
    const q = before.players[i];
    const el = root.querySelector<HTMLElement>(`[data-life="${i}"]`);
    if (!el || !q) return;
    const d = p.life - q.life;
    const c = center(el.getBoundingClientRect());
    if (d && !blown.hit.has(`p${i}`)) {
      fx.float({ x: c.x + 40, y: c.y }, `${d > 0 ? '+' : ''}${d}`, d > 0 ? 'gain' : 'dmg');
      el.animate([{ scale: 1 }, { scale: 1.35, color: d > 0 ? '#7ee08a' : '#ff5a4a' }, { scale: 1 }], { duration: dur(520), easing: EASE });
    }
    const poison = (x: typeof p) => x.counters.find(([k]) => k === 'poison')?.[1] ?? 0;
    if (poison(p) > poison(q)) fx.float({ x: c.x + 40, y: c.y + 30 }, `+${poison(p) - poison(q)} poison`, 'poison');
  });

  const busy = strike(root, hits, snap.cards, before, dur, (at, text) => fx.float(at, text, 'dmg'));

  if (after.turn !== before.turn && after.turn > 0)
    fx.banner(`Turn ${after.turn} · Player ${after.active + 1}`);
  if (!after.pending && before.pending) fx.banner('Game over');
  // What chance decided: after the blows, one after another (the game waits for them too).
  return after.chance.length ? chances(after, fx, busy) : busy;
}
