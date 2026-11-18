<script lang="ts">
  // One player's half of the battlefield: creatures and other permanents toward the middle,
  // lands at the back. The active player's half is tinted in their color.
  import Permanents from './Permanents.svelte';
  import { game } from '../lib/game.svelte';
  import type { Obj, Seat } from '../lib/types';

  let { seat, top, last }: { seat: Seat; top: boolean; last: Set<string> } = $props();

  const s = $derived(game.state!);
  const isLand = (o: Obj) => /\bLand\b/.test(o.types) && !/Creature/.test(o.types);
  const attachedHere = (o: Obj) => !!o.attached && s.battlefield.some((h) => h.id === o.attached);
  const mine = $derived(s.battlefield.filter((o) => o.controller === seat && !attachedHere(o)));
  const lands = $derived(mine.filter(isLand));
  const perms = $derived(mine.filter((o) => !isLand(o)));
</script>

<div class="half s{seat}" class:top class:active={s.active === seat} data-seat={top ? 'top' : 'bottom'}>
  {#if top}
    <Permanents list={lands} {last} />
    <Permanents list={perms} {last} />
  {:else}
    <Permanents list={perms} {last} />
    <Permanents list={lands} {last} />
  {/if}
</div>

<style>
  .half {
    padding: 10px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    min-height: 170px;
    flex: 1;
    transition: background 0.4s;
  }
  .half.active.s0 {
    background: linear-gradient(to top, rgba(226, 180, 90, 0.14), rgba(226, 180, 90, 0.02));
  }
  .half.active.s1 {
    background: linear-gradient(to bottom, rgba(127, 168, 216, 0.14), rgba(127, 168, 216, 0.02));
  }
  .half.top.active.s0 {
    background: linear-gradient(to bottom, rgba(226, 180, 90, 0.14), rgba(226, 180, 90, 0.02));
  }
  .half:not(.top).active.s1 {
    background: linear-gradient(to top, rgba(127, 168, 216, 0.14), rgba(127, 168, 216, 0.02));
  }
</style>
