// Combat damage, shown as blows. Each creature that dealt combat damage (510.2) leaves its place and
// strikes what it hit, in one flight: it winds up, turns to face its target and charges along a
// curve, accelerating, and lands with an impact (it squashes, holds a beat, the target recoils and
// flashes, sparks fly, the table shakes). A creature that hit several things (an attacker with
// trample hits its blocker, then the player) strikes them in turn, creatures first. Two creatures
// fighting each other meet in the middle. Then it goes home: from a player, the long way, looping
// out over the top of the window and dropping back into its place; from a creature, a short way.
// It lands and settles as it was (a tapped attacker lies down again), or bursts where it struck if
// the damage killed it. The life totals, the damage numbers and the deaths wait for the impacts.
import type { State } from './types';

/** From the start of a creature's flight to its first impact; each further impact; between
 * creatures; the way back (ms, at speed 1). */
const WINDUP = 140;
const CHARGE = 300;
const IMPACT = WINDUP + CHARGE;
const HOLD = 70;
const NEXT = 300;
const BACK = 380;
/** The long way home, over the top of the window. */
const LOOP = 1000;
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
/** The card's heading toward `to` (its top facing forward), the nearest turn from `from` degrees. */
function heading(d: P, from: number): number {
  let a = (Math.atan2(d.y, d.x) * 180) / Math.PI + 90;
  while (a - from > 180) a -= 360;
  while (a - from < -180) a += 360;
  return a;
}

// ---- the flight's path ----------------------------------------------------------------------
//
// A creature's flight is a chain of legs, each a cubic curve worked out from where things are on
// the screen now. Its position along a leg follows an easing (a charge accelerates into the
// impact; a return decelerates into its place); its heading follows the curve, so the card turns
// the way it travels; its size is its height above the table (a shadow under it says so). An
// impact is a corner in the path, as a crash is: the card stops dead, holds a beat, rebounds. A
// creature that hit a player goes home the long way: it loops out of the window through the edge
// beyond that player (the top for yours striking up, the bottom for an opponent's striking down)
// and comes back into its place from that side.

interface Frame {
  t: number;
  x: number;
  y: number;
  r: number;
  sx: number;
  sy: number;
  o?: number;
  b?: number;
  blur?: number;
}
interface Leg {
  /** A cubic curve, in px from home. */
  c: [P, P, P, P];
  ms: number;
  ease: (u: number) => number;
  /** Scale along the leg (s: how far along it is). */
  size: (s: number) => number;
  /** Turn toward the curve's heading (else keep the last). */
  steer?: boolean;
  /** The heading it ends with, blended in over its last part (to lie down at home). */
  settle?: number;
}

const bez = (c: [P, P, P, P], s: number): P => {
  const u = 1 - s;
  const k = [u * u * u, 3 * u * u * s, 3 * u * s * s, s * s * s];
  return { x: k[0] * c[0].x + k[1] * c[1].x + k[2] * c[2].x + k[3] * c[3].x, y: k[0] * c[0].y + k[1] * c[1].y + k[2] * c[2].y + k[3] * c[3].y };
};
const add = (a: P, b: P, k = 1): P => ({ x: a.x + b.x * k, y: a.y + b.y * k });
const easeIn = (u: number) => u * u * (0.5 + 0.5 * u);
const easeOut = (u: number) => 1 - (1 - u) ** 3;
const easeInOut = (u: number) => (u < 0.5 ? 4 * u * u * u : 1 - (-2 * u + 2) ** 3 / 2);

/** The keyframes of one creature's flight. `legs`: its blows in order (the impact point `at`, in px
 * from home, and the direction it hits in); `size`: the card's long side. */
