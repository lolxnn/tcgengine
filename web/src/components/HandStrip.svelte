<script lang="ts">
  // A player's hand (hidden cards are drawn as backs; a fully hidden hand isn't drawn: the
  // player panel shows its size).
  import Card from './Card.svelte';
  import { game } from '../lib/game.svelte';
  import type { Seat } from '../lib/types';

  let { seat, top, last }: { seat: Seat; top: boolean; last: Set<string> } = $props();
  const hand = $derived(game.state!.players[seat].hand);
</script>

{#if hand.some((o) => o.name)}
  <div class="handstrip" class:top data-seat={top ? 'top' : 'bottom'}>
    {#each hand as o (o.key)}<Card {o} last={last.has(o.id)} />{/each}
  </div>
{/if}

<style>
  .handstrip {
    --card-w: 80px;
    --card-h: 111px;
    padding: 7px 14px;
    background: rgba(5, 7, 7, 0.7);
    display: flex;
    gap: 6px;
    align-items: center;
    justify-content: center;
    flex-wrap: wrap;
    min-height: 30px;
    border-top: 1px solid var(--line);
  }
  .handstrip.top {
    border-top: none;
    border-bottom: 1px solid var(--line);
  }
  .handstrip :global(.card:hover) {
    translate: 0 -6px;
    z-index: 3;
  }
</style>
