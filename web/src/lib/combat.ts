// Combat damage, shown as blows: each creature that dealt combat damage (510.2) leaves the board, flies
// at what it hit (the attacked player's life total in their panel, or the creature it fought) and strikes
// it; then it goes back to its place, or crumbles if the damage killed it. The life total, the damage
// number and a dying creature's dissolve wait for the blow.
import type { State } from './types';

/** When a blow lands after it starts, the whole flight, and between creatures' blows (ms, at speed 1). */
const IMPACT = 330;
const FLIGHT = 680;
const STAGGER = 150;

export interface Blow {
  source: string;
  key: string;
  /** "pN" for a player, else an object's id. */
  target: string;
  amount: number;
  /** When it starts, its order among the creatures that strike. */
  at: number;
}

/** The blows the session reported (the state's combat damage), sources and targets found in `before`. */
export function blows(before: State, after: State): Blow[] {
  const keyOf = new Map(before.battlefield.map((o) => [o.id, String(o.key)]));
  const order: string[] = [];
  const out: Blow[] = [];
  for (const [source, target, amount] of after.hits ?? []) {
    const key = keyOf.get(source);
    if (!key || amount <= 0) continue;
    if (!order.includes(source)) order.push(source);
    out.push({ source, key, target, amount, at: order.indexOf(source) * STAGGER });
  }
  return out;
}

