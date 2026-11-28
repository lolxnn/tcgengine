<script lang="ts">
  // One player's pane: their header and battlefield. An opponent's header is at the top of the
  // pane (their lands behind their creatures); yours is at the bottom, next to your hand. A wide
  // pane (your seat on a desktop, a phone held sideways) has the header as a strip beside the
  // battlefield instead, so the cards keep the pane's height (web.md §6.4, "The table's regions").
  import Battlefield from './Battlefield.svelte';
  import PlayerHeader from './PlayerHeader.svelte';
  import { game } from '../../lib/game.svelte';
  import type { Seat } from '../../lib/types';

  let { seat, mine = false, last }: { seat: Seat; mine?: boolean; last: Set<string> } = $props();
  const s = $derived(game.state!);
</script>

<section class="pane" class:mine class:active={s.active === seat} data-pane={seat}>
  <div class="in">
    {#if !mine}<PlayerHeader {seat} />{/if}
    <Battlefield {seat} back={mine ? 'bottom' : 'top'} {last} />
    {#if mine}<PlayerHeader {seat} below />{/if}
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
  /* The header as a strip (it decides, by the pane's shape: PlayerHeader.svelte): beside the
     battlefield, at the start edge whichever side of the table the pane is on. */
  .in:has(> :global(.ph.strip)) {
    flex-direction: row;
    align-items: stretch;
    padding-block: var(--sp-1);
  }
  .in > :global(.ph.strip) {
    order: -1;
  }
</style>
