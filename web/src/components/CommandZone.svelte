<script lang="ts">
  // A player's command zone (408): commanders waiting to be cast, with their tax (903.8), and emblems.
  import Card from './Card.svelte';
  import { game } from '../lib/game.svelte';
  import type { Seat } from '../lib/types';

  let { seat, last }: { seat: Seat; last: Set<string> } = $props();
  const p = $derived(game.state!.players[seat]);
  const tax = $derived(new Map(p.commanders.map(([key, , n]) => [String(key), n])));
</script>

{#if p.command.length}
  <div class="zone" data-zone="cmd{seat}" title="Command zone">
    {#each p.command as o (o.key)}
      {@const n = tax.get(String(o.key)) ?? 0}
      <div class="slot">
        <Card {o} drag last={last.has(o.id)} label={tax.has(String(o.key)) ? (n ? `♛+${n}` : '♛') : ''} />
      </div>
    {/each}
  </div>
{/if}

<style>
  .zone {
    position: absolute;
    left: 10px;
    top: 50%;
    translate: 0 -50%;
    z-index: 4;
    display: flex;
    gap: 6px;
    padding: 4px;
    border: 1px dashed var(--pick);
    border-radius: 10px;
    background: rgba(12, 17, 15, 0.7);
    --card-w: 72px;
    --card-h: 100px;
  }
  .slot {
    position: relative;
    transition: scale 0.15s;
  }
  .zone :global(*) {
    white-space: nowrap;
  }
  .slot:hover {
    scale: 1.1;
    z-index: 5;
  }
  :global(.compact-shell) .zone {
    left: 4px;
    --card-w: 44px;
    --card-h: 62px;
  }
</style>
