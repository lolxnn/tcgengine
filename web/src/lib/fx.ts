// Floating numbers and the banner: imperative overlays (they live for an animation only).
import type { Effects } from './animate';

export function makeFx(speed: () => number): Effects {
  const dur = (ms: number) => ms / Math.max(speed(), 0.5);
  let bannerTimer: ReturnType<typeof setTimeout> | undefined;
  return {
    float(at, text, kind) {
      const f = document.createElement('div');
      f.className = `float f-${kind}`;
      f.textContent = text;
      Object.assign(f.style, { left: `${at.x}px`, top: `${at.y}px` });
      document.body.appendChild(f);
      f.animate(
        [
          { translate: '0 6px', opacity: 0, scale: 0.6 },
          { translate: '0 -10px', opacity: 1, scale: 1.15, offset: 0.25 },
          { translate: '0 -54px', opacity: 0, scale: 1 },
        ],
        { duration: dur(1300), easing: 'ease-out' },
      ).onfinish = () => f.remove();
    },
    banner(text, color) {
      const b = document.getElementById('banner');
      if (!b) return;
      b.innerHTML = '';
      const span = document.createElement('span');
      span.textContent = text;
      span.style.color = color;
      b.appendChild(span);
      b.style.display = 'block';
      b.getAnimations().forEach((a) => a.cancel());
      b.animate(
        [
          { opacity: 0, translate: '-80px 0', letterSpacing: '.5em' },
          { opacity: 1, translate: '0 0', letterSpacing: '.22em', offset: 0.25 },
          { opacity: 1, offset: 0.75 },
          { opacity: 0, translate: '80px 0' },
        ],
        { duration: dur(1500), easing: 'ease-in-out' },
      );
      clearTimeout(bannerTimer);
      bannerTimer = setTimeout(() => (b.style.display = 'none'), dur(1500));
    },
  };
}
