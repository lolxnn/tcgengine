// Combat damage, shown as blows. Each creature that dealt combat damage (510.2) leaves its place and
// strikes what it hit, in one flight: it winds up, turns to face its target and charges along a
// curve, accelerating, and lands with an impact (it squashes, holds a beat, the target recoils and
// flashes, the table shakes). A creature that hit several things (an attacker with trample hits its
// blocker, then the player) strikes them in turn, creatures first. Two creatures fighting each other
// meet in the middle. Then it arcs back to its place and settles as it was (a tapped attacker lies
// down again), or crumbles if the damage killed it. The life totals, the damage numbers and the
// deaths wait for the impacts.
import type { State } from './types';

/** From the start of a creature's flight to its first impact; each further impact; between
 * creatures; the way back (ms, at speed 1). */
const WINDUP = 140;
const CHARGE = 300;
const IMPACT = WINDUP + CHARGE;
const HOLD = 70;
const NEXT = 300;
const BACK = 380;
const STAGGER = 170;

export interface Blow {
  source: string;
  key: string;
  /** "pN" for a player, else an object's id. */
  target: string;
  amount: number;
  /** When it lands, from the start of the combat's animation (ms, at speed 1). */
  at: number;
  /** When its creature's flight starts. */
  start: number;
}

/** The blows the session reported (the state's combat damage), sources found in `before`; their
 * order: creatures in the order they dealt damage, each one's creature targets before players. */
export function blows(before: State, after: State): Blow[] {
  const keyOf = new Map(before.battlefield.map((o) => [o.id, String(o.key)]));
  const bySource = new Map<string, { target: string; amount: number }[]>();
  for (const [source, target, amount] of after.hits ?? []) {
    if (!keyOf.has(source) || amount <= 0) continue;
    const l = bySource.get(source) ?? [];
    const same = l.find((x) => x.target === target);
    if (same) same.amount += amount;
    else l.push({ target, amount });
    bySource.set(source, l);
  }
  const out: Blow[] = [];
  [...bySource].forEach(([source, l], i) => {
    l.sort((a, b) => Number(a.target.startsWith('p')) - Number(b.target.startsWith('p')));
    const start = i * STAGGER;
    l.forEach((x, j) => out.push({ source, key: keyOf.get(source)!, target: x.target, amount: x.amount, start, at: start + IMPACT + j * (HOLD + NEXT) }));
  });
  return out;
}

/** How long a player's life total waits before it changes: until the first blow at them lands. */
export function lifeDelay(s: State | null, seat: number): number {
  if (!s?.hits?.length) return 0;
  const at = blows(s, s).filter((b) => b.target === `p${seat}`).map((b) => b.at);
  return at.length ? Math.min(...at) : 0;
}

const center = (r: DOMRect) => ({ x: r.left + r.width / 2, y: r.top + r.height / 2 });

export interface Strike {
  /** The keys of cards whose leaving the board the blows show (no ghost of their own). */
  keys: Set<string>;
  /** Players and objects whose damage the blows show. */
  hit: Set<string>;
}

export function plan(list: Blow[]): Strike {
  return { keys: new Set(list.map((b) => b.key)), hit: new Set(list.map((b) => b.target)) };
}

/** A card's snapshot as a ghost: upright and card-shaped, centered where it was. A tapped card's
 * box on screen is its sideways bounding box; the ghost is the card itself, turned by `rotate`. */
export function ghostOf(was: { r: DOMRect; html: string; tapped: boolean }, cls = 'ghost'): HTMLElement {
  const g = document.createElement('div');
  g.className = cls;
  g.innerHTML = was.html;
  const card = g.firstElementChild as HTMLElement | null;
  card?.classList.remove('act', 'pick', 'mana-only', 'last', 'draggable', 'tapped', 'attacking', 'blocking');
  if (card) card.style.cssText = '';
  const w = was.tapped ? was.r.height : was.r.width;
  const h = was.tapped ? was.r.width : was.r.height;
  const c = center(was.r);
  Object.assign(g.style, { left: `${c.x - w / 2}px`, top: `${c.y - h / 2}px`, width: `${w}px`, height: `${h}px` });
  if (was.tapped) g.style.rotate = '90deg';
  document.body.appendChild(g);
  return g;
}

