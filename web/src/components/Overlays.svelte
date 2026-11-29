<script lang="ts">
  // The popover menu (several actions of one card, a graveyard or exile), the card preview, the
  // banner and errors.
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import { topLayer } from '#lib/kit/topLayer.ts';
  import Card from './Card.svelte';
  import CardZoom from './CardZoom.svelte';
  import { settings } from '../lib/settings.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { cardInfo } from '../lib/cardinfo';
  import { inFx } from '../lib/fx';

  let zoomEl = $state<HTMLDivElement>();

  // The menu is a popover (the top layer, light dismiss by the browser) anchored to the point it
  // was opened at; CSS places it and keeps it on screen (web.md §6.4).
  function popover(el: HTMLElement) {
    el.showPopover();
    // Closed by the browser (a click outside, Escape): this menu, if it is still the one asked for
    // (the click that dismissed it may have opened another).
    const mine = ui.menu;
    const closed = (e: Event) => (e as ToggleEvent).newState === 'closed' && ui.menu === mine && ui.closeMenu();
    el.addEventListener('toggle', closed);
    return () => el.removeEventListener('toggle', closed);
  }
  const info = $derived(ui.zoom && game.state ? cardInfo(game.state, ui.zoom.id, game.pool, game.byObj[ui.zoom.id] ?? []) : null);
  const zoomTop = $derived(ui.zoom && zoomEl ? Math.max(8, Math.min(innerHeight - zoomEl.offsetHeight - 8, ui.zoom.top - 100)) : 0);
</script>

