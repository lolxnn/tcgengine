<script lang="ts">
  // The hand in its pane, fanned like cards held in a hand: each card turned a little about a point
  // below it and dropped toward the ends. Cards are as tall as the pane allows; side by side while
  // they fit, overlapping more as the hand grows (never wrapping). What you can play now is raised
  // and outlined; what you can't is dimmed (hover says why). Hovering a card lifts it out of the fan.
  // Choosing cards of the hand (a discard, a mulligan's bottom, a cost: web.md §6.5), what can be
  // chosen is raised and ringed, what is chosen raised higher, the rest dimmed.
  // Cards are dragged from here onto the battlefield to play them.
  import Card from '../Card.svelte';
  import { game } from '../../lib/game.svelte';
  import type { Seat } from '../../lib/types';

  let { seat, last }: { seat: Seat; last: Set<string> } = $props();
  const hand = $derived(game.state!.players[seat].hand);
  const mid = $derived((hand.length - 1) / 2);
</script>

<div class="handstrip" data-seat="bottom" style:--k={Math.max(1, hand.length)}>
  {#each hand as o, i (o.key)}
    {@const d = i - mid}
    <div class="slot" style:--rot="{d * Math.min(3, 24 / hand.length)}deg" style:--drop="{Math.abs(d) ** 1.6 * 1.6}px">
      <Card {o} hand last={last.has(o.id)} />
    </div>
  {/each}
</div>

<style>
  /* A size container: the hand's cards are as tall as most of it (the rest is room for the raise,
     the hover and the fan's droop), never wider than a readable maximum; they overlap when the
     row is full (below). */
  .handstrip {
    container-type: size;
    min-inline-size: 0;
    block-size: 100%;
    display: flex;
    justify-content: center;
    align-items: center;
  }
  .slot {
    --card-w: min(calc(78cqb * 63 / 88), 12rem);
    position: relative;
    rotate: var(--rot);
    translate: 0 var(--drop);
    transform-origin: 50% 120%;
    transition: rotate 0.15s, translate 0.15s, scale 0.15s;
  }
  /* Side by side with a small gap while they fit; then overlapping just enough. */
  /* The fan's outer cards lean out by up to a fifth of a card: room for them at both ends, counted
     in what the cards may take. */
  .slot {
    --lean: calc(var(--card-w) * 0.22);
  }
  .slot:first-child {
    margin-inline-start: var(--lean);
  }
  .slot:last-child {
    margin-inline-end: var(--lean);
  }
  .slot + .slot {
    margin-inline-start: min(var(--sp-1), calc((100cqi - 2 * var(--lean) - var(--k) * var(--card-w)) / (var(--k) - 1)));
  }
  /* What you can play now: raised (a tenth of a card), outlined in the accent. */
  .slot:has(:global(.card.act)),
  .slot:has(:global(.card.pick)) {
    translate: 0 calc(var(--drop) - var(--card-w) * 0.1);
  }
  /* Chosen for a choice of cards (lib/select): raised higher than what can be played or chosen. */
  .slot:has(:global(.card.chosen)) {
    translate: 0 calc(var(--drop) - var(--card-w) * 0.24);
  }
  .slot :global(.card.act) {
    box-shadow: none;
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  /* Only the player can pay for it (auto-pay found no plan): the same outline, dashed. */
  .slot :global(.card.act.manual) {
    outline-style: dashed;
  }
  .slot:hover {
    rotate: 0deg;
    translate: 0 calc(var(--card-w) * -0.14);
    scale: 1.12;
    z-index: 5;
  }
</style>
