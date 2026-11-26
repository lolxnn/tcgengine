// Floating numbers and the banner: imperative overlays (they live for an animation only).
import type { Effects } from './animate';

/** The game's motion layer (web.md §6.4): one box over the game, under the top layer (a dialog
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
  return {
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
