// Combat damage, shown as blows. Each creature that dealt combat damage (510.2) leaves its place and
// strikes what it hit, in one flight: it winds up, turns to face its target and charges along a
// curve, accelerating, and lands with an impact (it squashes, holds a beat, the target recoils and
// flashes, sparks fly, the table shakes). A creature that hit several things (an attacker with
// trample hits its blocker, then the player) strikes them in turn, creatures first. Two creatures
// fighting each other meet in the middle. Then it goes home: from a player, the long way, looping
// out over the top of the window and dropping back into its place; from a creature, a short way.
// It lands and settles as it was (a tapped attacker lies down again), or bursts where it struck if
// the damage killed it. The life totals, the damage numbers and the deaths wait for the impacts.
import { fxLayer } from './fx';
import type { State } from './types';

/** Everything that sets how a blow moves: times in ms at speed 1, sizes as shares of the card's
 * long side or of the window. The defaults are below; on the dev server, /dev/blows tunes them live
 * (kept in this browser, and copied out as code to paste here). */
export const TUNE_DEFAULTS = {
  /** The wind-up before a charge. */
  windup: 430,
  /** The first charge, from the wind-up to the impact. */
  charge: 380,
  /** The hit-stop: held still against what it hit. */
  hold: 70,
  /** Each further charge (trample on to the player, a second blocker). */
  next: 420,
  /** A fight resolving: the loser dissolves, the winner waits. */
  resolve: 560,
  /** The short way home (from a creature). */
  back: 380,
  /** The long way home, out of the window and back (from a player). */
  loop: 1400,
  /** Between attackers' flights. */
  stagger: 170,
  /** How far it winds back (share of the card). */
  windupBack: 0.51,
  /** How much a charge bows to the side (share of its length). */
  bow: 0.27,
  /** How high it flies on a charge (extra size). */
  lift: 0.08,
  /** How high it rises on the long way home (extra size at the top). */
  loopLift: 0.56,
  /** How far beyond the window's edge the long way goes (share of the window's height). */
  loopOut: 0.7,
  /** Squashed while held against what it hit (share). */
  squash: 0.16,
  /** Stretched with speed, at most (share). */
  stretch: 0.12,
  /** The landing's bounce (how hard it drops into the table). */
  bounce: 3.8,
  /** The table's shake on an impact, px (more for bigger blows). */
  shake: 15,
  /** How far the target recoils, px. */
  recoil: 16,
  /** Sparks per impact, besides one per point of damage. */
  sparks: 7,
};
export type Tune = typeof TUNE_DEFAULTS;
/** The values in use (the dev page changes them). */
export const tune: Tune = { ...TUNE_DEFAULTS };
const TUNE_KEY = 'tcg-dev-blow-tune';
// On the dev server, the values tuned on /dev/blows apply to games too.
if (import.meta.env?.DEV) {
  try {
    Object.assign(tune, JSON.parse(localStorage.getItem(TUNE_KEY) ?? '{}'));
  } catch {
    // None kept.
  }
}
/** Keep the values in use (the dev page, after a change). */
export function saveTune(): void {
  try {
    localStorage.setItem(TUNE_KEY, JSON.stringify(tune));
  } catch {
    // Not kept.
  }
}
const impactAt = () => tune.windup + tune.charge;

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
  /** A creature died in this exchange (the target, or the source if this was its last blow and it
   * died): the fight resolves where it happened before the striker moves on. */
  resolve: boolean;
  /** Its creature dies of the combat (it dissolves where it last struck). */
  dies: boolean;
}

/** When every blow lands. Attackers go first, in the order they dealt damage, staggered; each one's
 * creature targets before players (trample: the blocker, then the player). A creature that struck
 * back at one that struck it (a blocker and its attacker) is timed to meet it: its flight starts
 * so that its blow lands with the other's. An exchange that killed a creature resolves (tune.resolve)
 * before the striker charges on or goes home. `alive`: whether an object is still on the
 * battlefield after the damage; `attacking`: whether it is an attacker. */
