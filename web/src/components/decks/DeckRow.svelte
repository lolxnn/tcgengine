<script lang="ts">
  // A deck as a row of the library (docs/architectures/web.md §4.2): the art that stands for it, its
  // name, format and colors, its size, when it was edited; the whole row opens it; its actions
  // (`items`, the ⋯ menu) or one button (`action`) at the end don't. On a phone the facts go under
  // the name.
  import type { Snippet } from 'svelte';
  import { resolve } from '$app/paths';
  import CardImage from '#lib/kit/CardImage.svelte';
  import ManaSymbol from '#lib/kit/ManaSymbol.svelte';
  import Menu, { type MenuItem } from '#lib/kit/Menu.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { deckColors, deckFace } from '../../lib/deckview';
  import { sizeOf } from '../../lib/store/library.svelte';
  import type { Deck } from '../../lib/store/types';
  import type { PoolCard } from '../../lib/types';

  let { deck, byName, items = [], action }: { deck: Deck; byName: Map<string, PoolCard>; items?: MenuItem[]; action?: Snippet } = $props();

  const face = $derived(deckFace(deck, byName));
  const colors = $derived(deckColors(deck, byName));
  const edited = $derived(
    deck.updated ? new Date(deck.updated).toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: new Date(deck.updated).getFullYear() === new Date().getFullYear() ? undefined : 'numeric' }) : '',
  );
</script>

<li class="row">
  <a class="open" href={resolve('/decks/[id]', { id: deck.id })}>
    <span class="art">{#if face}<CardImage img={face.img} name={face.name} preview={false} />{/if}</span>
    <span class="name">
      <b>{deck.name}</b>
      {#if deck.commanders.length > 1 || (deck.commanders[0] && deck.commanders[0] !== deck.name)}<small>{deck.commanders.join(' & ')}</small>{/if}
    </span>
    <span class="format">
      {deck.format === 'commander' ? m.decks_commander() : m.decks_constructed()}
      <span class="pips">{#each colors as c (c)}<ManaSymbol sym={c} size="0.95rem" />{/each}</span>
    </span>
    <span class="size">{sizeOf(deck)}</span>
    <span class="date">{edited}</span>
  </a>
  <span class="end">
    {#if action}{@render action()}{:else if items.length}<Menu label="Actions for {deck.name}" icon {items} />{/if}
  </span>
</li>

<style>
  /* One grid for every row of the list (the header row shares it: DecksPage), so columns line up. */
  .row {
    display: grid;
    grid-template-columns: subgrid;
    grid-column: 1 / -1;
    align-items: center;
    border-radius: var(--radius-m);
  }
  .row:hover {
    background: var(--surface-1);
  }
  .open {
    display: grid;
    grid-template-columns: subgrid;
    grid-column: 1 / -2;
    align-items: center;
    padding-block: var(--sp-2);
    color: inherit;
    text-decoration: none;
  }
  .open:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
    border-radius: var(--radius-m);
  }
  /* The art: the picture of the card (its top), as a landscape thumbnail. */
  .art {
    inline-size: 5rem;
    aspect-ratio: 4 / 3;
    margin-inline-start: var(--sp-2);
    border-radius: var(--radius-s);
    background: var(--surface-2);
    overflow: hidden;
  }
  .art :global(.cardimg) {
    translate: 0 -11%;
    scale: 1.18;
  }
  .name {
    display: grid;
    min-inline-size: 0;
  }
  .name :is(b, small) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name b {
    font-size: var(--fs-l);
  }
  .name small,
  .date,
  .size {
    color: var(--text-muted);
  }
  .format {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-2);
  }
  .pips {
    display: inline-flex;
    gap: 2px;
  }
  .size,
  .date {
    text-align: end;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
  }
  .end {
    display: grid;
    justify-items: end;
    padding-inline-end: var(--sp-2);
  }
  /* A phone: the art, the name with its facts under it, the menu. */
  @container decks (inline-size < 36rem) {
    .open {
      grid-template-columns: auto minmax(0, 1fr);
      grid-template-areas: 'art name' 'art facts';
      column-gap: var(--sp-3);
    }
    .art {
      grid-area: art;
      inline-size: 4rem;
    }
    .name {
      grid-area: name;
    }
    .format {
      grid-area: facts;
      color: var(--text-muted);
      font-size: var(--fs-s);
    }
    .size,
    .date {
      display: none;
    }
  }
</style>
