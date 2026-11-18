<script lang="ts">
  // A player's hand, fanned like cards held in a hand (the top player's fans the other way).
  // Hovering a card lifts it out of the fan. A hidden hand is a short row of card backs.
  import Card from './Card.svelte';
  import { game } from '../lib/game.svelte';
  import type { Seat } from '../lib/types';

  let { seat, top, last }: { seat: Seat; top: boolean; last: Set<string> } = $props();
  const hand = $derived(game.state!.players[seat].hand);
  const hidden = $derived(hand.length > 0 && hand.every((o) => !o.name));
  let width = $state(800);
  // Overlap as the hand grows, so it stays one row.
  const overlap = $derived(Math.max(0, Math.min(46, (hand.length * 86 - (width - 60)) / Math.max(1, hand.length - 1))));
  const mid = $derived((hand.length - 1) / 2);
</script>

{#if hand.length}
  <div
    class="handstrip"
    class:top
    class:hidden
    data-seat={top ? 'top' : 'bottom'}
    bind:clientWidth={width}
    style:--overlap="{overlap}px"
  >
    {#each hand as o, i (o.key)}
      {@const d = i - mid}
      <div class="slot" style:--rot="{(top ? -1 : 1) * d * Math.min(3, 24 / hand.length)}deg" style:--drop="{Math.abs(d) ** 1.6 * 1.6}px">
        <Card {o} hand last={last.has(o.id)} />
      </div>
    {/each}
  </div>
{/if}

<style>
  .handstrip {
    --card-w: 80px;
    --card-h: 111px;
    padding: 10px 14px 6px;
    background: linear-gradient(to top, rgba(5, 7, 7, 0.85), rgba(5, 7, 7, 0.55));
    display: flex;
    align-items: flex-start;
    justify-content: center;
    min-height: 30px;
    border-top: 1px solid var(--line);
  }
  .handstrip.top {
    border-top: none;
    border-bottom: 1px solid var(--line);
    background: linear-gradient(to bottom, rgba(5, 7, 7, 0.85), rgba(5, 7, 7, 0.55));
    align-items: flex-end;
  }
  .handstrip.hidden {
    --card-w: 34px;
    --card-h: 47px;
    padding: 6px 14px;
  }
  .slot {
    rotate: var(--rot);
    translate: 0 var(--drop);
    transform-origin: 50% 120%;
    transition: rotate 0.15s, translate 0.15s, scale 0.15s;
    position: relative;
  }
  .top .slot {
    translate: 0 calc(-1 * var(--drop));
    transform-origin: 50% -20%;
  }
  .slot + .slot {
    margin-left: calc(6px - var(--overlap));
  }
  .hidden .slot {
    rotate: 0deg;
    translate: none;
  }
  .hidden .slot + .slot {
    margin-left: -14px;
  }
  .slot:hover {
    rotate: 0deg;
    translate: 0 -18px;
    scale: 1.18;
    z-index: 5;
  }
  .top .slot:hover {
    translate: 0 18px;
  }
  .hidden .slot:hover {
    translate: none;
    scale: 1;
  }
</style>
