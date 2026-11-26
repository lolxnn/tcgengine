// Any element that shows a card: `use:zoomable={card}` gives it the hover zoom (CardZoom.svelte, or
// the side preview when that's off). Phones and touch screens have the card sheet instead.
import { ui } from './ui.svelte';

export interface ZoomCard {
  /** The object's id on the board (what's known about it is listed under it), or any other name for it. */
  id: string;
  name: string | null;
  img: string;
  text: string;
}

/** The preview's width (Overlays.svelte's `.zoom`: 18rem) and its margin, for the fallback. */
const PREVIEW = 18 * 16 + 2 * 8;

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

/** What the side preview is anchored to (web.md §6.4): the dialog the card is in, so the preview
 * sits beside the dialog rather than over it, else the card itself. CSS places it and flips it to
 * the side with room (Overlays.svelte); `side()` is the fallback where anchor positioning isn't. */
let anchored: HTMLElement | null = null;
function anchor(el: HTMLElement | null): void {
  anchored?.style.removeProperty('anchor-name');
  anchored = el;
  el?.style.setProperty('anchor-name', '--zoom-at');
}

export function zoomable(el: HTMLElement, card: ZoomCard | null) {
  let c = card;
  function enter(): void {
    if (!c?.name || ui.touch || ui.compact || ui.dragging) return;
    anchor(el.closest('dialog') ?? el);
    ui.zoom = { id: c.id, name: c.name, img: c.img, text: c.text, ...side(el), el };
  }
  function leave(): void {
    if (ui.zoom?.el !== el) return;
    ui.zoom = null;
    anchor(null);
  }
  el.addEventListener('mouseenter', enter);
  el.addEventListener('mouseleave', leave);
  return {
    update(next: ZoomCard | null): void {
      const other = next?.id !== c?.id || next?.name !== c?.name;
      c = next;
      // Another card in the same place, under the cursor.
      if (other && ui.zoom?.el === el) {
        leave();
        enter();
      }
    },
    destroy(): void {
      leave();
      el.removeEventListener('mouseenter', enter);
      el.removeEventListener('mouseleave', leave);
    },
  };
}
