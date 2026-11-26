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
const CHARGE = 380;
const IMPACT = WINDUP + CHARGE;
const HOLD = 70;
const NEXT = 420;
const BACK = 380;
/** The long way home, over the top of the window. */
const LOOP = 1400;
const STAGGER = 170;
/** How far a flying card leans into its motion, at most (degrees from upright). */
const LEAN = 20;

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

// ---- the flight ------------------------------------------------------------------------------
//
// Two layers, as an animator would draw it. The path is where the card's center goes: Hermite
// curves through the key points, each leg starting with the velocity the last one ended with, so
// the card never stops in mid-air: the only corners are the impacts, where a crash is a corner.
// A charge leaves sideways (an arc) and arrives fast (it accelerates); a rebound leaves at a
// fraction of the arrival speed (restitution); the way home slows into its place.
//
// The body rides the path on springs, simulated in small steps: it tilts gently into the direction
// it travels (never more than LEAN degrees: a card tossed across a table stays upright, it doesn't
// spin), easing into and out of the tilt without swinging (follow-through), its height chases the
// leg's (the shadow says how high; a landing overshoots into a bounce: weight), and it stretches
// with speed and squashes on impact, keeping its area (squash and stretch), wobbling back. The
// wind-up turns it to face its target and lifts it before it goes (anticipation); an impact
// freezes it for a beat (a hit-stop) before the rebound. Everything is sampled every few
// milliseconds into keyframes, so the browser plays it smoothly at any frame rate and speed.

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

/** A leg of the path: from `p0` at `t0` to `p1` at `t1`, leaving with velocity `v0` and arriving
 * with `v1` (px/ms); `z`: how high the card is carried along it (by how far along it is). */
interface Seg {
  t0: number;
  t1: number;
  p0: P;
  p1: P;
  v0: P;
  v1: P;
  z: (u: number) => number;
  /** It ends with an impact (or a landing). */
  hit?: 'impact' | 'land';
}

const add = (a: P, b: P, k = 1): P => ({ x: a.x + b.x * k, y: a.y + b.y * k });
const len = (a: P) => Math.hypot(a.x, a.y);
const unit = (a: P): P => {
  const l = len(a) || 1;
  return { x: a.x / l, y: a.y / l };
};

/** Position and velocity on a Hermite leg at time t. */
function hermite(s: Seg, t: number): { p: P; v: P } {
  const d = s.t1 - s.t0;
  const u = Math.max(0, Math.min(1, (t - s.t0) / d));
  const u2 = u * u;
  const u3 = u2 * u;
  const h = [2 * u3 - 3 * u2 + 1, u3 - 2 * u2 + u, -2 * u3 + 3 * u2, u3 - u2];
  const dh = [6 * u2 - 6 * u, 3 * u2 - 4 * u + 1, -6 * u2 + 6 * u, 3 * u2 - 2 * u];
  const m0 = { x: s.v0.x * d, y: s.v0.y * d };
  const m1 = { x: s.v1.x * d, y: s.v1.y * d };
  return {
    p: { x: h[0] * s.p0.x + h[1] * m0.x + h[2] * s.p1.x + h[3] * m1.x, y: h[0] * s.p0.y + h[1] * m0.y + h[2] * s.p1.y + h[3] * m1.y },
    v: { x: (dh[0] * s.p0.x + dh[1] * m0.x + dh[2] * s.p1.x + dh[3] * m1.x) / d, y: (dh[0] * s.p0.y + dh[1] * m0.y + dh[2] * s.p1.y + dh[3] * m1.y) / d },
  };
}

/** A damped spring's step (semi-implicit Euler): `w` its angular frequency (rad/ms), `zeta` its
 * damping ratio (below 1 it overshoots). */
function spring(x: number, v: number, goal: number, w: number, zeta: number, dt: number): [number, number] {
  const a = -w * w * (x - goal) - 2 * zeta * w * v;
  const nv = v + a * dt;
  return [x + nv * dt, nv];
}

/** The keyframes of one creature's flight. `legs`: its blows in order (the impact point `at`, in px
 * from home, and the direction it hits in); `size`: the card's long side. */