type P = { x: number; y: number };
/** A point on the quadratic curve from a to b bowed by `bow` (a share of its length) to the left. */
function along(a: P, b: P, bow: number, t: number): P {
  const mx = (a.x + b.x) / 2 - (b.y - a.y) * bow;
  const my = (a.y + b.y) / 2 + (b.x - a.x) * bow;
  const u = 1 - t;
  return { x: u * u * a.x + 2 * u * t * mx + t * t * b.x, y: u * u * a.y + 2 * u * t * my + t * t * b.y };
}
/** The card's heading toward `to` (its top facing forward), the nearest turn from `from` degrees. */
function heading(d: P, from: number): number {
  let a = (Math.atan2(d.y, d.x) * 180) / Math.PI + 90;
  while (a - from > 180) a -= 360;
  while (a - from < -180) a += 360;
  return a;
}

/** Play the blows. `was`: where the cards were and how they looked before; `float`: a damage number. */
export function strike(
  root: ParentNode,
  list: Blow[],
  was: Map<string, { r: DOMRect; html: string; tapped: boolean }>,
  before: State,
  dur: (ms: number) => number,
  float: (at: { x: number; y: number }, text: string) => void,
): void {
  const keyOf = new Map(before.battlefield.map((o) => [o.id, String(o.key)]));
  const struck = new Set<string>();
  const board = root.querySelector<HTMLElement>('[data-board]');
  const sources = [...new Set(list.map((b) => b.source))];

  for (const source of sources) {
    const mine = list.filter((b) => b.source === source);
    const from = was.get(mine[0].key);
    if (!from) continue;
    const live = root.querySelector<HTMLElement>(`[data-board] [data-key="${mine[0].key}"]`);
    const dies = !live;
    const home = center(from.r);
    const rot0 = from.tapped ? 90 : 0;

    // Where each blow lands, relative to home: short of the target's center, by the card's half
    // length; two creatures fighting each other meet in the middle.
    const legs = mine
      .map((b) => {
        const lifeEl = b.target.startsWith('p') ? root.querySelector<HTMLElement>(`[data-life="${b.target.slice(1)}"]`) : null;
        const targetEl = lifeEl ?? root.querySelector<HTMLElement>(`[data-board] [data-id="${b.target}"]`);
        const targetKey = keyOf.get(b.target);
        const to = targetEl?.getBoundingClientRect() ?? (targetKey ? was.get(targetKey)?.r : undefined);
        if (!to) return null;
        const t = center(to);
        const d = { x: t.x - home.x, y: t.y - home.y };
        const dist = Math.hypot(d.x, d.y) || 1;
        const mutual = list.some((o) => o.source === b.target && o.target === b.source);
        const short = Math.max(from.r.width, from.r.height) * 0.42;
        const f = Math.max(0.15, mutual ? 0.5 - short / 2 / dist : 1 - short / dist);
        return { b, t, lifeEl, targetEl, targetKey, at: { x: d.x * f, y: d.y * f }, dir: { x: d.x / dist, y: d.y / dist } };
      })
      .filter((x): x is NonNullable<typeof x> => !!x);
    if (!legs.length) continue;

    // The flight, as keyframes on a timeline in ms.
    const frames: { t: number; x: number; y: number; r: number; sx: number; sy: number; o?: number; f?: string; e?: string }[] = [];
    const first = legs[0];
    let face = heading(first.dir, rot0);
    frames.push({ t: 0, x: 0, y: 0, r: rot0, sx: 1, sy: 1, e: 'cubic-bezier(.3,0,.4,1)' });
    // Wind-up: back and a little up, turning to face the target.
    frames.push({ t: WINDUP, x: -first.dir.x * 22, y: -first.dir.y * 22, r: face, sx: 1.1, sy: 1.1, e: 'linear' });
    let pos: P = frames[1];
    let t = WINDUP;
    legs.forEach((leg, i) => {
      const span = i === 0 ? CHARGE : NEXT;
      if (i > 0) face = heading({ x: leg.at.x - pos.x, y: leg.at.y - pos.y }, face);
      // The charge: along a curve, accelerating (samples spaced by t², linear between).
      const bow = i % 2 ? -0.16 : 0.16;
      for (let k = 1; k <= 6; k++) {
        const u = k / 6;
        const p = along(pos, leg.at, bow, u * u);
        frames.push({ t: t + span * u, x: p.x, y: p.y, r: face, sx: 1.1 + 0.12 * u, sy: 1.1 + 0.12 * u, e: 'linear' });
      }
      t += span;
      // Impact: squashed against the target, a beat held.
      frames[frames.length - 1] = { ...frames[frames.length - 1], sx: 1.3, sy: 1.0, f: 'brightness(1.5)' };
      frames.push({ t: t + HOLD, x: leg.at.x - leg.dir.x * 6, y: leg.at.y - leg.dir.y * 6, r: face, sx: 1.18, sy: 1.14, f: 'brightness(1)', e: 'cubic-bezier(.2,.7,.3,1)' });
      t += HOLD;
      pos = frames[frames.length - 1];
    });
    // Back home on a curve (decelerating), lying down again if it was tapped; or crumbling.
    if (dies) {
      frames.push({ t: t + 420, x: pos.x * 0.92, y: pos.y * 0.92, r: face, sx: 1.4, sy: 1.4, o: 0, f: 'brightness(3) blur(8px)' });
    } else {
      for (let k = 1; k <= 5; k++) {
        const u = 1 - (1 - k / 5) ** 2;
        const p = along(pos, { x: 0, y: 0 }, -0.2, u);
        frames.push({ t: t + (BACK * k) / 5, x: p.x, y: p.y, r: face + (rot0 - face) * u, sx: 1.18 - 0.18 * u, sy: 1.14 - 0.14 * u, e: 'linear' });
      }
    }
    const total = frames[frames.length - 1].t;

    const g = ghostOf(from, 'ghost flyer');
    g.style.rotate = '';
    if (live) live.style.visibility = 'hidden';
    const anim = g.animate(
      frames.map((k) => ({
        offset: k.t / total,
        transform: `translate(${k.x}px, ${k.y}px) rotate(${k.r}deg) scale(${k.sx}, ${k.sy})`,
        ...(k.o !== undefined ? { opacity: k.o } : {}),
        ...(k.f ? { filter: k.f } : {}),
        easing: k.e ?? 'linear',
      })),
      { duration: dur(total), delay: dur(mine[0].start), fill: 'backwards' },
    );
    const end = () => {
      g.remove();
      if (live) live.style.visibility = '';
    };
    anim.onfinish = end;
    anim.oncancel = end;

    for (const leg of legs) {
      setTimeout(() => land(leg), dur(leg.b.at));
    }
  }

  function land(leg: { b: Blow; t: P; lifeEl: HTMLElement | null; targetEl: HTMLElement | null; targetKey?: string; dir: P }) {
    const { b, t, lifeEl, targetEl, targetKey, dir } = leg;
    float({ x: t.x + (lifeEl ? 40 : 0), y: t.y }, `-${b.amount}`);
    // The table takes the hit, a little, harder for bigger blows.
    const k = Math.min(1, b.amount / 6);
    board?.animate(
      [
        { translate: '0 0' },
        { translate: `${dir.x * (4 + 6 * k)}px ${dir.y * (4 + 6 * k)}px` },
        { translate: `${-dir.x * 3}px ${-dir.y * 3}px` },
        { translate: '0 0' },
      ],
      { duration: dur(220), easing: 'ease-out', composite: 'add' },
    );
    if (targetEl) {
      targetEl.animate(
        [
          { translate: '0 0', scale: 1, filter: 'none' },
          { translate: `${dir.x * 16}px ${dir.y * 16}px`, scale: lifeEl ? 1.5 : 0.94, filter: 'brightness(2) sepia(1) hue-rotate(-40deg) saturate(4)', offset: 0.15 },
          { translate: `${-dir.x * 7}px ${-dir.y * 7}px`, offset: 0.4 },
          { translate: `${dir.x * 3}px ${dir.y * 3}px`, offset: 0.65 },
          { translate: '0 0', scale: 1, filter: 'none' },
        ],
        { duration: dur(560), easing: 'ease-out', composite: 'add' },
      );
    }
    // A creature the blow killed crumbles now.
    if (!targetEl && targetKey && !struck.has(targetKey)) {
      struck.add(targetKey);
      const dead = was.get(targetKey);
      if (dead) {
        const d = ghostOf(dead);
        d.animate([{ scale: 1, opacity: 1, filter: 'none' }, { scale: 1.25, opacity: 0, filter: 'brightness(3) blur(8px)' }], {
          duration: dur(480),
          easing: 'ease-out',
        }).onfinish = () => d.remove();
      }
    }
  }
}