function schedule(hits: [string, string, number][], alive: (id: string) => boolean, attacking: (id: string) => boolean) {
  const bySource = new Map<string, { target: string; amount: number }[]>();
  for (const [source, target, amount] of hits) {
    if (amount <= 0) continue;
    const l = bySource.get(source) ?? [];
    const same = l.find((x) => x.target === target);
    if (same) same.amount += amount;
    else l.push({ target, amount });
    bySource.set(source, l);
  }
  const sources = [...bySource.keys()].sort((a, b) => Number(attacking(b)) - Number(attacking(a)));
  const out: Omit<Blow, 'key'>[] = [];
  let slot = 0;
  for (const source of sources) {
    const l = bySource.get(source)!;
    l.sort((a, b) => Number(a.target.startsWith('p')) - Number(b.target.startsWith('p')));
    // Meeting a creature already in the air that strikes this one: land together.
    const meet = out.find((o) => o.source === l[0].target && o.target === source);
    const start = meet ? meet.at - impactAt() : slot++ * tune.stagger;
    const dies = !alive(source);
    let at = start + impactAt();
    l.forEach((x, j) => {
      const last = j === l.length - 1;
      const resolve = (!x.target.startsWith('p') && !alive(x.target)) || (last && dies);
      out.push({ source, target: x.target, amount: x.amount, start, at, resolve, dies });
      at += tune.hold + (resolve ? tune.resolve : 0) + tune.next;
    });
  }
  return out;
}

/** The blows the session reported (the state's combat damage): who died is who is gone after. */
export function blows(before: State, after: State): Blow[] {
  const keyOf = new Map(before.battlefield.map((o) => [o.id, String(o.key)]));
  const live = new Set(after.battlefield.map((o) => o.id));
  const att = new Set(before.battlefield.filter((o) => o.attacking).map((o) => o.id));
  return schedule(after.hits ?? [], (id) => live.has(id), (id) => att.has(id))
    .filter((b) => keyOf.has(b.source))
    .map((b) => ({ ...b, key: keyOf.get(b.source)! }));
}

/** How long a player's life total waits before it changes: until the first blow at them lands. */
export function lifeDelay(s: State | null, seat: number): number {
  if (!s?.hits?.length) return 0;
  const live = new Set(s.battlefield.map((o) => o.id));
  const att = new Set(s.battlefield.filter((o) => o.attacking).map((o) => o.id));
  const at = schedule(s.hits, (id) => live.has(id), (id) => att.has(id))
    .filter((b) => b.target === `p${seat}`)
    .map((b) => b.at);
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
export function ghostOf(was: { r: DOMRect; html: string; tapped: boolean; w?: number; h?: number }, cls = 'ghost'): HTMLElement {
  const g = document.createElement('div');
  g.className = cls;
  g.innerHTML = was.html;
  const card = g.firstElementChild as HTMLElement | null;
  card?.classList.remove('act', 'pick', 'mana-only', 'last', 'draggable', 'tapped', 'attacking', 'blocking');
  if (card) card.style.cssText = '';
  // Its upright size: the card's own (layout) size when known, else from its box on screen.
  const w = was.w ?? (was.tapped ? was.r.height : was.r.width);
  const h = was.h ?? (was.tapped ? was.r.width : was.r.height);
  const c = center(was.r);
  Object.assign(g.style, { left: `${c.x - w / 2}px`, top: `${c.y - h / 2}px`, width: `${w}px`, height: `${h}px` });
  if (was.tapped) g.style.rotate = '90deg';
  fxLayer().appendChild(g);
  return g;
}

type P = { x: number; y: number };

// ---- the flight ------------------------------------------------------------------------------
//
// A flight is a few legs: the wind-up, a charge at each thing it hits, the way home. Each leg is
// one plain curve (a gentle arc), travelled at an eased speed measured along the curve itself, so
// a charge speeds up evenly into its target and the way home slows evenly into its place.
//
// Each leg has one angle the card turns to: the direction from where the leg starts to where it
// ends (a charge lines the card up with the way to its target, leading with whichever end needs
// the smaller turn), or how it lay (the way home). The card turns fast
// as the leg begins and eases into that angle, then holds it; a target angle that moved with the
// curve would keep the card turning. A tapped creature stands up as it winds up to attack, and lies
// down again on the way home.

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
  /** The curve, a point at s in [0, 1]. */
  at: (s: number) => P;
  ms: number;
  /** Distance along the curve (0..1) at time u (0..1). */
  ease: (u: number) => number;
  /** The angle the card turns to, and how much of the leg the turn takes. */
  angle: number;
  turn: number;
  /** The card's size along the leg (its height above the table). */
  z: (u: number) => number;
  /** It ends with an impact. */
  impact?: boolean;
  /** The impact killed a creature: the fight resolves there first (tune.resolve); `dissolve`: this one,
   * which then doesn't move on. */
  resolve?: boolean;
  dissolve?: boolean;
  /** The direction it struck in. */
  dir?: P;
}

