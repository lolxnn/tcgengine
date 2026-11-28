// Dragging a card from a hand or the command zone onto the board to play or cast it. The rules are
// the session's: a card can be dragged only while it has a play or cast option, and dropping it
// sends that option, as a click does. The card follows the pointer on a spring and leans in 3D into
// its movement (the tilt is itself a spring, so it overshoots a little when the card stops).
import { clearDropped, setDropped } from './flight';
import { fxLayer } from './fx';
import { game } from './game.svelte';
import { reducedMotion, settings } from './settings.svelte';
import { ui } from './ui.svelte';
import type { Obj, Option } from './types';

/** How it feels. */
const FEEL = {
  /** Pixels before a press becomes a drag. */
  start: { mouse: 6, touch: 9 },
  /** The lifted card's size against its size in the hand. */
  lift: 1.3,
  /** How fast it catches up with the pointer (1/s). */
  follow: 24,
  /** Degrees of tilt per pixel/s, and the most. */
  tilt: 0.02,
  maxTilt: 24,
  /** How much it swings in the plane of the screen against the tilt. */
  swing: 0.35,
  /** The tilt's spring. */
  stiffness: 190,
  damping: 15,
  /** A finger covers the card: it's held above it (px). */
  aboveFinger: 64,
};

const DRAGGABLE = ['play', 'cast', 'activate'];

/** What dropping the card on the board can do now. */
export function dropOptions(o: Obj): Option[] {
  if (game.history || game.locked) return [];
  return (game.byObj[o.id] ?? []).filter((x) => DRAGGABLE.includes(x.cat));
}

let active = false;

/** A press on a card in a hand or the command zone: it becomes a drag when it moves enough. */
export function press(ev: PointerEvent, o: Obj): void {
  if (active || ev.button !== 0 || !ev.isPrimary || !dropOptions(o).length) return;
  const el = ev.currentTarget as HTMLElement;
  const touch = ev.pointerType !== 'mouse';
  const x0 = ev.clientX;
  const y0 = ev.clientY;
  const off = new AbortController();
  const opts = { signal: off.signal };

  addEventListener(
    'pointermove',
    (m) => {
      if (m.pointerId !== ev.pointerId) return;
      // Held long enough to show the card (lib/zoom.ts): the finger moves the preview's lean, not
      // the card.
      if (ui.zoom?.held) return off.abort();
      const dx = m.clientX - x0;
      const dy = m.clientY - y0;
      if (Math.hypot(dx, dy) < (touch ? FEEL.start.touch : FEEL.start.mouse)) return;
      off.abort();
      // A finger along the hand scrolls; toward the board drags.
      if (touch && Math.abs(dx) > Math.abs(dy)) return;
      if (el.isConnected && dropOptions(o).length) drag(el, o, m, x0, y0, touch);
    },
    opts,
  );
  // The press isn't the start of a text or image selection.
  addEventListener('selectstart', (s) => s.preventDefault(), opts);
  addEventListener('pointerup', () => off.abort(), opts);
  addEventListener('pointercancel', () => off.abort(), opts);
}

function inBoard(x: number, y: number): boolean {
  const hit = (e: Element) => {
    const r = e.getBoundingClientRect();
    return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom;
  };
  const board = document.getElementById('board');
  return !!board && hit(board) && ![...document.querySelectorAll('.handstrip')].some(hit);
}

