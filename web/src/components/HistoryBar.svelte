<script lang="ts">
  // History mode's play bar: step, play/pause, seek, speed; the board animates both ways.
  import Button from '#lib/kit/Button.svelte';
  import Icon from '#lib/kit/Icon.svelte';
  import IconButton from '#lib/kit/IconButton.svelte';
  import Select from '#lib/kit/Select.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';


  const SPEEDS: [string, string][] = ['0.5', '1', '2', '4'].map((x) => [x, `${x}×`]);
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

<div class="playbar">
  <IconButton label="Start (Home)" onclick={() => game.seek(0)}><Icon name="start" /></IconButton>
  <IconButton label="Back (←)" onclick={() => game.step(-1)}><Icon name="back" /></IconButton>
  <IconButton label="Play / pause (Space)" onclick={() => game.play(ui.speed)}><Icon name={game.playing ? 'pause' : 'play'} /></IconButton>
  <IconButton label="Forward (→)" onclick={() => game.step(1)}><Icon name="forward" /></IconButton>
  <IconButton label="Now (End)" onclick={() => game.seek(h.steps.length - 1)}><Icon name="end" /></IconButton>
  <div class="track">
    <input type="range" min="0" max={h.steps.length - 1} value={h.pos} oninput={(e) => game.seek(+e.currentTarget.value, true)} />
    <div class="marks">
      {#each turns as t (t.k)}<span style:left="{(t.k / Math.max(1, h.steps.length - 1)) * 100}%" title="Turn {t.t}"></span>{/each}
    </div>
    <div class="label"><b>{h.pos}/{h.steps.length - 1}</b> · {h.pos ? `T${node[1]} · P${node[2] + 1}: ` : ''}{node[4]}</div>
  </div>
  <Select value={String(ui.speed)} onchange={setSpeed} title="Speed" options={SPEEDS} />
  <Button size="s" variant="primary" kbd="Esc" onclick={() => game.exitHistory()} title="Back to the game (Esc)">Back to the game</Button>
</div>

<style>
  /* The game's bar row (Table.svelte, the `bar` container): the controls and the seek track on one
     line, as tall as the controls; a narrow bar puts the track on a line of its own above them. */
  .playbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-2) var(--sp-3);
    background: var(--surface-1);
    border-top: 1px solid var(--line);
  }
  @container bar (inline-size < 40rem) {
    .track {
      order: -1;
      flex-basis: 100%;
    }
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
    accent-color: var(--accent);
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
    background: var(--text-muted);
    opacity: 0.6;
  }
  /* Under the track, taking no width from it: it must not resize under the pointer while seeking. */
  .label {
    font-size: var(--fs-s);
    line-height: 16px;
    text-align: center;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-muted);
  }
  .label b {
    color: var(--text);
    font-weight: 600;
  }
</style>