const add = (a: P, b: P, k = 1): P => ({ x: a.x + b.x * k, y: a.y + b.y * k });
const len = (a: P) => Math.hypot(a.x, a.y);
const unit = (a: P): P => {
  const l = len(a) || 1;
  return { x: a.x / l, y: a.y / l };
};
const easeInQuad = (u: number) => u * u;
const easeOutCubic = (u: number) => 1 - (1 - u) ** 3;
const easeInOutCubic = (u: number) => (u < 0.5 ? 4 * u * u * u : 1 - (-2 * u + 2) ** 3 / 2);

/** A quadratic or cubic Bézier, reparametrized by arc length: `at(s)` is the point s of the way
 * along it (a Bézier's own parameter bunches up where it curves). */
function curve(...c: P[]): (s: number) => P {
  const raw = (t: number): P => {
    const u = 1 - t;
    if (c.length === 3) return { x: u * u * c[0].x + 2 * u * t * c[1].x + t * t * c[2].x, y: u * u * c[0].y + 2 * u * t * c[1].y + t * t * c[2].y };
    const k = [u * u * u, 3 * u * u * t, 3 * u * t * t, t * t * t];
    return { x: k[0] * c[0].x + k[1] * c[1].x + k[2] * c[2].x + k[3] * c[3].x, y: k[0] * c[0].y + k[1] * c[1].y + k[2] * c[2].y + k[3] * c[3].y };
  };
  const N = 96;
  const lens = [0];
  let prev = raw(0);
  for (let i = 1; i <= N; i++) {
    const p = raw(i / N);
    lens.push(lens[i - 1] + Math.hypot(p.x - prev.x, p.y - prev.y));
    prev = p;
  }
  const total = lens[N] || 1;
  return (s: number) => {
    const want = Math.max(0, Math.min(1, s)) * total;
    let i = 1;
    while (i < N && lens[i] < want) i++;
    const f = (want - lens[i - 1]) / (lens[i] - lens[i - 1] || 1);
    return raw((i - 1 + f) / N);
  };
}

/** A damped spring's step (semi-implicit Euler): `w` its angular frequency (rad/ms), `zeta` its
 * damping ratio (below 1 it overshoots). */
function spring(x: number, v: number, goal: number, w: number, zeta: number, dt: number): [number, number] {
  const a = -w * w * (x - goal) - 2 * zeta * w * v;
  const nv = v + a * dt;
  return [x + nv * dt, nv];
}

/** The angle equal to `a` (mod 360) nearest to `from`. */
function near(a: number, from: number): number {
  while (a - from > 180) a -= 360;
  while (a - from < -180) a += 360;
  return a;
}
/** The card's angle along `d`: its long side lined up with the way it goes, leading with whichever
 * end is nearer how it is turned now (`from`), so it never turns more than a quarter turn (an
 * upright card striking down stays upright; a tapped one stands up). */
function along(d: P, from: number): number {
  const a = near((Math.atan2(d.y, d.x) * 180) / Math.PI + 90, from);
  const b = near(a + 180, from);
  // About the same turn either way (a tapped card charging straight up or down): upright, not upside
  // down.
  if (Math.abs(Math.abs(a - from) - Math.abs(b - from)) < 15) {
    const tilt = (x: number) => Math.abs(((x % 360) + 540) % 360 - 180);
    return tilt(a) <= tilt(b) ? a : b;
  }
  return Math.abs(a - from) <= Math.abs(b - from) ? a : b;
}

/** Where a flight ends: the card's place on the table now (px from where it started: the board may
 * have moved meanwhile, a row re-centered), how it lies there (90: tapped) and its size there (as a
 * share of the size it started at). It lands exactly as the card it hands over to. */
export interface Landing {
  at: P;
  rot: number;
  scale: number;
}

/** The keyframes of one creature's flight. `legs`: its blows in order (the impact point `at`, in px
 * from home, and the direction it hits in); `size`: the card's long side; `land`: where it ends. */
