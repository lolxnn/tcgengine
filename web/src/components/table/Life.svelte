<script lang="ts">
  // A player's life total: counts toward a new total (as a blow lands, lib/combat), and is a
  // target when the decision offers this player (outlined; click it).
  import { untrack } from 'svelte';
  import { lifeDelay } from '../../lib/combat';
  import { game } from '../../lib/game.svelte';
  import { settings } from '../../lib/settings.svelte';
  import { ui } from '../../lib/ui.svelte';
  import { declare } from '../../lib/declare.svelte';
  import type { Seat } from '../../lib/types';

  let { seat }: { seat: Seat } = $props();
  const life = $derived(game.state!.players[seat].life);
  const opts = $derived(game.byObj['p' + seat] ?? []);

  let shown = $state(0);
  let raf = 0;
  $effect(() => {
    const target = life;
    const from = untrack(() => shown);
    if (!untrack(() => settings.animations) || from === 0) {
      shown = target;
      return;
    }
    const t0 = performance.now() + untrack(() => (game.history ? 0 : lifeDelay(game.state, seat) / settings.animSpeed));
    cancelAnimationFrame(raf);
    const step = (t: number) => {
      const k = Math.max(0, Math.min(1, (t - t0) / (500 / settings.animSpeed)));
      shown = Math.round(from + (target - from) * k);
      if (k < 1) raf = requestAnimationFrame(step);
    };
    raf = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf);
  });

  // A target of the spell, or what a creature chosen to attack aims at (lib/declare).
  const aimed = $derived(declare.targets.has('p' + seat));

  function click(ev: MouseEvent) {
    ev.stopPropagation();
    if (declare.aim('p' + seat)) return;
    if (opts.length === 1) game.respond(opts[0].i);
  }
</script>

<button
  type="button"
  class="life"
  class:pick={opts.length > 0 || aimed}
  data-life={seat}
  data-id="p{seat}"
  title="Life"
  onclick={click}
  onmouseenter={() => (opts.length || aimed) && (ui.hoverTarget = 'p' + seat)}
  onmouseleave={() => (ui.hoverTarget = null)}>{shown}</button
>

<style>
  /* As tall as a control; its number grows with the pane it is in (cqb: the pane's height). */
  .life {
    flex: none;
    min-inline-size: 2ch;
    block-size: var(--control-h);
    padding: 0 var(--sp-1);
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text);
    font: inherit;
    font-size: clamp(var(--fs-xl), 9cqb, 1.75rem);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    line-height: 1;
    cursor: default;
  }
  .pick {
    border-color: var(--pick);
    cursor: pointer;
  }
  .pick:hover {
    background: var(--surface-2);
  }
</style>
