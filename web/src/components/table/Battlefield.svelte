<script lang="ts">
  // A player's battlefield: two rows centered in the pane, lands at the back (away from the
  // middle of the table) and the other permanents toward it. Cards are sized from the pane
  // (container units): as tall as half its height allows, narrower when a row is full, so a row
  // never wraps. Identical permanents pile (Permanents.svelte).
  import Permanents from '../Permanents.svelte';
  import { game } from '../../lib/game.svelte';
  import type { Obj, Seat } from '../../lib/types';

  let { seat, back, last }: { seat: Seat; back: 'top' | 'bottom'; last: Set<string> } = $props();

  const s = $derived(game.state!);
  const isLand = (o: Obj) => /\bLand\b/.test(o.types) && !/Creature/.test(o.types);
  const attachedHere = (o: Obj) => !!o.attached && s.battlefield.some((h) => h.id === o.attached);
  const mine = $derived(s.battlefield.filter((o) => o.controller === seat && !attachedHere(o)));
  const lands = $derived(mine.filter(isLand));
  const perms = $derived(mine.filter((o) => !isLand(o)));

  // How many card widths a row needs: lands pile by name and state; a tapped card is wider; a
  // card with something attached shows a part of it.
  const hosts = $derived(new Set(s.battlefield.map((o) => o.attached).filter(Boolean)));
  const width = (row: Obj[], piled: boolean) => {
    const keys = piled ? [...new Map(row.map((o) => [`${o.name}|${o.tapped}|${o.counters.length}`, o])).values()] : row;
    return Math.max(1, keys.reduce((n, o) => n + (o.tapped ? 1.4 : 1) + (hosts.has(o.id) ? 0.3 : 0), 0));
  };
</script>

<div class="bf half" data-seat={back}>
  {#if back === 'top'}
    <div class="r" style:--n={width(lands, true)}><Permanents list={lands} {last} /></div>
    <div class="r" style:--n={width(perms, false)}><Permanents list={perms} {last} /></div>
  {:else}
    <div class="r" style:--n={width(perms, false)}><Permanents list={perms} {last} /></div>
    <div class="r" style:--n={width(lands, true)}><Permanents list={lands} {last} /></div>
  {/if}
</div>

<style>
  /* The pane is the container (Seat.svelte): 100cqh and 100cqw are its size, less its header. */
  .bf {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 10px;
    border-radius: 6px;
  }
  .r {
    --h: calc((100cqh - var(--chrome, 82px)) / 2);
    --card-w: min(calc(var(--h) * 0.716), calc((100cqw - 24px) / var(--n) - 8px), 200px);
    --card-h: calc(var(--card-w) * 1.396);
    /* As tall as a card, empty or not: the lands stay at the back. */
    height: var(--h);
    display: flex;
    justify-content: center;
    align-items: center;
    min-height: 0;
    flex: none;
  }
  .r > :global(.row) {
    flex-wrap: nowrap;
    min-height: 0;
    align-items: center;
  }
</style>