function flight(blowsOf: { at: P; dir: P; b: Blow }[], rot0: number, home: P, dies: boolean, size: number, land: Landing): Frame[] {
  const legs: Leg[] = [];
  let pos: P = { x: 0, y: 0 };
  let angle = rot0;

  blowsOf.forEach(({ at, dir, b }, i) => {
    const side = i % 2 ? -1 : 1;
    if (i === 0) {
      // The wind-up: back a little and up, turning to face the target (a tapped card stands up).
      const w = add(pos, dir, -size * tune.windupBack);
      angle = along({ x: at.x - w.x, y: at.y - w.y }, angle);
      legs.push({ at: curve(pos, add(pos, w, 0.5), w), ms: tune.windup, ease: easeInOutCubic, angle, turn: 1, z: (u) => 1 + tune.lift * u });
      pos = w;
    }
    // The charge: a gentle arc at the target, accelerating. After an impact, the curve leaves the
    // way the card bounced (back along where it came from), and bends round to the next.
    const d = { x: at.x - pos.x, y: at.y - pos.y };
    const L = len(d);
    const perp = { x: -d.y / (L || 1), y: d.x / (L || 1) };
    const mid = add(add(pos, d, 0.5), perp, side * L * tune.bow);
    const c = i === 0 ? curve(pos, mid, at) : curve(pos, add(pos, blowsOf[i - 1].dir, -size * 0.7), add(mid, perp, side * L * tune.bow * 0.6), at);
    angle = along(d, angle);
    const lastBlow = i === blowsOf.length - 1;
    legs.push({
      at: c,
      ms: i === 0 ? tune.charge : tune.next,
      ease: easeInQuad,
      angle,
      turn: 0.45,
      z: (u) => 1 + tune.lift + tune.lift * 0.5 * Math.sin(Math.PI * u),
      impact: true,
      resolve: b.resolve,
      dissolve: lastBlow && dies,
      dir,
    });
    pos = at;
  });

  const last = blowsOf[blowsOf.length - 1];
  const frames: Frame[] = [];
  let t = 0;
  let r = rot0;
  let lift = 1;
  const impacts: number[] = [];
  const run = (leg: Leg) => {
    const r0 = r;
    const end = leg.at(1);
    const n = Math.max(3, Math.round(leg.ms / 8));
    for (let k = 1; k <= n; k++) {
      const u = k / n;
      const p = leg.at(leg.ease(u));
      r = r0 + (leg.angle - r0) * easeOutCubic(Math.min(1, u / leg.turn));
      lift = leg.z(u);
      frames.push({ t: t + leg.ms * u, x: p.x, y: p.y, r, sx: lift, sy: lift });
    }
    t += leg.ms;
    if (leg.impact) {
      impacts.push(t);
      // The hit: a quick pulse, and a beat held still.
      frames[frames.length - 1].b = 1.6;
      frames.push({ t: t + tune.hold * 0.3, x: end.x, y: end.y, r, sx: lift, sy: lift, b: 1.3 });
      frames.push({ t: t + tune.hold, x: end.x, y: end.y, r, sx: lift, sy: lift, b: 1 });
      t += tune.hold;
      if (leg.dissolve) {
        // It lost: it dissolves where it struck, easing out (larger, fainter, blurred).
        const n = Math.round(tune.resolve / 10);
        for (let k = 1; k <= n; k++) {
          const u = easeInOutCubic(k / n);
          frames.push({ t: t + (tune.resolve * k) / n, x: end.x, y: end.y, r, sx: lift * (1 + 0.3 * u), sy: lift * (1 + 0.3 * u), o: 1 - u, b: 1 + 1.6 * u, blur: 8 * u });
        }
        t += tune.resolve;
      } else if (leg.resolve) {
        // It won: it stays where it struck, easing back a little from the contact, while the loser
        // dissolves; then it moves on.
        const back = add(end, leg.dir ?? { x: 0, y: 0 }, -size * 0.1);
        const n = Math.round(tune.resolve / 10);
        for (let k = 1; k <= n; k++) {
          const u = easeOutCubic(k / n);
          frames.push({ t: t + (tune.resolve * k) / n, x: end.x + (back.x - end.x) * u, y: end.y + (back.y - end.y) * u, r, sx: lift, sy: lift, b: 1 });
        }
        t += tune.resolve;
        pos = back;
        return;
      }
    }
    pos = end;
  };
  frames.push({ t: 0, x: 0, y: 0, r: rot0, sx: 1, sy: 1, b: 1 });
  pos = { x: 0, y: 0 };
  for (const leg of legs) run(leg);

  // It died: it dissolved where it last struck.
  if (dies) return body(frames, impacts, false);
  // Home is where the card is now, lying as it lies now (tapped or not) and at its size now: the
  // card it hands over to is exactly there, so nothing jumps or turns when it does.
  const home0 = land.at;
  const settle = near(land.rot, r);
  const grow = (u: number) => 1 + (land.scale - 1) * u;
  if (last.b.target.startsWith('p') || len(pos) > innerHeight * 0.45) {
    // The long way home: back off the way it came, on past the player out of the window (the top
    // when it struck upward, the bottom when it struck down), across, and back into its place from
    // that side, slowing as it arrives; it lies as it does there by the time it lands.
    const up = pos.y < 0;
    const edge = up ? -home.y - innerHeight * tune.loopOut : innerHeight - home.y + innerHeight * tune.loopOut;
    const c1 = { x: pos.x - last.dir.x * size, y: edge };
    const c2 = { x: home0.x, y: edge };
    run({ at: curve(pos, c1, c2, home0), ms: tune.loop, ease: easeInOutCubic, angle: settle, turn: 1, z: (u) => (1 + tune.lift + tune.loopLift * Math.sin(Math.PI * u) - tune.lift * u) * grow(u) });
  } else {
    // The short way: back off the way it came, bending round into its place, slowing.
    run({ at: curve(pos, add(pos, last.dir, -size * 0.8), home0), ms: tune.back, ease: easeOutCubic, angle: settle, turn: 0.8, z: (u) => (1 + tune.lift - tune.lift * u) * grow(u) });
  }
  // It touches down, and settles.
  for (let k = 1; k <= 60; k++) frames.push({ t: t + k * 7, x: home0.x, y: home0.y, r: settle, sx: land.scale, sy: land.scale, b: 1 });
  return body(frames, impacts, true);
}

