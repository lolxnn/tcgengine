<script lang="ts">
  // Cards to choose among that the board doesn't show: the top of a library (Forbidden Alchemy,
  // Ponder), a graveyard (flashback, a target there), exile. Each card with what can be done
  // with it; a card with a single choice is chosen by clicking it.
  import SymbolText from '#lib/kit/SymbolText.svelte';
  import { game } from '../lib/game.svelte';
  import { zoomable } from '../lib/zoom';
  import type { Option, PickCard } from '../lib/types';

  let { cards, options }: { cards: PickCard[]; options: Option[] } = $props();
  const byCard = $derived(new Map(cards.map((c) => [c.id, options.filter((o) => o.obj === c.id)])));

  function pick(c: PickCard) {
    const opts = byCard.get(c.id) ?? [];
    if (opts.length === 1) game.respond(opts[0].i);
  }
</script>

<div class="picker" class:many={cards.length > 4}>
  {#each cards as c (c.id)}
    {@const opts = byCard.get(c.id) ?? []}
    <div class="pc">
      <button class="img" class:one={opts.length === 1} onclick={() => pick(c)} use:zoomable={c}
        title={opts.length === 1 ? opts[0].label : c.name}>
        {#if c.img}<img src={c.img} alt={c.name} draggable="false" />{:else}<span class="noimg"><b>{c.name}</b><br />{c.types}</span>{/if}
      </button>
      {#if opts.length > 1}
        {#each opts as o (o.i)}<button class="act" onclick={() => game.respond(o.i)}><SymbolText text={o.label} /></button>{/each}
      {:else if opts.length === 1}
        <span class="lbl" title={opts[0].label}><SymbolText text={opts[0].label} /></span>
      {/if}
    </div>
  {/each}
</div>


<style>
  .picker {
    display: grid;
    /* Two per row in the desktop's side column, more on wider areas. */
    grid-template-columns: repeat(auto-fill, minmax(84px, 1fr));
    gap: 8px;
    max-height: 46vh;
    overflow-y: auto;
    padding: 2px;
  }
  .pc {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .img {
    padding: 0;
    border: 2px solid var(--line);
    border-radius: 8px;
    background: none;
    aspect-ratio: 63 / 88;
    overflow: hidden;
  }
  .img.one {
    border-color: var(--pick);
  }
  .img.one:hover {
    transform: translateY(-2px);
    box-shadow: 0 0 0 2px var(--pick);
  }
  .img img {
    width: 100%;
    height: 100%;
    display: block;
  }
  .noimg {
    display: block;
    padding: 6px;
    font-size: 11px;
    text-align: left;
  }
  .act {
    font-size: 11px;
    padding: 4px;
    min-height: 32px;
    text-align: left;
  }
  .lbl {
    font-size: 11px;
    color: var(--muted);
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
</style>
