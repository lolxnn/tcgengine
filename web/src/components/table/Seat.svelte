<script lang="ts">
  // One player's pane: their header and battlefield. An opponent's header is at the top of the
  // pane (their lands behind their creatures); yours is at the bottom, next to your hand. A wide
  // pane (your seat on a desktop, a phone held sideways) has the header as a strip beside the
  // battlefield instead, so the cards keep the pane's height (web.md §6.4, "The table's regions").
  import Battlefield from './Battlefield.svelte';
  import PlayerHeader from './PlayerHeader.svelte';
  import { game } from '../../lib/game.svelte';
  import type { Seat } from '../../lib/types';

  // `header`: false where the table shows it elsewhere (yours under your hand on a phone: Table.svelte).
  let { seat, mine = false, header = true, last }: { seat: Seat; mine?: boolean; header?: boolean; last: Set<string> } = $props();
  const s = $derived(game.state!);
</script>

<section class="pane" class:mine class:active={s.active === seat} data-pane={seat}>
  <div class="in">
    {#if !mine && header}<PlayerHeader {seat} />{/if}
    <Battlefield {seat} back={mine ? 'bottom' : 'top'} {last} />
    {#if mine && header}<PlayerHeader {seat} below />{/if}
  </div>
</section>

<style>
  /* The pane is a size container (`pane`): its header and battlefield ask it, not the window. */
  .pane {
    container: pane / size;
    position: relative;
    min-inline-size: 0;
    min-block-size: 0;
    overflow: hidden;
    background: var(--surface-1);
  }
  .in {
    block-size: 100%;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
  }
  /* The header's form is the pane's to decide (PlayerHeader.svelte follows `--ph-axis`, inherited):
     where each costs less, a line about 2rem tall (its height) or a strip 3.5rem wide (its width), so
     the strip from a pane twice as wide as tall, and only where it fits: 13rem tall (the padding, the
     avatar 28px, the life 34px, five zones of 24px and the gaps: 206px). The strip is beside the
     battlefield, at the start edge whichever side of the table the pane is on. (Decided here by a
     container query, not by `:has()` on the header: a `:has()` here made every card's class change
     re-check the pane, and the board's style recalculation took twenty times as long.) */
  .in {
    --ph-axis: x;
  }
  @container pane (aspect-ratio > 2) and (block-size >= 13rem) {
    .in {
      --ph-axis: y;
      flex-direction: row;
      align-items: stretch;
      padding-block: var(--sp-1);
    }
    .in > :global(.ph) {
      order: -1;
    }
  }
</style>
