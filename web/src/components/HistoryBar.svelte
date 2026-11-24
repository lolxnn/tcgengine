<script lang="ts">
  // History mode's play bar: step, play/pause, seek, speed; the board animates both ways.
  import Icon from './Icon.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';

  /** In the page's flow (phones) instead of fixed over the board. */
  let { inline = false }: { inline?: boolean } = $props();

  const h = $derived(game.history!);
  const node = $derived(h.nodes[h.steps[h.pos]]);
  // Turn markers on the seek bar.
  const turns = $derived(
    h.steps
      .map((i, k) => ({ k, t: h.nodes[i][1] }))
      .filter((x, j, a) => j > 0 && x.t !== a[j - 1].t),
  );
  function setSpeed(e: Event) {
    ui.speed = +(e.currentTarget as HTMLSelectElement).value;
    if (game.playing) {
      game.pause();
      game.play(ui.speed);
    }
  }
</script>

<div class="playbar" class:inline>
  <button class="iconbtn" onclick={() => game.seek(0)} title="Start (Home)"><Icon name="start" /></button>
  <button class="iconbtn" onclick={() => game.step(-1)} title="Back (←)"><Icon name="back" /></button>
  <button class="iconbtn play" onclick={() => game.play(ui.speed)} title="Play / pause (Space)"><Icon name={game.playing ? 'pause' : 'play'} /></button>
  <button class="iconbtn" onclick={() => game.step(1)} title="Forward (→)"><Icon name="forward" /></button>
  <button class="iconbtn" onclick={() => game.seek(h.steps.length - 1)} title="Now (End)"><Icon name="end" /></button>
  <div class="track">
    <input type="range" min="0" max={h.steps.length - 1} value={h.pos} oninput={(e) => game.seek(+e.currentTarget.value, true)} />
    <div class="marks">
      {#each turns as t (t.k)}<span style:left="{(t.k / Math.max(1, h.steps.length - 1)) * 100}%" title="Turn {t.t}"></span>{/each}
    </div>
    <div class="label"><b>{h.pos}/{h.steps.length - 1}</b> · {h.pos ? `T${node[1]} · P${node[2] + 1}: ` : ''}{node[4]}</div>
  </div>
  <select value={String(ui.speed)} onchange={setSpeed} title="Speed">
    <option value="0.5">0.5×</option><option value="1">1×</option><option value="2">2×</option><option value="4">4×</option>
  </select>
  <button class="exit" onclick={() => game.exitHistory()} title="Back to the game (Esc)">Back to the game</button>
</div>

<style>
  .playbar {
    position: fixed;
    left: var(--left-w);
    right: var(--right-w);
    bottom: 0;
    z-index: 29;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 14px;
    background: linear-gradient(to top, #0b0f0e, #121a17);
    border-top: 2px solid var(--pick);
    box-shadow: 0 -10px 30px rgba(0, 0, 0, 0.6);
  }
  .playbar.inline {
    position: static;
    overflow: hidden;
    flex-wrap: wrap;
    gap: 6px;
    padding: 8px 8px calc(8px + env(safe-area-inset-bottom));
    border-top: 2px solid var(--pick);
    box-shadow: none;
  }
  .inline button {
    flex: 1;
    min-height: 44px;
    min-width: 0;
    padding: 4px;
  }
  .inline .track {
    order: -1;
    flex-basis: 100%;
  }
  .inline select {
    min-height: 44px;
    flex: 1;
    min-width: 0;
  }
  .inline .exit {
    flex-basis: 100%;
    font-weight: 700;
    border-color: var(--pick);
  }
  .exit {
    height: 34px;
    white-space: nowrap;
  }
  select {
    height: 34px;
  }
  .play {
    background: #4d3c17;
    border-color: var(--pick);
  }
  .track {
    flex: 1;
    min-width: 0;
    position: relative;
  }
  .track input {
    display: block;
    width: 100%;
    margin: 0;
    accent-color: var(--pick);
  }
  .marks {
    position: absolute;
    left: 8px;
    right: 8px;
    top: -6px;
    height: 4px;
    pointer-events: none;
  }
  .marks span {
    position: absolute;
    width: 2px;
    height: 6px;
    background: var(--muted);
    opacity: 0.6;
  }
  /* Under the track, taking no width from it: it must not resize under the pointer while seeking. */
  .label {
    font-size: 12px;
    line-height: 16px;
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .label b {
    color: var(--pick);
  }
</style>
