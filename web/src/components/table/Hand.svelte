<script lang="ts">
  // The hand in its pane: a row of cards sized from the pane (as tall as it allows, narrower as
  // the hand grows, never wrapping). What you can play now is raised and outlined; what you can't
  // is dimmed (hover says why). Cards are dragged from here onto the battlefield to play them.
  import Card from '../Card.svelte';
  import { game } from '../../lib/game.svelte';
  import type { Seat } from '../../lib/types';

  let { seat, last }: { seat: Seat; last: Set<string> } = $props();
  const hand = $derived(game.state!.players[seat].hand);
</script>

<div class="handstrip" data-seat="bottom" style:--n={Math.max(7, hand.length)}>
  {#each hand as o (o.key)}
    <div class="slot"><Card {o} hand last={last.has(o.id)} /></div>
  {/each}
</div>

<style>
  .handstrip {
    container-type: size;
    min-width: 0;
    height: 100%;
    display: flex;
    justify-content: center;
    align-items: flex-end;
    padding-top: 14px;
  }
  .slot {
    --card-w: min(calc((100cqh - 14px) * 0.716), calc((100cqw + (var(--n) - 1) * 12px) / var(--n)), 190px);
    --card-h: calc(var(--card-w) * 1.396);
    margin: 0 -6px;
    transition: translate 0.12s;
  }
  .slot:hover {
    z-index: 3;
  }
  /* What you can play now: raised, outlined in the accent. */
  .slot:has(:global(.card.act)),
  .slot:has(:global(.card.pick)) {
    translate: 0 -12px;
  }
  .slot :global(.card.act) {
    box-shadow: none;
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
</style>
