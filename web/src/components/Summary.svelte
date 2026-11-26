<script lang="ts">
  // The game so far in numbers: life totals over time, and counts read from the log (its recent part).
  import Button from '#lib/kit/Button.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import LifeChart from './LifeChart.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { outcomeText } from '../lib/format';

  const s = $derived(game.state);
  let chartW = $state(980);
  const stats = $derived.by(() => {
    const log = s?.log ?? [];
    // Life lost and gained, from the life totals over the game (damage and life loss alike).
    const per = (s?.players ?? []).map((_, i) => {
      let lost = 0;
      let gained = 0;
      game.life.forEach((p, k) => {
        if (!k) return;
        const d = p.lives[i] - game.life[k - 1].lives[i];
        if (d < 0) lost -= d;
        else gained += d;
      });
      return { lost, gained };
    });
    const casts = log.filter((l) => l.r === '601.2i').length;
    const attacks = log.filter((l) => l.r === '508.1').reduce((t, l) => t + l.ids.length, 0);
    const deaths = log.filter((l) => / dies$| is destroyed$| is sacrificed/.test(l.t)).length;
    return { per, casts, attacks, deaths, turns: s?.turn ?? 0, answers: s?.answers ?? 0 };
  });
</script>

{#snippet footer()}
  {#if s && !s.pending}
    <Button variant="primary" onclick={() => { ui.summary = false; ui.newGame = true; }}>{m.summary_new_game()}</Button>
  {/if}
  <Button onclick={() => { ui.summary = false; game.enterHistory(); }}>{m.summary_watch_again()}</Button>
  <Button variant="quiet" onclick={() => (ui.summary = false)}>{m.common_close()}</Button>
{/snippet}

<Dialog title={s && !s.pending ? m.summary_over({ outcome: outcomeText(s.outcome) }) : m.summary_title()} size="xl" tall onclose={() => (ui.summary = false)} {footer}>
  <div class="chart" bind:clientWidth={chartW}><LifeChart points={game.life} width={Math.max(260, chartW)} height={ui.compact ? 160 : 220} axes /></div>
  <div class="legend">
    {#each stats.per as _, i (i)}<span class="seat" style:--seat="var(--seat-{i})">{m.player_n({ n: i + 1 })}</span>{/each}
  </div>
  <div class="grid">
    <div class="tile"><b>{stats.turns}</b><span>{m.summary_turns()}</span></div>
    <div class="tile"><b>{stats.answers}</b><span>{m.summary_decisions()}</span></div>
    <div class="tile"><b>{stats.casts}</b><span>{m.summary_casts()}</span></div>
    <div class="tile"><b>{stats.attacks}</b><span>{m.summary_attackers()}</span></div>
    <div class="tile"><b>{stats.deaths}</b><span>{m.summary_deaths()}</span></div>
    {#each stats.per as p, i (i)}
      <div class="tile seat" style:--seat="var(--seat-{i})"><b>{p.lost}</b><span>{m.summary_life_lost({ n: i + 1 })}</span></div>
      <div class="tile seat" style:--seat="var(--seat-{i})"><b>{p.gained}</b><span>{m.summary_life_gained({ n: i + 1 })}</span></div>
    {/each}
  </div>
</Dialog>

<style>
  .chart {
    width: 100%;
  }
  .legend {
    display: flex;
    gap: var(--sp-4);
    margin: var(--sp-2) 0 var(--sp-3);
    font-weight: 700;
  }
  .legend .seat::before {
    content: '';
    display: inline-block;
    width: 14px;
    height: 3px;
    margin-right: var(--sp-2);
    vertical-align: middle;
    background: var(--seat);
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: var(--sp-2);
  }
  .tile {
    display: flex;
    flex-direction: column;
    padding: var(--sp-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--surface-2);
  }
  .tile b {
    font-size: var(--fs-2xl);
  }
  .tile.seat b {
    color: var(--seat);
  }
  .tile span {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
</style>
