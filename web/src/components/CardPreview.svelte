<script lang="ts">
  // The large preview of the card under the pointer or the finger (lib/zoom.ts sets `ui.zoom`), on
  // every page: CardZoom over the card itself, or, with that setting off, a pane beside it (or beside
  // the dialog it is in) with what the game knows of it (targets, changes, why it can't be played)
  // and its rules text. The app's root mounts it the first time a card asks for it.
  import CardImage from '#lib/kit/CardImage.svelte';
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import { topLayer } from '#lib/kit/topLayer.ts';
  import CardZoom from './CardZoom.svelte';
  import { cardInfo } from '../lib/cardinfo';
  import { game } from '../lib/game.svelte';
  import { settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';

  let zoomEl = $state<HTMLDivElement>();
  const info = $derived(ui.zoom && game.state ? cardInfo(game.state, ui.zoom.id, game.pool, game.byObj[ui.zoom.id] ?? []) : null);
  const zoomTop = $derived(ui.zoom && zoomEl ? Math.max(8, Math.min(innerHeight - zoomEl.offsetHeight - 8, ui.zoom.top - 100)) : 0);
</script>

{#if ui.zoom && !ui.menuAsks && !ui.declaring && !(settings.zoomCards && ui.zoom.el)}
  <div
    use:topLayer={ui.zoom.id}
    class="zoom"
    bind:this={zoomEl}
    style:--fb-left={ui.zoom.x !== undefined ? `${ui.zoom.x}px` : ui.zoom.left ? 'auto' : 'var(--sp-3)'}
    style:--fb-right={ui.zoom.x !== undefined ? 'auto' : ui.zoom.left ? 'var(--sp-3)' : 'auto'}
    style:--fb-top="{zoomTop}px"
  >
    <CardImage img={ui.zoom.img} name={ui.zoom.name ?? ''} text={ui.zoom.text} preview={false} />
    {#if info?.length}
      <div class="info">
        {#each info as l, i (i)}<div class="il {l.k}"><SymbolText text={l.t} />{#if l.r}<span class="r">§{l.r}</span>{/if}</div>{/each}
      </div>
    {/if}
    {#if ui.zoom.text}<pre><SymbolText text={ui.zoom.text} /></pre>{/if}
  </div>
{/if}

<CardZoom />

<style>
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
</style>