{#if ui.menu}
  {#key ui.menu}
  <!-- The point it opens at: an empty box there is the menu's anchor. -->
  <div class="at" style:--x="{ui.menu.x}px" style:--y="{ui.menu.y}px"></div>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div
    class="menu"
    class:above={ui.menu.above}
    popover="auto"
    {@attach popover}
    style:--x="{ui.menu.x}px"
    style:--y="{ui.menu.y}px"
    onclick={(e) => e.stopPropagation()}
  >
    {#if ui.menu.title}<b>{ui.menu.title}</b>{/if}
    {#each ui.menu.options ?? [] as o (o.i)}
      <button
        onclick={() => {
          ui.closeMenu();
          game.respond(o.i);
        }}><SymbolText text={o.label} /></button
      >
    {/each}
    {#if ui.menu.cards}
      <div class="cards">
        {#each ui.menu.cards as o (o.key)}<Card {o} />{:else}<span class="hint">empty</span>{/each}
      </div>
    {/if}
  </div>
  {/key}
{/if}

{#if ui.zoom && !ui.menuAsks && !ui.declaring && !(settings.zoomCards && ui.zoom.el)}
  <div
    use:topLayer={ui.zoom.id}
    class="zoom"
    bind:this={zoomEl}
    style:--fb-left={ui.zoom.x !== undefined ? `${ui.zoom.x}px` : ui.zoom.left ? 'auto' : 'var(--sp-3)'}
    style:--fb-right={ui.zoom.x !== undefined ? 'auto' : ui.zoom.left ? 'var(--sp-3)' : 'auto'}
    style:--fb-top="{zoomTop}px"
  >
    {#if ui.zoom.img}<img src={ui.zoom.img} alt={ui.zoom.name} />{:else}<b>{ui.zoom.name}</b>{/if}
    {#if info?.length}
      <div class="info">
        {#each info as l, i (i)}<div class="il {l.k}"><SymbolText text={l.t} />{#if l.r}<span class="r">§{l.r}</span>{/if}</div>{/each}
      </div>
    {/if}
    {#if ui.zoom.text}<pre><SymbolText text={ui.zoom.text} /></pre>{/if}
  </div>
{/if}

<CardZoom />

<div id="banner" {@attach inFx}></div>

{#if game.error}
  <button use:topLayer={game.error} class="error" class:notice={game.notice} onclick={() => game.showError('')}>{game.error}</button>
{/if}

<style>
  .at {
    position: fixed;
    left: var(--x);
    top: var(--y);
    anchor-name: --menu-at;
    pointer-events: none;
  }
  /* As wide as its content, never wider than the window less a margin; the cards it lists are a
     grid of small cards that scrolls past most of the window's height. */
  .menu {
    --edge: var(--sp-2);
    flex-direction: column;
    gap: var(--sp-1);
    margin: 0;
    max-inline-size: calc(100vw - 2 * var(--edge));
    max-block-size: calc(100dvh - 2 * var(--edge));
    overflow: auto;
    padding: var(--sp-2);
    color: var(--text);
    background: var(--surface-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    box-shadow: var(--shadow-float);
    /* Without anchor positioning: at the point, moved back inside the window by its own size
       (a translate's percentages are of the menu itself). */
    position: fixed;
    inset: auto;
    left: var(--x);
    top: var(--y);
    translate: min(0px, calc(100vw - var(--x) - 100% - var(--edge))) min(0px, calc(100dvh - var(--y) - 100% - var(--edge)));
  }
  .menu:popover-open {
    display: flex;
  }
  /* With it: below the point (above for a menu that opens upward), flipped to whichever side has
     the room, by the browser. */
  @supports (position-anchor: --a) {
    .menu {
      left: auto;
      top: auto;
      translate: none;
      position-anchor: --menu-at;
      position-area: block-end span-inline-end;
      position-try-fallbacks: flip-block, flip-inline, flip-block flip-inline;
      margin: var(--sp-1);
    }
    .menu.above {
      position-area: block-start span-inline-end;
    }
  }
  .menu button {
    text-align: left;
  }
  .cards {
    --card-w: 5rem;
    display: grid;
    grid-template-columns: repeat(auto-fill, var(--card-w));
    gap: var(--sp-2);
    /* Four cards across at most, fewer when the window is narrower. */
    inline-size: min(calc(4 * var(--card-w) + 3 * var(--sp-2)), calc(100vw - 2 * var(--edge) - 2 * var(--sp-2)));
  }
  /* In the top layer (use:topLayer): over a dialog too. Anchored (lib/zoom.ts) beside the card, or
     beside the dialog it is in, on whichever side has the room, never past the window's height. */
  .zoom {
    position: fixed;
    pointer-events: none;
    inline-size: 18rem;
    max-block-size: calc(100dvh - 2 * var(--sp-2));
    overflow: hidden;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    padding: var(--sp-1);
    box-shadow: var(--shadow);
    /* Without anchor positioning: where lib/zoom.ts worked it out. */
    left: var(--fb-left);
    right: var(--fb-right);
    top: var(--fb-top);
  }
  @supports (position-anchor: --a) {
    .zoom {
      left: auto;
      right: auto;
      top: auto;
      position-anchor: --zoom-at;
      position-area: inline-end span-block-end;
      position-try-fallbacks: flip-inline, flip-block, flip-block flip-inline;
      margin: var(--sp-2);
    }
  }
  .zoom img {
    width: 100%;
    border-radius: 11px;
    display: block;
  }
  .info {
    margin: 6px 2px 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
  }
  .il {
    padding: 2px 6px;
    border-radius: 5px;
    background: var(--surface-sunken);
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
  .zoom pre {
    white-space: pre-wrap;
    margin: 6px 2px 2px;
    font: 12px/1.4 system-ui, sans-serif;
  }
  /* In the motion layer (lib/fx.ts), over the arrows. */
  :global(#banner) {
    position: fixed;
    left: 0;
    right: 0;
    top: 42%;
    z-index: 3;
    pointer-events: none;
    text-align: center;
    display: none;
    font-size: clamp(var(--fs-l), 0.75rem + 1.2vmin, var(--fs-xl));
    font-weight: 600;
  }
  :global(#banner span) {
    padding: 10px 28px;
    border-radius: 8px;
    background: var(--surface-2);
    border: 1px solid var(--line-strong);
    color: var(--text);
    box-shadow: 0 8px 24px rgb(0 0 0 / 0.5);
  }
  .error.notice {
    background: var(--surface-2);
    border-color: var(--line-strong);
    color: var(--text);
  }
  .error {
    position: fixed;
    left: 50%;
    top: 12px;
    transform: translateX(-50%);
    background: var(--danger-surface);
    border: 1px solid var(--danger);
    color: var(--text);
    padding: 8px 14px;
    border-radius: 8px;
    max-width: 80vw;
  }
</style>
