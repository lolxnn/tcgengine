<script lang="ts">
  // The card under the cursor, large, rising out of its place and leaning toward the cursor (the
  // effect of simeydotme's hover-tilt). The zoomed copy takes no pointer events: where the cursor is
  // over the card's own place on the board decides what's zoomed and how it leans, so the copy can't
  // keep itself open or hide its neighbors from the cursor.
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import { untrack } from 'svelte';
  import { Spring } from 'svelte/motion';
  import { topLayer } from '#lib/kit/topLayer.ts';
  import { cardInfo } from '../lib/cardinfo';
  import { game } from '../lib/game.svelte';
  import { reducedMotion, settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';

  /** ms before the first card opens, and after leaving one during which the next opens at once. */
  const DELAY = 180;
  const GRACE = 160;
  /** The most it leans, in degrees. */
  const LEAN = 13;
  const GAP = 14;
  const EDGE = 8;

  type Shown = NonNullable<typeof ui.zoom> & { el: HTMLElement };
  const motion = $derived(settings.animations && !reducedMotion);
  // Not while a menu of answers is open, nor while a creature is chosen to attack or block: the
  // zoom would cover the answers, or the creatures and the arrow between them.
  const wanted = $derived(settings.zoomCards && ui.zoom?.el && !ui.dragging && !ui.menuAsks && !ui.declaring ? (ui.zoom as Shown) : null);

  let shown = $state.raw<Shown | null>(null);
  let from = $state.raw<DOMRect>(new DOMRect());
  let ih = $state(800);
  let iw = $state(1200);
  let infoH = $state(0);
  const at = new Spring({ x: 0, y: 0 }, { stiffness: 0.22, damping: 0.8 });
  const open = new Spring(0, { stiffness: 0.2, damping: 0.72 });
  const pointer = new Spring({ x: 0.5, y: 0.5 }, { stiffness: 0.14, damping: 0.55 });

  /** The dialog (or a zone's card menu) the card is in, if any: the zoom goes beside it, never over its buttons. */
  let box = $state.raw<DOMRect | null>(null);
  /** Beside a dialog: the wider side's room (a smaller zoom there beats one over the dialog). */
  const side = $derived(box ? Math.max(box.left, iw - box.right) - GAP - EDGE : Infinity);
  const h = $derived(Math.min(560, ih * 0.5, side >= 150 ? (side * 88) / 63 : Infinity));
  const w = $derived((h * 63) / 88);
  const info = $derived(shown && game.state ? cardInfo(game.state, shown.id, game.pool, game.byObj[shown.id] ?? []) : []);

  // Beside the card's own place, never over it: above, below, or to a side, where it fits. A card
  // in a dialog: beside the dialog, where there is room (else as any card).
  const place = $derived.by(() => {
    const total = h + (infoH ? infoH + 6 : 0);
    const cx = Math.max(EDGE + w / 2, Math.min(iw - EDGE - w / 2, from.left + from.width / 2));
    const clampY = (y: number) => Math.max(EDGE, Math.min(ih - EDGE - total, y));
    if (box) {
      const y = clampY(from.top + from.height / 2 - total / 2);
      if (box.right + GAP + w + EDGE <= iw) return { x: box.right + GAP + w / 2, y };
      if (box.left - GAP - w - EDGE >= 0) return { x: box.left - GAP - w / 2, y };
    }
    if (from.top - GAP - total >= EDGE) return { x: cx, y: from.top - GAP - total };
    if (from.bottom + GAP + total <= ih - EDGE) return { x: cx, y: from.bottom + GAP };
    const right = from.right + GAP + w / 2;
    const y = clampY(from.top + from.height / 2 - total / 2);
    return right + w / 2 <= iw - EDGE ? { x: right, y } : { x: Math.max(EDGE + w / 2, from.left - GAP - w / 2), y };
  });

  // While it's on, a hovered card stays put (app.css): its own place is what the cursor is over.
  $effect(() => {
    document.body.classList.toggle('zoomcards', settings.zoomCards && !ui.compact && !ui.touch);
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  $effect(() => {
    const z = wanted;
    untrack(() => {
      clearTimeout(timer);
      if (!z) {
        if (!shown) return;
        void open.set(0, { instant: !motion });
        timer = setTimeout(() => (shown = null), motion ? GRACE : 0);
        return;
      }
      const first = !shown;
      const show = () => {
        // (It may have left the board meanwhile.)
        if (!z.el.isConnected) return;
        from = z.el.getBoundingClientRect();
        box = z.el.closest('dialog, .menu')?.getBoundingClientRect() ?? null;
        shown = z;
        void open.set(1, { instant: !motion });
        follow(lastX, lastY, first);
      };
      // (Held by a finger: it rested on the card already.)
      if (first && !z.held) timer = setTimeout(show, DELAY);
      else show();
    });
  });
  // To where it belongs: at once when it opens, gliding from card to card.
  let placed = false;
  $effect(() => {
    const p = place;
    if (!shown) {
      placed = false;
      return;
    }
    void at.set(p, { instant: !placed || !motion });
    placed = true;
  });
  // The board changed under a still cursor: the card may be gone, or elsewhere.
  $effect(() => {
    void game.state;
    const z = untrack(() => shown);
    if (z) requestAnimationFrame(() => check(z));
  });

  function check(z: Shown): void {
    if (shown !== z) return;
    if (!z.el.isConnected || (!z.held && !z.el.matches(':hover'))) {
      if (ui.zoom?.el === z.el) ui.zoom = null;
    } else from = z.el.getBoundingClientRect();
  }

  let lastX = 0;
  let lastY = 0;
  /** The cursor's place over the board's card, 0..1, is what it leans toward. */
  function follow(x: number, y: number, instant = false): void {
    if (!shown) return;
    const r = shown.el.getBoundingClientRect();
    const unit = (v: number) => Math.max(0, Math.min(1, v));
    void pointer.set({ x: unit((x - r.left) / r.width), y: unit((y - r.top) / r.height) }, { instant });
  }
  function move(e: PointerEvent): void {
    lastX = e.clientX;
    lastY = e.clientY;
    if (!shown) return;
    if (shown.el.isConnected) follow(lastX, lastY);
    else check(shown);
  }

  const o = $derived(Math.max(0, open.current));
  const start = $derived({ x: from.left + from.width / 2, y: from.top + from.height / 2, s: Math.min(from.width, from.height) / w });
  const shift = $derived({ x: (start.x - at.current.x) * (1 - o), y: (start.y - at.current.y - h / 2) * (1 - o) });
  const lean = $derived(motion ? { x: (pointer.current.y * 2 - 1) * LEAN * o, y: (1 - pointer.current.x * 2) * LEAN * o } : { x: 0, y: 0 });
</script>

<svelte:window bind:innerWidth={iw} bind:innerHeight={ih} onpointermove={move} onblur={() => (ui.zoom = null)} />

{#if shown}
  <div class="cardzoom" use:topLayer={shown.id} style:left="{at.current.x - w / 2}px" style:top="{at.current.y}px" style:width="{w}px" style:opacity={Math.min(1, o * 2)}>
    <div
      class="face"
      style:height="{h}px"
      style:transform="translate({shift.x}px, {shift.y}px) scale({start.s + (1 - start.s) * o}) perspective(900px) rotateX({lean.x}deg) rotateY({lean.y}deg)"
      style:--gx="{pointer.current.x * 100}%"
      style:--gy="{pointer.current.y * 100}%"
      style:--sx="{lean.y * 1.4}px"
      style:--sy="{18 - lean.x * 1.2}px"
    >
      {#if shown.img}<img src={shown.img} alt={shown.name} />{:else}<div class="text"><b>{shown.name}</b><pre><SymbolText text={shown.text} /></pre></div>{/if}
      {#if motion}<div class="glare"></div>{/if}
    </div>
    {#if info.length}
      <div class="info" bind:offsetHeight={infoH}>
        {#each info as l, i (i)}<div class="il {l.k}"><SymbolText text={l.t} />{#if l.r}<span class="r">§{l.r}</span>{/if}</div>{/each}
      </div>
    {/if}
  </div>
{/if}

<style>
  .cardzoom {
    position: fixed;
    /* In the top layer (use:topLayer), over any dialog, and never in the cursor's way. */
    pointer-events: none;
  }
  .face {
    position: relative;
    border-radius: 4.6% / 3.3%;
    will-change: transform;
    filter: drop-shadow(var(--sx) var(--sy) 18px rgba(0, 0, 0, 0.65));
  }
  img,
  .text {
    width: 100%;
    height: 100%;
    border-radius: inherit;
    display: block;
  }
  .text {
    box-sizing: border-box;
    padding: 14px;
    background: var(--surface-2);
    border: 1px solid var(--line);
    overflow: hidden;
  }
  .text pre {
    white-space: pre-wrap;
    font: 13px/1.4 system-ui, sans-serif;
  }
  /* No holographic sheen: flat (the card leans, its art stays as printed). */
  .glare {
    display: none;
  }
  .info {
    margin-top: 6px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
  }
  .il {
    padding: 3px 8px;
    border-radius: 6px;
    background: rgba(13, 18, 17, 0.95);
    border: 1px solid var(--line);
  }
  .il.tgt {
    color: var(--pick);
  }
  .il.mod {
    color: #8ec5ff;
  }
  .il.why {
    color: #ffb4a8;
    background: #2a1512;
  }
  .il.wait {
    color: var(--muted);
  }
  .r {
    font: 10px ui-monospace, monospace;
    color: #9d8ad8;
    margin-left: 6px;
  }
</style>