function drag(el: HTMLElement, o: Obj, first: PointerEvent, x0: number, y0: number, touch: boolean): void {
  active = true;
  const motion = settings.animations && !reducedMotion;
  const w = el.offsetWidth;
  const h = el.offsetHeight;
  const box = el.getBoundingClientRect();

  // The floating copy; the card's own place stays, empty.
  const layer = document.createElement('div');
  layer.className = 'dragged';
  Object.assign(layer.style, { width: `${w}px`, height: `${h}px` });
  layer.append(el.cloneNode(true));
  const glare = document.createElement('div');
  glare.className = 'glare';
  layer.append(glare);
  fxLayer().append(layer);
  el.style.visibility = 'hidden';
  document.body.classList.add('dragging');
  const board = document.getElementById('board');
  board?.setAttribute('data-drop', 'ready');
  ui.dragging = true;
  getSelection()?.removeAllRanges();
  ui.zoom = null;
  ui.closeMenu();
  if (ui.sheet === 'card') ui.openSheet(null);

  // The card's center, where it's wanted, and how the pointer holds it.
  let x = box.left + box.width / 2;
  let y = box.top + box.height / 2;
  let px = first.clientX;
  let py = first.clientY;
  const hold = { x: x0 - x, y: y0 - y };
  let rx = 0;
  let ry = 0;
  let rz = parseFloat(getComputedStyle(el.parentElement ?? el).rotate) || 0;
  let vrx = 0;
  let vry = 0;
  let vrz = 0;
  let scale = 1;
  let grip = 1;
  let over = false;
  let done = false;
  let last = performance.now();
  let raf = 0;

  function draw(): void {
    layer.style.transform = `translate3d(${x - w / 2}px, ${y - h / 2}px, 0) perspective(700px) rotateX(${rx}deg) rotateY(${ry}deg) rotateZ(${rz}deg) scale(${scale})`;
    // The light stays where it is as the card turns; the shadow falls away from the lean.
    glare.style.backgroundPosition = `${50 + ry * 2.2}% ${50 - rx * 2.2}%`;
    glare.style.opacity = motion ? `${Math.min(0.75, 0.12 + (Math.abs(rx) + Math.abs(ry)) / 40)}` : '0';
    layer.style.filter = `drop-shadow(${-ry * 0.8}px ${16 + rx * 0.6}px 16px rgba(0, 0, 0, 0.6))`;
  }

  function frame(now: number): void {
    if (done) return;
    raf = requestAnimationFrame(frame);
    // The game moved on without it (online): let go.
    if (!el.isConnected || !dropOptions(o).length) return cancel();
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now;
    if (dt <= 0) return;
    const k = motion ? 1 - Math.exp(-FEEL.follow * dt) : 1;
    // Held where it was grabbed at first, then nearer its middle.
    grip += (0.25 - grip) * (1 - Math.exp(-6 * dt));
    scale += (FEEL.lift - scale) * (motion ? 1 - Math.exp(-14 * dt) : 1);
    const tx = px - hold.x * grip * scale;
    const ty = py - hold.y * grip * scale - (touch ? FEEL.aboveFinger * (1 - grip) : 0);
    const nx = x + (tx - x) * k;
    const ny = y + (ty - y) * k;
    const vx = (nx - x) / dt;
    const vy = (ny - y) / dt;
    x = nx;
    y = ny;
    if (motion) {
      const clamp = (v: number) => Math.max(-FEEL.maxTilt, Math.min(FEEL.maxTilt, v));
      const want = { rx: clamp(-vy * FEEL.tilt), ry: clamp(vx * FEEL.tilt), rz: clamp(vx * FEEL.tilt) * FEEL.swing };
      // Small steps keep the spring stable on a slow frame.
      const n = Math.ceil(dt / 0.008);
      const s = dt / n;
      for (let i = 0; i < n; i++) {
        vrx += (FEEL.stiffness * (want.rx - rx) - FEEL.damping * vrx) * s;
        vry += (FEEL.stiffness * (want.ry - ry) - FEEL.damping * vry) * s;
        vrz += (FEEL.stiffness * (want.rz - rz) - FEEL.damping * vrz) * s;
        rx += vrx * s;
        ry += vry * s;
        rz += vrz * s;
      }
    } else rz = 0;
    draw();
  }

  function move(m: PointerEvent): void {
    if (m.pointerId !== first.pointerId) return;
    m.preventDefault();
    px = m.clientX;
    py = m.clientY;
    over = inBoard(px, py);
    board?.setAttribute('data-drop', over ? 'over' : 'ready');
    layer.classList.toggle('over', over);
  }

  const off = new AbortController();
  function end(): void {
    done = true;
    active = false;
    cancelAnimationFrame(raf);
    off.abort();
    document.body.classList.remove('dragging');
    board?.removeAttribute('data-drop');
    ui.dragging = false;
  }

  /** Back to its place in the hand. */
  function cancel(): void {
    if (done) return;
    end();
    const show = () => {
      layer.remove();
      el.style.visibility = '';
    };
    if (!el.isConnected || !motion) return show();
    const r = el.getBoundingClientRect();
    const rot = parseFloat(getComputedStyle(el.parentElement ?? el).rotate) || 0;
    const to = `translate3d(${r.left + r.width / 2 - w / 2}px, ${r.top + r.height / 2 - h / 2}px, 0) perspective(700px) rotateX(0deg) rotateY(0deg) rotateZ(${rot}deg) scale(1)`;
    const a = layer.animate([{ transform: layer.style.transform }, { transform: to }], { duration: 260, easing: 'cubic-bezier(.2,1.25,.4,1)', fill: 'forwards' });
    a.onfinish = show;
    a.oncancel = show;
  }

  function drop(u: PointerEvent): void {
    if (u.pointerId !== first.pointerId || done) return;
    // The click a release makes isn't the card's.
    const eat = (c: Event) => {
      c.stopPropagation();
      c.preventDefault();
    };
    addEventListener('click', eat, { capture: true, once: true });
    setTimeout(() => removeEventListener('click', eat, { capture: true }), 0);

    const options = dropOptions(o);
    if (!inBoard(u.clientX, u.clientY) || !options.length || !el.isConnected) return cancel();
    if (options.length > 1) {
      // Several ways to play it: the same menu as a click (phones: the card's sheet).
      cancel();
      if (ui.touch || ui.compact) ui.openSheet('card', o.id);
      else {
        const at = { x: u.clientX, y: u.clientY, options };
        // After the release's own events, which close menus.
        setTimeout(() => (ui.menu = at), 0);
      }
      return;
    }
    end();
    // The flight starts from here, at this size (animate.ts).
    const W = w * scale;
    const H = h * scale;
    setDropped(String(o.key), new DOMRect(x - W / 2, y - H / 2, W, H));
    el.style.visibility = '';
    game.respond(options[0].i);
    requestAnimationFrame(() => {
      layer.remove();
      clearDropped();
    });
  }

  addEventListener('pointermove', move, { signal: off.signal, passive: false });
  addEventListener('pointerup', drop, { signal: off.signal });
  addEventListener('pointercancel', (c) => c.pointerId === first.pointerId && cancel(), { signal: off.signal });
  addEventListener('selectstart', (s) => s.preventDefault(), { signal: off.signal });
  addEventListener('blur', cancel, { signal: off.signal });
  addEventListener(
    'keydown',
    (k) => {
      if (k.key !== 'Escape') return;
      k.stopPropagation();
      k.preventDefault();
      cancel();
    },
    { signal: off.signal, capture: true },
  );
  move(first);
  draw();
  raf = requestAnimationFrame(frame);
}