/** The body on springs, over the path's frames: the lift eases toward the path's (and bounces once
 * as it lands), the card stretches with its speed and squashes while held against what it hit,
 * keeping its area, and wobbles back. */
function body(frames: Frame[], impacts: number[], lands: boolean): Frame[] {
  let z = 1;
  let zv = 0;
  let q = 0;
  let qv = 0;
  const landAt = lands ? frames[frames.length - 61].t : Infinity;
  for (let i = 1; i < frames.length; i++) {
    const f = frames[i];
    const p = frames[i - 1];
    const dt = Math.max(1, f.t - p.t);
    const speed = Math.hypot(f.x - p.x, f.y - p.y) / dt;
    const held = impacts.some((at) => f.t >= at && f.t <= at + tune.hold);
    if (lands && p.t < landAt && f.t >= landAt) zv = -0.001 * tune.bounce;
    for (let s = 0; s < dt; s += 3) {
      const h = Math.min(3, dt - s);
      [z, zv] = spring(z, zv, f.sx, (2 * Math.PI) / 320, 0.6, h);
      [q, qv] = spring(q, qv, held ? -tune.squash : Math.min(tune.stretch, speed * 0.05), (2 * Math.PI) / 160, 0.55, h);
    }
    if (f.o === undefined) {
      f.sx = z / Math.sqrt(1 + q);
      f.sy = z * Math.sqrt(1 + q);
    }
  }
  return frames;
}

/** Sparks where a blow lands: short streaks thrown back the way it came and to the sides, more for
 * a bigger blow. */
