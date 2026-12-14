// Floating numbers and the banner: imperative overlays (they live for an animation only).
import type { Effects } from './animate';
import type { Chance } from './types';

/** The game's motion layer (arch: web.table.floats): one box over the game, under the top layer (a dialog
 * covers it), holding everything the animations draw over the table: ghosts of cards, a blow's
 * flyer and sparks, the arrows, the banner, floating numbers, a dragged card. Their order inside
 * it is app.css's (`#fx > …`), small numbers in their own stacking context, not a contest with the
 * page's. Made on first use. */
export function fxLayer(): HTMLElement {
  let el = document.getElementById('fx');
  if (!el) {
    el = document.createElement('div');
    el.id = 'fx';
    document.body.append(el);
  }
  return el;
}

/** An attachment: the element lives in the motion layer (a Svelte element drawn over the table). */
export function inFx(el: HTMLElement | SVGElement): () => void {
  fxLayer().append(el);
  return () => el.remove();
}

export function makeFx(speed: () => number): Effects {
  const dur = (ms: number) => ms / Math.max(speed(), 0.1);
  let bannerTimer: ReturnType<typeof setTimeout> | undefined;
  const later = (ms: number, f: () => void) => (ms > 0 ? setTimeout(f, dur(ms)) : f());
  const lifeOf = (seat: number) => document.querySelector<HTMLElement>(`[data-life="${seat}"]`)?.getBoundingClientRect();
  const board = () => document.querySelector<HTMLElement>('[data-board]')?.getBoundingClientRect();
  const mid = (r: DOMRect) => ({ x: r.left + r.width / 2, y: r.top + r.height / 2 });
  return {
    chance(c: Chance, delay: number): number {
      const who = `Player ${c.player + 1}`;
      // Who goes first (103.1): a ring jumps between the players' life totals and settles on the
      // one chance picked; then the banner says what they do.
      if (c.kind === 'chooser' || c.kind === 'first') {
        const text = c.kind === 'chooser' ? `${who} chooses who plays first` : `${who} plays first`;
        if (c.kind === 'first') {
          later(delay, () => this.banner(text));
          return 1200;
        }
        const seats = [...document.querySelectorAll<HTMLElement>('[data-life]')]
          .map((el) => Number(el.dataset.life))
          .sort((a, b) => a - b);
        const at = seats.indexOf(c.player);
        if (seats.length < 2 || at < 0) {
          later(delay, () => this.banner(text));
          return 1200;
        }
        // Two rounds, slowing down, ending on the chooser. Each hop measures its life total when it
        // lands (a new game's table is still settling when this starts: rects taken now would be
        // stale), and holds until the next (a jump, not a glide).
        const total = 2600;
        const hops = seats.length * 2 + at + 1;
        const ring = document.createElement('div');
        ring.className = 'chance-ring';
        // On the next frame: the first hop comes with the table's first render, before the header
        // has taken its form (PlayerHeader reads it by script).
        const place = (seat: number) =>
          requestAnimationFrame(() => {
            const r = lifeOf(seat);
            if (!r) return;
            Object.assign(ring.style, { left: `${r.left - 8}px`, top: `${r.top - 6}px`, width: `${r.width + 16}px`, height: `${r.height + 12}px` });
            if (!ring.isConnected) fxLayer().append(ring);
          });
        for (let i = 0; i < hops; i++) later(delay + (i / hops) ** 0.6 * 0.75 * total, () => place(seats[i % seats.length]));
        later(delay + 0.75 * total, () => {
          place(c.player);
          this.banner(text);
          ring.animate([{ opacity: 1 }, { opacity: 0 }], { duration: dur(0.25 * total), easing: 'ease-in' }).onfinish = () => ring.remove();
        });
        return total;
      }
      if (c.kind !== 'die' && c.kind !== 'coin') return 0;
      // A die (706) or a coin (705): out of the player's life total to the middle of the board,
      // tumbling (the numbers flicker), landing on the result; a caption; then gone.
      const from = lifeOf(c.player);
      const to = board();
      if (!from || !to) {
        later(delay, () => this.banner(c.kind === 'die' ? `${who} rolls ${c.result}` : `${who} ${c.won ? 'wins' : 'loses'} a coin flip`));
        return 1500;
      }
      const a = mid(from);
      const b = mid(to);
      const el = document.createElement('div');
      el.className = `chance ${c.kind === 'coin' ? 'coin' : c.sides === 6 ? 'd6' : 'dn'}`;
      const face = document.createElement('b');
      const cap = document.createElement('span');
      cap.className = 'chance-cap';
      const result = c.kind === 'die' ? String(c.result) : c.won ? 'Won' : 'Lost';
      cap.textContent =
        c.kind === 'die' ? `${who} rolls ${c.result} on a d${c.sides}` : `${who} ${c.won ? 'wins' : 'loses'} the coin flip`;
      el.append(face, cap);
      Object.assign(el.style, { left: `${b.x}px`, top: `${b.y}px` });
      fxLayer().append(el);
      const fly = 750;
      const total = 2300;
      // The tumbling faces: random ones while it flies, then the result.
      const faces = c.kind === 'die' ? c.sides : 2;
      const show = (n: number) => (face.textContent = c.kind === 'die' ? String(n) : n === 1 ? 'Won' : 'Lost');
      later(delay, () => {
        show(1 + Math.floor(Math.random() * faces));
        const flicker = setInterval(() => show(1 + Math.floor(Math.random() * faces)), 70);
        setTimeout(() => {
          clearInterval(flicker);
          face.textContent = result;
        }, dur(fly));
      });
      const spin = c.kind === 'coin' ? 'rotateY' : 'rotate';
      el.animate(
        [
          { translate: `${a.x - b.x}px ${a.y - b.y}px`, transform: `${spin}(0deg) scale(0.4)`, opacity: 0 },
          { opacity: 1, offset: 0.08 },
          { translate: '0 0', transform: `${spin}(${c.kind === 'coin' ? 1440 : 760}deg) scale(1.15)`, offset: fly / total, easing: 'cubic-bezier(.2,.7,.3,1)' },
          { translate: '0 0', transform: `${spin}(${c.kind === 'coin' ? 1440 : 720}deg) scale(1)`, offset: (fly + 180) / total },
          { translate: '0 0', transform: `${spin}(${c.kind === 'coin' ? 1440 : 720}deg) scale(1)`, opacity: 1, offset: 0.88 },
          { translate: '0 -12px', transform: `${spin}(${c.kind === 'coin' ? 1440 : 720}deg) scale(0.9)`, opacity: 0 },
        ],
        { duration: dur(total), delay: dur(delay), fill: 'backwards' },
      ).onfinish = () => el.remove();
      cap.animate([{ opacity: 0 }, { opacity: 0, offset: (fly + 120) / total }, { opacity: 1, offset: (fly + 300) / total }, { opacity: 1 }], {
        duration: dur(total),
        delay: dur(delay),
        fill: 'backwards',
      });
      return total;
    },
    float(at, text, kind) {
      const f = document.createElement('div');
      f.className = `float f-${kind}`;
      f.textContent = text;
      Object.assign(f.style, { left: `${at.x}px`, top: `${at.y}px` });
      fxLayer().appendChild(f);
      f.animate(
        [
          { translate: '0 6px', opacity: 0, scale: 0.6 },
          { translate: '0 -10px', opacity: 1, scale: 1.15, offset: 0.25 },
          { translate: '0 -54px', opacity: 0, scale: 1 },
        ],
        { duration: dur(1300), easing: 'ease-out' },
      ).onfinish = () => f.remove();
    },
    banner(text) {
      const b = document.getElementById('banner');
      if (!b) return;
      b.innerHTML = '';
      const span = document.createElement('span');
      span.textContent = text;
      b.appendChild(span);
      b.style.display = 'block';
      b.getAnimations().forEach((a) => a.cancel());
      b.animate(
        [
          { opacity: 0, translate: '0 8px' },
          { opacity: 1, translate: '0 0', offset: 0.2 },
          { opacity: 1, offset: 0.8 },
          { opacity: 0, translate: '0 -8px' },
        ],
        { duration: dur(1500), easing: 'ease-in-out' },
      );
      clearTimeout(bannerTimer);
      bannerTimer = setTimeout(() => (b.style.display = 'none'), dur(1500));
    },
  };
}
