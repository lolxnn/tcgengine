<script lang="ts">
  // The game so far in numbers: life totals over time, and counts read from the log (its recent part).
  import LifeChart from './LifeChart.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { outcomeText } from '../lib/format';

  const s = $derived(game.state);
  let chartW = $state(980);
  const stats = $derived.by(() => {
    const log = s?.log ?? [];
    // Life lost and gained, from the life totals over the game (damage and life loss alike).
    const per = [0, 1].map((i) => {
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

<svelte:window onkeydown={(e) => e.key === 'Escape' && (ui.summary = false)} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="modal" onclick={() => (ui.summary = false)}>
  <div class="box" onclick={(e) => e.stopPropagation()}>
    <h2>{s && !s.pending ? `Game over — ${outcomeText(s.outcome)}` : 'Game statistics'}</h2>
    <div class="chart" bind:clientWidth={chartW}><LifeChart points={game.life} width={Math.max(260, chartW)} height={ui.compact ? 160 : 220} axes /></div>
    <div class="legend"><span class="c0">━ Player 1</span><span class="c1">━ Player 2</span></div>
    <div class="grid">
      <div class="tile"><b>{stats.turns}</b><span>turns</span></div>
      <div class="tile"><b>{stats.answers}</b><span>decisions</span></div>
      <div class="tile"><b>{stats.casts}</b><span>spells cast</span></div>
      <div class="tile"><b>{stats.attacks}</b><span>attackers declared</span></div>
      <div class="tile"><b>{stats.deaths}</b><span>permanents died</span></div>
      {#each stats.per as p, i (i)}
        <div class="tile c{i}"><b>{p.lost}</b><span>life lost by Player {i + 1}</span></div>
        <div class="tile c{i}"><b>{p.gained}</b><span>life gained by Player {i + 1}</span></div>
      {/each}
    </div>
    <div class="foot">
      {#if s && !s.pending}<button class="go" onclick={() => { ui.summary = false; ui.newGame = true; }}>New game</button>{/if}
      <button onclick={() => { ui.summary = false; game.enterHistory(); }}>Watch it again (history)</button>
      <button onclick={() => (ui.summary = false)}>Close</button>
    </div>
  </div>
</div>

<style>
  .chart {
    width: 100%;
  }
  .foot button {
    min-height: 40px;
  }
  .legend {
    display: flex;
    gap: 16px;
    margin: 6px 0 12px;
    font-weight: 700;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 8px;
  }
  .tile {
    background: var(--panel2);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 10px;
    display: flex;
    flex-direction: column;
  }
  .tile b {
    font-size: 26px;
  }
  .tile span {
    color: var(--muted);
    font-size: 12px;
  }
  .foot {
    display: flex;
    gap: 8px;
    margin-top: 14px;
  }
  .go {
    background: #4d3c17;
    border-color: var(--pick);
    font-weight: 700;
  }
</style>
