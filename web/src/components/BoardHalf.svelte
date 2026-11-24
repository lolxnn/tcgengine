<script lang="ts">
  // One player's half of the battlefield: creatures and other permanents toward the middle,
  // lands at the back. The active player's half is tinted in their color.
  import Permanents from './Permanents.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import type { Obj, Seat } from '../lib/types';

  let { seat, top, last, room = 300 }: { seat: Seat; top: boolean; last: Set<string>; room?: number } = $props();

  const s = $derived(game.state!);
  const isLand = (o: Obj) => /\bLand\b/.test(o.types) && !/Creature/.test(o.types);
  const attachedHere = (o: Obj) => !!o.attached && s.battlefield.some((h) => h.id === o.attached);
  const mine = $derived(s.battlefield.filter((o) => o.controller === seat && !attachedHere(o)));
  const lands = $derived(mine.filter(isLand));
  const perms = $derived(mine.filter((o) => !isLand(o)));

  // Cards shrink as a row fills up, so the board doesn't wrap into a scroll. Lands pile by
  // name and tapped state; other permanents mostly don't.
  let width = $state(1000);
  let height = $state(900);
  let innerW = $state(1200);
  const landscape = $derived(innerW > height);
  const columns = $derived(
    Math.max([...new Set(lands.map((o) => `${o.name}|${o.tapped}`))].reduce((n, k) => n + (k.endsWith('|true') ? 1.4 : 1), 0), perms.length + perms.filter((o) => o.tapped).length * 0.4),
  );
  // Two rows fill the half's room, besides its padding and the gap between them; a row with
  // something attached is taller by the part that shows (Permanents.svelte).
  const attached = (row: Obj[]) => row.some((h) => s.battlefield.some((o) => o.attached === h.id));
  const rows = $derived(2 + (attached(lands) ? 0.14 : 0) + (attached(perms) ? 0.14 : 0));
  // On phones the bars and the decision take ~400px, and the cards may go smaller (the board
  // scrolls past that).
  const scale = $derived(
    ui.compact
      ? Math.max(0.45, Math.min(0.8, (width - 16) / Math.max(1, columns * 100), (height - (landscape ? 150 : 430)) / (4 * 128 + 40)))
      : Math.max(0.55, Math.min((width - 40) / Math.max(1, columns * 108), (room - 34) / (rows * 128))),
  );
</script>

<svelte:window bind:innerHeight={height} bind:innerWidth={innerW} />

<div
  class="half s{seat}"
  class:top
  class:active={s.active === seat}
  data-seat={top ? 'top' : 'bottom'}
  bind:clientWidth={width}
  style:--card-w="{Math.round(92 * scale)}px"
  style:--card-h="{Math.round(128 * scale)}px"
>
  {#if top}
    <Permanents list={lands} {last} />
    <Permanents list={perms} {last} />
  {:else}
    <Permanents list={perms} {last} />
    <Permanents list={lands} {last} />
  {/if}
</div>

<style>
  :global(.compact-shell) .half {
    padding: 6px 6px;
    gap: 6px;
    min-height: 70px;
  }
  .half {
    padding: 10px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    /* Halves of equal height, whatever is on them (unless one needs more). */
    min-height: max-content;
    flex: 1 0 0;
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