/** How long a player's life total waits before it changes: until the first blow at them lands. */
export function lifeDelay(s: State | null, seat: number): number {
  if (!s?.hits?.length) return 0;
  let first = -1;
  const order: string[] = [];
  for (const [source, target] of s.hits) {
    if (!order.includes(source)) order.push(source);
    if (target === `p${seat}` && first < 0) first = order.indexOf(source);
  }
  return first < 0 ? 0 : first * STAGGER + IMPACT;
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

/** Play the blows. `was`: where the cards were and how they looked before; `float`: a damage number. */
export function strike(
  root: ParentNode,
  list: Blow[],
  was: Map<string, { r: DOMRect; html: string }>,
  before: State,
  dur: (ms: number) => number,
  float: (at: { x: number; y: number }, text: string) => void,
): void {
  const keyOf = new Map(before.battlefield.map((o) => [o.id, String(o.key)]));
  const struck = new Set<string>();
  for (const b of list) {
    const from = was.get(b.key);
    if (!from) continue;
    const live = root.querySelector<HTMLElement>(`[data-board] [data-key="${b.key}"]`);
    // What it flies at: a life total, or a creature (where it is now, or where it was if it died).
    const lifeEl = b.target.startsWith('p') ? root.querySelector<HTMLElement>(`[data-life="${b.target.slice(1)}"]`) : null;
    const targetKey = keyOf.get(b.target);
    const targetEl = lifeEl ?? root.querySelector<HTMLElement>(`[data-board] [data-id="${b.target}"]`);
    const to = targetEl?.getBoundingClientRect() ?? (targetKey ? was.get(targetKey)?.r : undefined);
    if (!to) continue;
    const a = center(from.r);
    const t = center(to);
    const dx = t.x - a.x;
    const dy = t.y - a.y;
    const dist = Math.hypot(dx, dy) || 1;
    // Two creatures fighting each other meet in the middle; a blow at a player stops at the life total.
    const mutual = list.some((o) => o.source === b.target && o.target === b.source);
    const reach = mutual ? 0.5 - from.r.height / 4 / dist : 1 - (from.r.height * 0.45) / dist;
    const f = Math.max(0.1, reach);
    const sx = dx / dist;
    const sy = dy / dist;
    const lean = Math.max(-1, Math.min(1, sx)) * 10;
    const tilt = -sy * 18;

    const g = document.createElement('div');
    g.className = 'ghost flyer';
    g.innerHTML = from.html;
    g.firstElementChild?.classList.remove('act', 'pick', 'mana-only', 'last', 'draggable');
    Object.assign(g.style, { left: `${from.r.left}px`, top: `${from.r.top}px`, width: `${from.r.width}px`, height: `${from.r.height}px` });
    document.body.appendChild(g);
    if (live) live.style.visibility = 'hidden';
    const dies = !live;
    const T = (x: number, y: number, s: number, rx: number, rz: number) =>
      `translate(${x}px, ${y}px) perspective(600px) rotateX(${rx}deg) rotateZ(${rz}deg) scale(${s})`;
    const hitAt = IMPACT / FLIGHT;
    const frames: Keyframe[] = [
      // (Each leg has its own easing, so the blow lands at IMPACT, when the life total takes it.)
      { transform: T(0, 0, 1, 0, 0), offset: 0, easing: 'ease-out' },
      { transform: T(-sx * 14, -sy * 14, 1.12, -tilt * 0.6, -lean * 0.6), offset: 0.2, easing: 'cubic-bezier(.55,0,1,.5)' },
      { transform: T(dx * f, dy * f, 1.22, tilt, lean), offset: hitAt, easing: 'ease-out' },
      { transform: T(dx * (f - 0.05), dy * (f - 0.05), 1.16, tilt * 0.4, -lean * 0.5), offset: hitAt + 0.08, easing: 'cubic-bezier(.4,0,.2,1)' },
    ];
    frames.push(
      dies
        ? { transform: T(dx * (f - 0.08), dy * (f - 0.08), 1.3, 0, 0), opacity: 0, filter: 'brightness(3) blur(8px)', offset: 1 }
        : { transform: T(0, 0, 1, 0, 0), offset: 1 },
    );
    const anim = g.animate(frames, { duration: dur(FLIGHT), delay: dur(b.at), fill: 'backwards' });
    const end = () => {
      g.remove();
      if (live) live.style.visibility = '';
    };
    anim.onfinish = end;
    anim.oncancel = end;

    // The blow lands.
    setTimeout(() => {
      float({ x: t.x + (lifeEl ? 40 : 0), y: t.y }, `-${b.amount}`);
      if (targetEl) {
        targetEl.animate(
          [
            { translate: '0 0', scale: 1, filter: 'none' },
            { translate: `${sx * 10}px ${sy * 10}px`, scale: lifeEl ? 1.45 : 1.05, filter: 'brightness(2) sepia(1) hue-rotate(-40deg) saturate(4)', offset: 0.18 },
            { translate: `${-sx * 6}px ${-sy * 6}px`, offset: 0.4 },
            { translate: `${sx * 3}px ${sy * 3}px`, offset: 0.6 },
            { translate: '0 0', scale: 1, filter: 'none' },
          ],
          { duration: dur(520), composite: 'add' },
        );
        // The panel the life total is in takes the blow too.
        const panel = lifeEl?.closest<HTMLElement>('.pinfo, .bar');
        panel?.animate([{ translate: '0 0' }, { translate: `${sx * 8}px ${sy * 8}px` }, { translate: '0 0' }], { duration: dur(260), composite: 'add' });
      }
      // A creature the blow killed crumbles now.
      if (!targetEl && targetKey && !struck.has(targetKey)) {
        struck.add(targetKey);
        const dead = was.get(targetKey);
        if (dead) {
          const d = document.createElement('div');
          d.className = 'ghost';
          d.innerHTML = dead.html;
          Object.assign(d.style, { left: `${dead.r.left}px`, top: `${dead.r.top}px`, width: `${dead.r.width}px`, height: `${dead.r.height}px` });
          document.body.appendChild(d);
          d.animate([{ scale: 1, opacity: 1, filter: 'none' }, { scale: 1.2, opacity: 0, filter: 'brightness(3) blur(8px)' }], {
            duration: dur(480),
            easing: 'ease-out',
          }).onfinish = () => d.remove();
        }
      }
    }, dur(b.at + IMPACT));
  }
}
