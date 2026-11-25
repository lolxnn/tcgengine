<script lang="ts">
  // A player's hand, fanned like cards held in a hand (the top player's fans the other way).
  // Hovering a card lifts it out of the fan. A hidden hand is a short row of card backs.
  import Card from './Card.svelte';
  import CommandZone from './CommandZone.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { settings } from '../lib/settings.svelte';
  import type { Seat } from '../lib/types';

  let { seat, top, last, height = $bindable(0) }: { seat: Seat; top: boolean; last: Set<string>; height?: number } = $props();
  const hand = $derived(game.state!.players[seat].hand);
  // On phones the computer's hand is shown as backs (no room, and no peeking at it).
  const forceBacks = $derived(ui.compact && (game.remote ? seat !== game.remote.seat : seat === 1 && settings.opponent !== 'human'));
  const hidden = $derived(hand.length > 0 && (forceBacks || hand.every((o) => !o.name)));
  const hasCommand = $derived(game.state!.players[seat].command.length > 0);
  let width = $state(800);
  // Overlap as the hand grows, so it stays one row.
  const cardPx = $derived(ui.compact ? 66 : 86);
  const overlap = $derived(Math.max(0, Math.min(cardPx * 0.6, (hand.length * cardPx - (width - 40 - (ui.compact && hasCommand ? 62 : 0))) / Math.max(1, hand.length - 1))));
  const mid = $derived((hand.length - 1) / 2);
</script>

{#if hand.length || !ui.compact || hasCommand}
  <div
    class="handstrip"
    class:top
    class:hidden
    data-seat={top ? 'top' : 'bottom'}
    bind:clientWidth={width}
    bind:offsetHeight={height}
    style:--overlap="{overlap}px"
    class:cmd={hasCommand}
  >
    <CommandZone {seat} {last} />
    {#each hand as o, i (o.key)}
      {@const d = i - mid}
      <div class="slot" style:--rot="{(top ? -1 : 1) * d * Math.min(3, 24 / hand.length)}deg" style:--drop="{Math.abs(d) ** 1.6 * 1.6}px">
        {#if forceBacks}<div class="card back" data-key={o.key}></div>{:else}<Card {o} hand last={last.has(o.id)} />{/if}
      </div>
    {/each}
  </div>
{/if}

<style>
  .handstrip {
    --card-w: 80px;
    --card-h: 111px;
    /* Room for the fan's droop; as tall when empty, so the board doesn't move. */
    padding: 10px 14px 20px;
    box-sizing: border-box;
    height: 142px;
    background: linear-gradient(to top, rgba(5, 7, 7, 0.85), rgba(5, 7, 7, 0.55));
    display: flex;
    align-items: flex-start;
    justify-content: center;
    min-height: 30px;
    border-top: 1px solid var(--line);
  }
  .handstrip {
    position: relative;
  }
  /* A row of hidden hand backs is too low for the command zone's cards. */
  .handstrip.cmd {
    min-height: 118px;
  }
  :global(.compact-shell) .handstrip.cmd {
    min-height: 78px;
    padding-left: 60px;
  }
  .handstrip.top {
    border-top: none;
    border-bottom: 1px solid var(--line);
    padding: 6px 14px 10px;
    height: 128px;
    background: linear-gradient(to bottom, rgba(5, 7, 7, 0.85), rgba(5, 7, 7, 0.55));
    align-items: flex-end;
  }
  :global(.compact-shell) .handstrip {
    --card-w: 60px;
    --card-h: 84px;
    height: auto;
    padding: 8px 6px 4px;
  }
  /* Phones: your hand stays at the bottom of the board while the board scrolls. */
  :global(.compact-shell) .handstrip:not(.top) {
    position: sticky;
    bottom: 0;
    z-index: 6;
    background: rgba(8, 11, 10, 0.94);
  }
  :global(.compact-shell) .handstrip.hidden {
    --card-w: 24px;
    --card-h: 33px;
    padding: 4px;
  }
  .handstrip.hidden {
    --card-w: 34px;
    --card-h: 47px;
    height: auto;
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
