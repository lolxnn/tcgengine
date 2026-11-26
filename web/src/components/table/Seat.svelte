<script lang="ts">
  // One player's pane: their header and battlefield. An opponent's header is at the top of the
  // pane (their lands behind their creatures); yours is at the bottom, next to your hand.
  import Battlefield from './Battlefield.svelte';
  import PlayerHeader from './PlayerHeader.svelte';
  import { game } from '../../lib/game.svelte';
  import type { Seat } from '../../lib/types';

  let { seat, mine = false, last }: { seat: Seat; mine?: boolean; last: Set<string> } = $props();
  const s = $derived(game.state!);
</script>

<section class="pane" class:mine class:active={s.active === seat} data-pane={seat}>
  {#if !mine}<PlayerHeader {seat} />{/if}
  <Battlefield {seat} back={mine ? 'bottom' : 'top'} {last} />
  {#if mine}<PlayerHeader {seat} below />{/if}
</section>

<style>
  .pane {
    container-type: size;
    position: relative;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 10px 12px;
    background: var(--surface-1);
    --chrome: 82px;
  }
  /* The zones on a second line in a narrow pane: less room for the cards. */
  @container (max-width: 340px) {
    .pane > :global(.bf) {
      --chrome: 126px;
    }
  }
</style>