function flight(legs: { at: P; dir: P; b: Blow }[], rot0: number, home: P, dies: boolean, size: number): Frame[] {
  const frames: Frame[] = [{ t: 0, x: 0, y: 0, r: rot0, sx: 1, sy: 1 }];
  let t = 0;
  let pos: P = { x: 0, y: 0 };
  let face = rot0;
  const run = (leg: Leg) => {
    const n = Math.max(4, Math.ceil(leg.ms / 14));
    for (let k = 1; k <= n; k++) {
      const u = k / n;
      const s = leg.ease(u);
      const p = bez(leg.c, s);
      if (leg.steer) {
        const q = bez(leg.c, Math.min(1, s + 0.02));
        const d = Math.hypot(q.x - p.x, q.y - p.y) > 0.5 ? { x: q.x - p.x, y: q.y - p.y } : null;
        if (d) face = heading(d, face);
      }
      let r = face;
      if (leg.settle !== undefined && u > 0.6) {
        // The nearest turn that lies it down as it was.
        let goal = leg.settle;
        while (goal - face > 180) goal -= 360;
        while (goal - face < -180) goal += 360;
        r = face + (goal - face) * easeOut((u - 0.6) / 0.4);
        if (k === n) face = r;
      }
      const z = leg.size(s);
      frames.push({ t: t + leg.ms * u, x: p.x, y: p.y, r, sx: z, sy: z });
    }
    t += leg.ms;
    pos = leg.c[3];
  };

  legs.forEach(({ at, dir }, i) => {
    const perp = { x: -dir.y, y: dir.x };
    const side = i % 2 ? -1 : 1;
    if (i === 0) {
      // Wind up: back a little, rising, turning to face the target.
      const w = add(pos, dir, -size * 0.18);
      run({ c: [pos, add(pos, dir, -size * 0.06), w, w], ms: WINDUP, ease: easeOut, size: (s) => 1 + 0.1 * s, steer: false });
      face = heading(dir, rot0);
      frames[frames.length - 1].r = face;
    } else {
      // Rebound from the last impact, then on to the next target.
      const back = add(add(pos, dir, -size * 0.35), perp, side * size * 0.2);
      run({ c: [pos, add(pos, dir, -size * 0.25), back, back], ms: NEXT * 0.4, ease: easeOut, size: () => 1.14 });
    }
    // The charge: a curve bowed to one side, accelerating into the target.
    const L = Math.hypot(at.x - pos.x, at.y - pos.y);
    const toward = L ? { x: (at.x - pos.x) / L, y: (at.y - pos.y) / L } : dir;
    const tperp = { x: -toward.y, y: toward.x };
    run({
      c: [pos, add(add(pos, tperp, side * L * 0.32), toward, L * 0.1), add(at, toward, -L * 0.3), at],
      ms: i === 0 ? CHARGE : NEXT * 0.6,
      ease: easeIn,
      size: (s) => 1.12 + 0.1 * s,
      steer: true,
    });
    // Impact: it stops dead, squashed against what it hit, and holds a beat.
    const hit = frames[frames.length - 1];
    hit.sx = 1.34;
    hit.sy = 1.02;
    hit.b = 1.7;
    t += HOLD;
    frames.push({ t, x: at.x - dir.x * 4, y: at.y - dir.y * 4, r: face, sx: 1.22, sy: 1.18, b: 1.1 });
    pos = frames[frames.length - 1];
  });

  const last = legs[legs.length - 1];
  const perp = { x: -last.dir.y, y: last.dir.x };
  const rebound = add(add(pos, last.dir, -size * 0.45), perp, size * 0.15);
  if (dies) {
    // It doesn't come back: it bursts where it struck.
    run({ c: [pos, add(pos, last.dir, -size * 0.2), rebound, rebound], ms: 160, ease: easeOut, size: (s) => 1.2 + 0.1 * s });
    t += 380;
    frames.push({ t, x: rebound.x, y: rebound.y, r: face, sx: 1.5, sy: 1.5, o: 0, b: 3, blur: 8 });
    return frames;
  }
  run({ c: [pos, add(pos, last.dir, -size * 0.2), rebound, rebound], ms: 170, ease: easeOut, size: () => 1.18, steer: false });
  const farBlow = last.b.target.startsWith('p') || Math.hypot(pos.x, pos.y) > innerHeight * 0.45;
  if (farBlow) {
    // The long way home: on past the player it hit and out of the window through that edge (the
    // top when it struck upward, the bottom when it struck down), round, and back into its place
    // from that side.
    const up = pos.y < 0;
    const edge = up ? -home.y - innerHeight * 0.32 : innerHeight - home.y + innerHeight * 0.32;
    const out = rebound.x >= 0 ? 1 : -1;
    run({
      c: [rebound, { x: rebound.x + out * innerWidth * 0.1, y: edge }, { x: -out * innerWidth * 0.12, y: edge }, { x: 0, y: (up ? -1 : 1) * size * 0.15 }],
      ms: LOOP,
      ease: easeInOut,
      size: (s) => 1.18 + 0.55 * Math.sin(Math.PI * s),
      steer: true,
      settle: rot0,
    });
  } else {
    // A short way back, decelerating.
    const L = Math.hypot(rebound.x, rebound.y);
    run({
      c: [rebound, add(rebound, perp, L * 0.25), { x: 0, y: -size * 0.12 }, { x: 0, y: -size * 0.04 }],
      ms: BACK,
      ease: easeOut,
      size: (s) => 1.18 - 0.16 * s,
      steer: false,
      settle: rot0,
    });
  }
  // Landing: it touches down, squashes, settles.
  t += 90;
  frames.push({ t, x: 0, y: 0, r: rot0 + Math.round((face - rot0) / 360) * 360, sx: 1.08, sy: 0.92 });
  t += 140;
  frames.push({ t, x: 0, y: 0, r: rot0 + Math.round((face - rot0) / 360) * 360, sx: 1, sy: 1 });
  return frames;
}

