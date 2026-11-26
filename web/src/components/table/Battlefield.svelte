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
  /** A pile's fan: each card past the first shows this share of a card (Permanents.svelte). */
  const FAN = 0.2;
  const width = (row: Obj[], piled: boolean) => {
    const piles = new Map<string, Obj[]>();
    for (const o of row) {
      const k = piled ? `${o.name}|${o.tapped}|${o.counters.length}` : o.id;
      piles.set(k, [...(piles.get(k) ?? []), o]);
    }
    return Math.max(
      1,
      [...piles.values()].reduce((n, p) => {
        const o = p[0];
        const one = o.tapped ? 1.4 : 1;
        return n + one + (p.length - 1) * FAN * one + (hosts.has(o.id) ? 0.3 : 0);
      }, 0),
    );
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
  /* Its own size container: 100cqb and 100cqi are the room the header leaves it, beside or above,
     whatever the header's size. Each row is half its height; a card is as tall as its row allows,
     narrower when the row's cards need it (--n: the row's width in cards), never wider than a
     readable maximum. */
  .bf {
    container-type: size;
    flex: 1;
    min-block-size: 0;
    min-inline-size: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: var(--sp-2);
    border-radius: var(--radius-s);
  }
  .r {
    --h: calc((100cqb - var(--sp-2)) / 2);
    --card-w: min(calc(var(--h) * 63 / 88), calc(100cqi / var(--n) - var(--sp-2)), 12.5rem);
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
