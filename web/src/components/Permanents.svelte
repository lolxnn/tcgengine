<script lang="ts">
  // A row of permanents. Identical ones (same name, state, counters, nothing attached) are
  // piled with a count; each card stays its own element (offset a little), so it animates and
  // can be clicked: the top card of a pile is the one clicked. Auras and Equipment are tucked
  // behind their host.
  import Card from './Card.svelte';
  import { game } from '../lib/game.svelte';
  import { pilesOf } from '../lib/pile';
  import type { Obj } from '../lib/types';

  let { list, last }: { list: Obj[]; last: Set<string> } = $props();

  const all = $derived(game.state?.battlefield ?? []);
  // The piles (lib/pile.ts, which the row's size is counted from too).
  const piles = $derived(pilesOf(list, all, (o) => game.byObj[o.id]?.map((x) => x.cat).join() ?? ''));
</script>

<div class="row">
  {#each piles as pile (pile[0].key)}
    {#if pile.length > 1}
      <div class="pile" class:tapped={pile[0].tapped}>
        {#each pile as o, i (o.key)}<Card {o} last={last.has(o.id)} count={i === pile.length - 1 ? pile.length : 0} />{/each}
      </div>
    {:else}
      {@const h = pile[0]}
      {@const atts = all.filter((o) => o.attached === h.id)}
      {#if atts.length}
        <div class="group">
          <Card o={h} extra="host" last={last.has(h.id)} />
          {#each atts as a (a.key)}<Card o={a} extra="attachment" last={last.has(a.id)} />{/each}
        </div>
      {:else}
        <Card o={h} last={last.has(h.id)} />
      {/if}
    {/if}
  {/each}
</div>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: flex-start;
    justify-content: center;
    min-height: 20px;
  }
  .pile {
    display: flex;
    align-items: flex-start;
    margin-right: 6px;
  }
  /* A pile is fanned like cards laid one on another (lib/pile.ts): its top three cards each a fifth
     of a card right of the one under it, the others exactly under (--fan 0), so a big pile is as
     wide as four cards. */
  .pile {
    --fan: 0.2;
  }
  .pile > :global(.card:not(:nth-last-child(-n + 3))) {
    --fan: 0;
  }
  /* The cards are the same: only the top one says what they are (its P/T, Token tag, count). */
  .pile > :global(.card:not(:last-child) :is(.pt, .tok, .loy, .ctrs, .dmg)) {
    display: none;
  }
  .pile > :global(.card + .card) {
    margin-left: calc(var(--card-w) * (var(--fan) - 1));
  }
  /* A tapped card's box is as wide as the card (it is turned by `rotate`), with margins making room
     for its turned width (a card's height): the next one starts a fifth of that further. */
  .pile.tapped > :global(.card + .card) {
    margin-left: calc(var(--card-w) * 88 / 63 * var(--fan) - var(--card-w) * (88 / 63 + 1) / 2);
  }
  .group {
    display: flex;
    align-items: flex-start;
  }
  .group :global(.card.attachment) {
    margin-left: calc(22px - var(--card-w));
    margin-top: calc(var(--card-w) * 88 / 63 * 0.14);
    z-index: 0;
  }
  .group :global(.card.host) {
    z-index: 1;
  }
</style>