/** Sparks where a blow lands: short streaks thrown back the way it came and to the sides, more for
 * a bigger blow. */
function sparks(at: P, dir: P, amount: number, dur: (ms: number) => number): void {
  const n = Math.min(16, 7 + amount);
  const base = Math.atan2(-dir.y, -dir.x);
  for (let i = 0; i < n; i++) {
    const a = base + (Math.random() - 0.5) * Math.PI * 1.5;
    const len = 10 + Math.random() * 14;
    const dist = 28 + Math.random() * 46;
    const s = document.createElement('div');
    s.className = 'spark';
    Object.assign(s.style, { left: `${at.x}px`, top: `${at.y}px`, height: `${len}px`, rotate: `${(a * 180) / Math.PI + 90}deg` });
    if (i % 3 === 0) s.style.background = 'var(--danger)';
    document.body.appendChild(s);
    s.animate(
      [
        { translate: '0 0', scale: '1 1', opacity: 1 },
        { translate: `${Math.cos(a) * dist}px ${Math.sin(a) * dist}px`, scale: '1 0.2', opacity: 0 },
      ],
      { duration: dur(260 + Math.random() * 160), easing: 'cubic-bezier(.1,.7,.3,1)' },
    ).onfinish = () => s.remove();
  }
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
  // A creature that dies while it strikes bursts in its own flight: not again where it stood.
  for (const b of list) if (!root.querySelector(`[data-board] [data-key="${b.key}"]`)) struck.add(b.key);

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
        const dir = { x: d.x / dist, y: d.y / dist };
        // Where the blow is felt: at the target, or where two fighting creatures meet.
        const hitAt = mutual ? { x: home.x + d.x / 2, y: home.y + d.y / 2 } : { x: t.x - dir.x * 16, y: t.y - dir.y * 16 };
        return { b, t, hitAt, lifeEl, targetEl, targetKey, at: { x: d.x * f, y: d.y * f }, dir };
      })
      .filter((x): x is NonNullable<typeof x> => !!x);
    if (!legs.length) continue;

    const frames = flight(legs, rot0, home, dies, Math.max(from.r.width, from.r.height));
    const total = frames[frames.length - 1].t;

    const g = ghostOf(from, 'ghost flyer');
    g.style.rotate = '';
    if (live) live.style.visibility = 'hidden';
    const anim = g.animate(
      frames.map((k) => ({
        offset: k.t / total,
        transform: `translate(${k.x}px, ${k.y}px) rotate(${k.r}deg) scale(${k.sx}, ${k.sy})`,
        opacity: k.o ?? 1,
        // Higher (larger) casts a longer shadow; an impact flashes.
        filter: `brightness(${k.b ?? 1}) drop-shadow(0 ${((k.sx - 1) * 46).toFixed(1)}px ${((k.sx - 1) * 60).toFixed(1)}px rgb(0 0 0 / 0.5))${k.blur ? ` blur(${k.blur}px)` : ''}`,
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

  function land(leg: { b: Blow; t: P; hitAt: P; lifeEl: HTMLElement | null; targetEl: HTMLElement | null; targetKey?: string; dir: P }) {
    const { b, t, lifeEl, targetEl, targetKey, dir } = leg;
    float(lifeEl ? { x: t.x + 40, y: t.y } : leg.hitAt, `-${b.amount}`);
    sparks(leg.hitAt, dir, b.amount, dur);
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
