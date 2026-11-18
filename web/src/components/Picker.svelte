<script lang="ts">
  // Cards to choose among that the board doesn't show: the top of a library (Forbidden Alchemy,
  // Ponder), a graveyard (flashback, a target there), exile. Each card with what can be done
  // with it; a card with a single choice is chosen by clicking it.
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import type { Option, PickCard } from '../lib/types';

  let { cards, options }: { cards: PickCard[]; options: Option[] } = $props();
  const byCard = $derived(new Map(cards.map((c) => [c.id, options.filter((o) => o.obj === c.id)])));

  function pick(c: PickCard) {
    const opts = byCard.get(c.id) ?? [];
    if (opts.length === 1) game.respond(opts[0].i);
  }
  function enter(ev: MouseEvent, c: PickCard) {
    if (ui.touch || ui.compact) return;
    const r = (ev.currentTarget as HTMLElement).getBoundingClientRect();
    ui.zoom = { id: c.id, name: c.name, img: c.img, text: c.text, left: r.left + r.width / 2 > innerWidth / 2, top: r.top };
  }
</script>

<div class="picker" class:many={cards.length > 4}>
  {#each cards as c (c.id)}
    {@const opts = byCard.get(c.id) ?? []}
    <div class="pc">
      <button class="img" class:one={opts.length === 1} onclick={() => pick(c)} onmouseenter={(e) => enter(e, c)} onmouseleave={() => (ui.zoom = null)}
        title={opts.length === 1 ? opts[0].label : c.name}>
        {#if c.img}<img src={c.img} alt={c.name} draggable="false" />{:else}<span class="noimg"><b>{c.name}</b><br />{c.types}</span>{/if}
      </button>
      {#if opts.length > 1}
        {#each opts as o (o.i)}<button class="act" onclick={() => game.respond(o.i)}>{o.label}</button>{/each}
      {:else if opts.length === 1}
        <span class="lbl" title={opts[0].label}>{opts[0].label}</span>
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
    box-shadow: 0 0 10px rgba(244, 208, 111, 0.4);
  }
  .img.one:hover {
    transform: translateY(-2px);
    box-shadow: 0 0 16px rgba(244, 208, 111, 0.7);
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