function sparks(at: P, dir: P, amount: number, dur: (ms: number) => number): void {
  const n = Math.min(24, tune.sparks + amount);
  const base = Math.atan2(-dir.y, -dir.x);
  for (let i = 0; i < n; i++) {
    const a = base + (Math.random() - 0.5) * Math.PI * 1.5;
    const len = 10 + Math.random() * 14;
    const dist = 28 + Math.random() * 46;
    const s = document.createElement('div');
    s.className = 'spark';
    Object.assign(s.style, { left: `${at.x}px`, top: `${at.y}px`, height: `${len}px`, rotate: `${(a * 180) / Math.PI + 90}deg` });
    if (i % 3 === 0) s.style.background = 'var(--danger)';
    fxLayer().appendChild(s);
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
  was: Map<string, { r: DOMRect; html: string; tapped: boolean; w?: number; h?: number }>,
  before: State,
  dur: (ms: number) => number,
  float: (at: { x: number; y: number }, text: string) => void,
): number {
  const keyOf = new Map(before.battlefield.map((o) => [o.id, String(o.key)]));
  /** When the last flight lands (ms from now): the game waits for it (game.holdFor). */
  let busy = 0;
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
        const short = (from.h ?? Math.max(from.r.width, from.r.height)) * 0.42;
        const f = Math.max(0.15, mutual ? 0.5 - short / 2 / dist : 1 - short / dist);
        const dir = { x: d.x / dist, y: d.y / dist };
        // Where the blow is felt: at the target, or where two fighting creatures meet.
        const hitAt = mutual ? { x: home.x + d.x / 2, y: home.y + d.y / 2 } : { x: t.x - dir.x * 16, y: t.y - dir.y * 16 };
        return { b, t, hitAt, lifeEl, targetEl, targetKey, at: { x: d.x * f, y: d.y * f }, dir };
      })
      .filter((x): x is NonNullable<typeof x> => !!x);
    if (!legs.length) continue;

    // Where it lands: the card's place now. The page has already moved on to the state after the
    // damage (a row re-centered, a creature gone, the attacker tapped by now): the flight ends
    // exactly where, as and as large as the card it hands over to. Its own move there (the board's
    // FLIP, lib/animate) isn't made: the flight is that move.
    let landing: Landing = { at: { x: 0, y: 0 }, rot: rot0, scale: 1 };
    if (live) {
      // Its own CSS transitions (an attacker's lift toward its target) to their end: where it will
      // be, not where it is a frame into getting there (it is hidden while it flies anyway).
      for (const a of live.getAnimations()) a.finish();
      const now = live.getBoundingClientRect();
      const tapped = live.classList.contains('tapped');
      const c = center(now);
      // Sizes from the layout boxes (upright, unscaled), not from boxes on screen (turned).
      const wasW = from.w ?? (from.tapped ? from.r.height : from.r.width);
      landing = { at: { x: c.x - home.x, y: c.y - home.y }, rot: tapped ? 90 : 0, scale: live.offsetWidth / Math.max(1, wasW) };
    }
    const frames = flight(legs, rot0, home, dies, from.h ?? Math.max(from.r.width, from.r.height), landing);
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
    busy = Math.max(busy, dur(mine[0].start + total));

    for (const leg of legs) {
      setTimeout(() => land(leg), dur(leg.b.at));
    }
  }
  return busy;

  function land(leg: { b: Blow; t: P; hitAt: P; lifeEl: HTMLElement | null; targetEl: HTMLElement | null; targetKey?: string; dir: P }) {
    const { b, t, lifeEl, targetEl, targetKey, dir } = leg;
    float(lifeEl ? { x: t.x + 40, y: t.y } : leg.hitAt, `-${b.amount}`);
    sparks(leg.hitAt, dir, b.amount, dur);
    // The table takes the hit, a little, harder for bigger blows.
    const k = Math.min(1, b.amount / 6);
    board?.animate(
      [
        { translate: '0 0' },
        { translate: `${dir.x * tune.shake * (0.6 + k)}px ${dir.y * tune.shake * (0.6 + k)}px` },
        { translate: `${-dir.x * 3}px ${-dir.y * 3}px` },
        { translate: '0 0' },
      ],
      { duration: dur(220), easing: 'ease-out', composite: 'add' },
    );
    if (targetEl) {
      targetEl.animate(
        [
          { translate: '0 0', scale: 1, filter: 'none' },
          { translate: `${dir.x * tune.recoil}px ${dir.y * tune.recoil}px`, scale: lifeEl ? 1.5 : 0.94, filter: 'brightness(2) sepia(1) hue-rotate(-40deg) saturate(4)', offset: 0.15 },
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
        d.animate([{ scale: 1, opacity: 1, filter: 'brightness(1) blur(0)' }, { scale: 1.3, opacity: 0, filter: 'brightness(2.6) blur(8px)' }], {
          duration: dur(tune.resolve),
          easing: 'cubic-bezier(.65,0,.35,1)',
        }).onfinish = () => d.remove();
      }
    }
  }
}
