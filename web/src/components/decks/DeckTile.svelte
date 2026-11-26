<script lang="ts">
  // A deck as a tile (docs/architectures/web.md §4.2): its name, format, commander or colors, card
  // count; a link to it, and an action beside it (a preset's Copy).
  import type { Snippet } from 'svelte';
  import { resolve } from '$app/paths';
  import ManaSymbol from '#lib/kit/ManaSymbol.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { game } from '../../lib/game.svelte';
  import { sizeOf } from '../../lib/store/library.svelte';
  import type { Deck } from '../../lib/store/types';

  let { deck, action }: { deck: Deck; action?: Snippet } = $props();

  /** Its colors, from its spells (once the pool is loaded), in WUBRG order. */
  const colors = $derived.by(() => {
    const byName = new Map(game.pool.map((c) => [c.name, c]));
    const seen = new Set<string>();
    for (const [name] of deck.cards) {
      const c = byName.get(name);
      if (c && !c.land) for (const x of c.colors) seen.add(x);
    }
    return [...'WUBRG'].filter((x) => seen.has(x));
  });
  // The art of its commander, or its first creature: what it is about, at a glance.
  const face = $derived.by(() => {
    const byName = new Map(game.pool.map((c) => [c.name, c]));
    const lead = deck.commanders[0] ?? deck.cards.find(([n]) => /Creature/.test(byName.get(n)?.types ?? ''))?.[0];
    return lead ? byName.get(lead)?.img : undefined;
  });
</script>

<article class="tile">
  <a class="open" href={resolve('/decks/[id]', { id: deck.id })}>
    <span class="art" style:background-image={face ? `url("${face}")` : undefined}></span>
    <span class="text">
      <b class="name">{deck.name}</b>
      <span class="meta">
        {deck.format === 'commander' ? m.decks_commander() : m.decks_constructed()} · {m.decks_cards({ n: sizeOf(deck) })}
      </span>
      <span class="sub">
        {#if deck.commanders.length}{deck.commanders.join(' & ')}{/if}
        {#each colors as c (c)}<ManaSymbol sym={c} size="1rem" />{/each}
      </span>
    </span>
  </a>
  {#if action}<div class="action">{@render action()}</div>{/if}
</article>

<style>
  /* As wide as the grid's column (DeckGrid: auto-fill), as tall as its content. */
  .tile {
    position: relative;
    display: grid;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--surface-1);
    overflow: hidden;
  }
  .tile:hover,
  .tile:focus-within {
    border-color: var(--line-strong);
  }
  .open {
    display: grid;
    grid-template-rows: auto 1fr;
    color: inherit;
    text-decoration: none;
  }
  /* The art band: the card's art, cropped to its picture (the top of the card). */
  .art {
    aspect-ratio: 5 / 2;
    background: var(--surface-2) center 22% / 112% auto no-repeat;
  }
  .text {
    display: grid;
    gap: 2px;
    padding: var(--sp-2) var(--sp-3) var(--sp-3);
    min-inline-size: 0;
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta,
  .sub {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .sub {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px var(--sp-1);
    min-block-size: 1rem;
  }
  .action {
    position: absolute;
    inset-block-start: var(--sp-2);
    inset-inline-end: var(--sp-2);
  }
</style>
