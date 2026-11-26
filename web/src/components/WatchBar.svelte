<script lang="ts">
  // Watch mode's bar: the computer plays both seats with random decks, one game after another.
  // Opening the report dialog pauses it, so what you saw is still there.
  import { untrack } from 'svelte';
  import { m } from '#lib/paraglide/messages.js';
  import Icon from './Icon.svelte';
  import { saved } from '../lib/store/saved.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { outcomeText } from '../lib/format';

  const w = $derived(game.watch!);
  const s = $derived(game.state);
  $effect(() => {
    if (ui.report) untrack(() => game.pauseWatch(true));
  });
</script>

<div class="watchbar" class:crash={!!w.crash}>
  <button class="iconbtn play" onclick={() => game.pauseWatch(!w.paused)} disabled={!!w.crash} title="Pause / go on (Space)"><Icon name={w.paused ? 'play' : 'pause'} /></button>
  <button class="iconbtn" onclick={() => game.stepWatch()} disabled={!s?.pending || !!w.crash} title="One decision (→)"><Icon name="forward" /></button>
  <span class="label">
    {#if w.crash}
      <b>The engine stopped:</b> {w.crash}
    {:else if s && !s.pending}
      <b>Game {w.games} over:</b> {outcomeText(s.outcome)}{w.paused ? '' : ' · next game soon…'}
    {:else}
      <b>Game {w.games}</b> · turn {s?.turn} · Player {(s?.pending?.decider ?? 0) + 1}: {game.aiIntent && game.aiSeat === s?.pending?.decider ? game.aiIntent : (s?.pending?.kind ?? '')}
    {/if}
  </span>
  <select value={String(w.speed)} onchange={(e) => (w.speed = +e.currentTarget.value)} title="Speed">
    <option value="0.5">0.5×</option><option value="1">1×</option><option value="2">2×</option><option value="4">4×</option><option value="10">10×</option>
  </select>
  <button class="iconbtn" onclick={() => (ui.report = true)} title="Something looks wrong: save it with the game (R)"><Icon name="report" /></button>
  <button class="iconbtn" onclick={() => game.enterHistory()} title="Step back through this game (H)"><Icon name="history" /></button>
  <button onclick={() => saved.keep()} disabled={!!saved.header?.kept} title={m.watch_keep_title()}>{saved.header?.kept ? m.watch_kept() : m.watch_keep()}</button>
  <button onclick={() => game.nextWatched()} title="Another game (N)">Next game</button>
  <button onclick={() => game.stopWatch()} title="Take over from here (Esc)">Stop watching</button>
</div>

<style>
  .watchbar {
    position: fixed;
    left: var(--left-w);
    right: var(--right-w);
    bottom: 0;
    z-index: 29;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 14px;
    min-height: 60px;
    background: linear-gradient(to top, #0b0f0e, #121a17);
    border-top: 2px solid var(--pick);
    box-shadow: 0 -10px 30px rgba(0, 0, 0, 0.6);
  }
  .watchbar.crash {
    border-color: var(--atk);
  }
  .label {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .label b {
    color: var(--pick);
  }
  .crash .label b {
    color: var(--atk);
  }
  button:not(.iconbtn),
  select {
    height: 34px;
    white-space: nowrap;
  }
  .play {
    background: #4d3c17;
    border-color: var(--pick);
  }
  @media (max-width: 1180px) {
    .watchbar {
      right: 0;
    }
  }
  @media (max-width: 760px), (max-height: 520px) {
    .watchbar {
      left: 0;
      flex-wrap: wrap;
    }
    .label {
      order: -1;
      flex-basis: 100%;
    }
  }
</style>
