// Any element that shows a card: `use:zoomable={card}` gives it the large preview (CardZoom.svelte,
// or the side preview when that's off): under the mouse, after a short rest; under a finger, held
// down (a long press), leaning toward the finger as it moves over the card, until the finger lifts.
// A tap is still a tap (the card sheet, or the action): the press becomes a preview only if the
// finger stays put for HOLD ms, and then the tap that would follow is swallowed.
// The kit's cards get it by themselves (kit/preview.ts; the root layout provides it).
import { ui } from './ui.svelte';

export interface ZoomCard {
  /** The object's id on the board (what's known about it is listed under it), or any other name for it. */
  id: string;
  name: string | null;
  img: string;
  text: string;
}

/** The preview's width (CardPreview.svelte's `.zoom`: 18rem) and its margin, for the fallback. */
const PREVIEW = 18 * 16 + 2 * 8;
/** How long a finger rests on a card before it shows (ms), and how far it may drift meanwhile (px). */
const HOLD = 380;
const DRIFT = 9;

/** Where the side preview goes: beside the dialog the card is in where there's room, else beside the card;
 * on the board, over the opposite column. */
function side(el: HTMLElement): { left: boolean; top: number; x?: number } {
  const r = el.getBoundingClientRect();
  const box = el.closest('.box')?.getBoundingClientRect();
  if (!box) return { left: r.left + r.width / 2 > innerWidth / 2, top: r.top };
  let x = Math.max(8, r.left - PREVIEW - 10);
  if (innerWidth - box.right >= PREVIEW + 12) x = box.right + 10;
  else if (box.left >= PREVIEW + 12) x = box.left - PREVIEW - 10;
  else if (r.right + PREVIEW + 12 <= innerWidth) x = r.right + 10;
  return { left: false, top: r.top, x };
}

/** What the side preview is anchored to (arch: web.table.floats): the dialog the card is in, so the preview
 * sits beside the dialog rather than over it, else the card itself. CSS places it and flips it to
 * the side with room (CardPreview.svelte); `side()` is the fallback where anchor positioning isn't. */
let anchored: HTMLElement | null = null;
function anchor(el: HTMLElement | null): void {
  anchored?.style.removeProperty('anchor-name');
  anchored = el;
  el?.style.setProperty('anchor-name', '--zoom-at');
}

/** A long press under way: the preview it opened swallows the click that follows the lift. */
let swallow = false;
if (typeof window !== 'undefined')
  window.addEventListener(
    'click',
    (e) => {
      if (!swallow) return;
      swallow = false;
      e.stopPropagation();
      e.preventDefault();
    },
    { capture: true },
  );

export function zoomable(el: HTMLElement, card: ZoomCard | null) {
  let c = card;
  function show(held: boolean): void {
    if (!c?.name) return;
    anchor(el.closest<HTMLElement>('dialog, .menu') ?? el);
    ui.zoom = { id: c.id, name: c.name, img: c.img, text: c.text, ...side(el), el, held };
  }
  function enter(): void {
    if (ui.touch || ui.compact || ui.dragging) return;
    show(false);
  }
  function leave(): void {
    if (ui.zoom?.el !== el || ui.zoom.held) return;
    ui.zoom = null;
    anchor(null);
  }
  // A finger: shown after it rests on the card; it leans with the finger (CardZoom follows the
  // pointer); gone when it lifts. While it's shown, the page doesn't scroll under the finger.
  function down(ev: PointerEvent): void {
    if (ev.pointerType === 'mouse' || !ev.isPrimary || !c?.name || ui.dragging) return;
    const x0 = ev.clientX;
    const y0 = ev.clientY;
    const off = new AbortController();
    const opts = { signal: off.signal };
    const end = () => {
      off.abort();
      clearTimeout(timer);
      if (ui.zoom?.el === el && ui.zoom.held) {
        ui.zoom = null;
        anchor(null);
      }
    };
    const timer = setTimeout(() => {
      if (!el.isConnected || ui.dragging) return end();
      swallow = true;
      show(true);
      // No scrolling (nor the browser's own menu) while the finger holds the preview.
      addEventListener('touchmove', (t) => t.preventDefault(), { passive: false, signal: off.signal });
    }, HOLD);
    addEventListener(
      'pointermove',
      (m) => {
        if (m.pointerId !== ev.pointerId || ui.zoom?.held) return;
        if (Math.hypot(m.clientX - x0, m.clientY - y0) > DRIFT) end();
      },
      opts,
    );
    // The lift: the click it makes (if any) comes right after, and is swallowed; none comes after a
    // cancelled one, so the flag doesn't outlive it.
    addEventListener('pointerup', (u) => u.pointerId === ev.pointerId && (end(), setTimeout(() => (swallow = false), 400)), opts);
    addEventListener('pointercancel', (u) => u.pointerId === ev.pointerId && ((swallow = false), end()), opts);
  }
  // A long press is the preview, not the browser's menu (nor, any more, the engine's inspector).
  function menu(ev: Event): void {
    if (ui.touch || (ev as PointerEvent).pointerType === 'touch') ev.preventDefault();
  }
  el.addEventListener('mouseenter', enter);
  el.addEventListener('mouseleave', leave);
  el.addEventListener('pointerdown', down);
  el.addEventListener('contextmenu', menu);
  return {
    update(next: ZoomCard | null): void {
      const other = next?.id !== c?.id || next?.name !== c?.name;
      c = next;
      // Another card in the same place, under the cursor.
      if (other && ui.zoom?.el === el && !ui.zoom.held) {
        leave();
        enter();
      }
    },
    destroy(): void {
      if (ui.zoom?.el === el) {
        ui.zoom = null;
        anchor(null);
      }
      el.removeEventListener('mouseenter', enter);
      el.removeEventListener('mouseleave', leave);
      el.removeEventListener('pointerdown', down);
      el.removeEventListener('contextmenu', menu);
    },
  };
}