function flight(legs: { at: P; dir: P; b: Blow }[], rot0: number, home: P, dies: boolean, size: number): Frame[] {
  const segs: Seg[] = [];
  const impacts: number[] = [];
  let t = 0;
  let pos: P = { x: 0, y: 0 };
  let vel: P = { x: 0, y: 0 };
  const go = (p1: P, v1: P, ms: number, z: (u: number) => number, hit?: Seg['hit']) => {
    segs.push({ t0: t, t1: t + ms, p0: pos, p1, v0: vel, v1, z, hit });
    t += ms;
    pos = p1;
    vel = v1;
    if (hit === 'impact') impacts.push(t);
  };
  const hold = (ms: number) => {
    segs.push({ t0: t, t1: t + ms, p0: pos, p1: pos, v0: { x: 0, y: 0 }, v1: { x: 0, y: 0 }, z: () => 1.2 });
    t += ms;
    vel = { x: 0, y: 0 };
  };

  legs.forEach(({ at, dir }, i) => {
    const side = i % 2 ? -1 : 1;
    // Where it gathers before the charge: back a little (anticipation) or, after an impact, where
    // it rebounds to.
    const from = i === 0 ? add(pos, dir, -size * 0.16) : add(add(pos, dir, -size * 0.4), { x: -dir.y, y: dir.x }, side * size * 0.25);
    const d = { x: at.x - from.x, y: at.y - from.y };
    const L = len(d);
    const toward = unit(d);
    const ms = i === 0 ? CHARGE : NEXT * 0.6;
    // The launch: it is already easing sideways as the gathering ends (the arc begins), so the
    // release has no jolt.
    const launch = { x: -toward.y * side * (L / ms) * 0.9, y: toward.x * side * (L / ms) * 0.9 };
    if (i === 0) go(from, { x: launch.x * 0.6, y: launch.y * 0.6 }, WINDUP, (u) => 1 + 0.1 * u);
    else go(from, { x: launch.x * 0.6, y: launch.y * 0.6 }, NEXT * 0.4, () => 1.16);
    // The charge: the arc, accelerating into the target.
    vel = { x: launch.x * 0.6, y: launch.y * 0.6 };
    go(at, { x: toward.x * (L / ms) * 1.7, y: toward.y * (L / ms) * 1.7 }, ms, (u) => 1.12 + 0.08 * u, 'impact');
    // The hit-stop.
    hold(HOLD);
    // It leaves the impact moving back at a third of the speed it came in with.
    vel = { x: -toward.x * (L / ms) * 0.75, y: -toward.y * (L / ms) * 0.75 };
  });

  const last = legs[legs.length - 1];
  const reach = len(pos);
  let deathAt = -1;
  if (dies) {
    // It doesn't come back: it bursts after the rebound.
    go(add(pos, last.dir, -size * 0.35), { x: 0, y: 0 }, 160, () => 1.25);
    deathAt = t;
    t += 380;
  } else if (last.b.target.startsWith('p') || reach > innerHeight * 0.45) {
    // The long way home: on past the player it hit and out of the window through that edge (the
    // top when it struck upward, the bottom when it struck down), across, and back into its place
    // from that side, slowing as it lands.
    const up = pos.y < 0;
    const edge = up ? -home.y - innerHeight * 0.3 : innerHeight - home.y + innerHeight * 0.3;
    const out = pos.x >= 0 ? 1 : -1;
    const apex = { x: pos.x * 0.35 + out * innerWidth * 0.08, y: edge };
    const span = Math.abs(apex.x) + innerWidth * 0.1;
    // Up and out, the rebound turning into the climb.
    go(apex, { x: (-out * span) / (LOOP * 0.5), y: 0 }, LOOP * 0.5, (u) => 1.2 + 0.45 * Math.sin((Math.PI / 2) * u));
    // Across and down into its place, arriving gently.
    go({ x: 0, y: 0 }, { x: 0, y: (up ? 1 : -1) * 0.12 }, LOOP * 0.5, (u) => 1.2 + 0.45 * Math.cos((Math.PI / 2) * u) - 0.2 * u, 'land');
  } else {
    // A short way back, slowing into its place.
    go({ x: 0, y: 0 }, { x: 0, y: 0 }, BACK, (u) => 1.16 - 0.14 * u, 'land');
  }
  const pathEnd = t;

  // The body, on springs, sampled every DT ms; a little time after the path ends to settle.
  const DT = 6;
  const end = dies ? t : pathEnd + 420;
  const frames: Frame[] = [];
  let r = rot0;
  let rv = 0;
  let z = 1;
  let zv = 0;
  let q = 0; // stretch (+) or squash (-) along the direction of travel
  let qv = 0;
  let k = 0;
  let face = rot0;
  frames.push({ t: 0, x: 0, y: 0, r: rot0, sx: 1, sy: 1, b: 1 });
  for (let now = DT; now <= end + 1e-6; now += DT) {
    while (k < segs.length - 1 && now > segs[k].t1) {
      // Leaving a leg that ended in an impact or a landing: a squash kicked in.
      if (segs[k].hit === 'impact') qv = -0.012;
      if (segs[k].hit === 'land') zv = -0.0016;
      k++;
    }
    const s = segs[k];
    const { p, v } = now <= pathEnd ? hermite(s, now) : { p: { x: 0, y: 0 }, v: { x: 0, y: 0 } };
    const u = Math.max(0, Math.min(1, (now - s.t0) / (s.t1 - s.t0)));
    const speed = len(v);
    const holding = impacts.some((i) => now >= i && now <= i + HOLD);
    // Where it faces: its direction of travel when it moves (the target during the wind-up), then
    // as it was, lying down again if tapped, over the last part of the way home.
    if (k === 0) face = heading(legs[0].dir, face);
    else if (speed > 0.15 && !holding) {
      // It turns the way it travels, but doesn't turn round to back off: moving backward (a
      // rebound) it keeps facing what it hit, and turns as the path curves away.
      const h = heading(v, face);
      if (Math.abs(h - face) < 110) face = h;
    }
    // It tilts into its motion rather than turning to point: the direction it travels, as a tilt
    // of at most LEAN degrees from how it lay (a tapped card flies sideways, as it lies). Moving
    // straight up or down it barely tilts; sideways, fully.
    let lean = face % 360;
    if (lean > 180) lean -= 360;
    if (lean < -180) lean += 360;
    // The heading's sideways part, as a tilt: right is clockwise.
    const side = Math.sin((lean * Math.PI) / 180);
    let goal = rot0 + LEAN * side * Math.min(1, speed / 1.2);
    const homing = now > pathEnd - 260 && !dies;
    if (homing) {
      goal = rot0;
      while (goal - r > 180) goal -= 360;
      while (goal - r < -180) goal += 360;
    }
    if (!holding) [r, rv] = spring(r, rv, goal, (2 * Math.PI) / 380, 0.9, DT);
    // Height: the leg's, on a bouncy spring (landing overshoots into the table and back).
    const zGoal = now <= pathEnd ? s.z(u) : 1;
    [z, zv] = spring(z, zv, zGoal, (2 * Math.PI) / 320, 0.6, DT);
    // Stretch with speed; squashed while held against what it hit; wobbling back.
    const qGoal = holding ? -0.16 : Math.min(0.12, speed * 0.05);
    [q, qv] = spring(q, qv, qGoal, (2 * Math.PI) / 160, 0.55, DT);
    const impactAge = Math.min(...impacts.map((i) => (now >= i ? now - i : Infinity)));
    const f: Frame = { t: now, x: p.x, y: p.y, r, sx: z / Math.sqrt(1 + q), sy: z * Math.sqrt(1 + q), b: 1 + 0.9 * Math.exp(-impactAge / 70) };
    if (deathAt >= 0 && now > deathAt) {
      const d = Math.min(1, (now - deathAt) / 380);
      f.sx *= 1 + 0.35 * d;
      f.sy *= 1 + 0.35 * d;
      f.o = 1 - d;
      f.b = 1 + 2 * d;
      f.blur = 8 * d;
    }
    frames.push(f);
  }
  // It ends exactly as it was (the card itself takes over).
  if (!dies) frames.push({ t: end + DT, x: 0, y: 0, r: rot0 + Math.round((r - rot0) / 360) * 360, sx: 1, sy: 1, b: 1 });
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
