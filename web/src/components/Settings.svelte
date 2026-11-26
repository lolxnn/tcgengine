<script lang="ts">
  // Automations, view, opponent, and the game buttons.
  import Select from '#lib/kit/Select.svelte';
  import { game } from '../lib/game.svelte';
  import { settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';
  import { replayLink } from '../lib/share';
  import { resolve } from '$app/paths';
  import type { Who } from '../lib/game.svelte';

  /** The seats of the game on the board. */
  const seats = $derived(game.state ? game.state.players.map((_, i) => i) : [0, 1]);

  let file: HTMLInputElement;
  const SPEEDS: [string, string][] = [['1', 'Normal'], ['0.5', 'Half'], ['0.25', 'Quarter'], ['0.1', 'A tenth']];

  function save() {
    settings.save();
  }
  function changeView() {
    settings.save();
    game.refresh();
  }
  function downloadReplay() {
    if (!game.state) return;
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([game.replayText()], { type: 'text/plain' }));
    a.download = `game-turn${game.state.turn}.tcgreplay`;
    a.click();
  }
  let linkCopied = $state(false);
  async function copyLink() {
    if (!game.state) return;
    const url = await replayLink(game.replayText());
    try {
      await navigator.clipboard.writeText(url);
      linkCopied = true;
      setTimeout(() => (linkCopied = false), 1500);
    } catch {
      game.showError('The clipboard is blocked here: use "Save replay" instead.');
    }
  }
  async function loadReplay() {
    const f = file.files?.[0];
    if (!f) return;
    const text = await f.text();
    file.value = '';
    game.loadReplay(text);
  }
</script>

<div class="settings">
  <details open={ui.compact}>
  <summary>Options</summary>
  <label title="Pay mana costs automatically from your lands"><input type="checkbox" bind:checked={settings.autoPay} onchange={save} /> Auto-pay mana</label>
  <label title="Pass priority automatically. Stops: both main phases of the active player; when the other player can respond to something on the stack; and steps marked with a red dot on the phase track (click a step)."
    ><input type="checkbox" bind:checked={settings.autoPass} onchange={save} /> Auto-pass (stops: ● on phases)</label>
  <label title="Put the active player at the bottom (flips once per turn)"><input type="checkbox" bind:checked={settings.flip} onchange={save} /> Active player at bottom</label>
  <label title="Animate cards moving, damage, life changes and turns"><input type="checkbox" bind:checked={settings.animations} onchange={save} /> Animations</label>
  {#if settings.animations}
    <label class="speed" title="How fast animations play (slow them down to look at them)">
      Animation speed
      <Select value={String(settings.animSpeed)} onchange={(e) => { settings.animSpeed = +e.currentTarget.value; save(); }} options={SPEEDS} />
    </label>
  {/if}
  {#if !ui.compact && !ui.touch}
    <label title="Hovering a card enlarges it where it is; off, it's shown at the side"><input type="checkbox" bind:checked={settings.zoomCards} onchange={save} /> Zoom cards in place</label>
  {/if}
  <label title="Ctrl+Z undoes your last decision, Ctrl+Shift+Z redoes; the engine panel's timeline jumps anywhere. Rewinding shows you the future: the library order and coin flips are fixed by the seed."
    ><input type="checkbox" bind:checked={settings.rewinds} onchange={save} /> Allow rewinds (Ctrl+Z)</label>
  <label>Show
    <select bind:value={settings.view} onchange={changeView}>
      <option value="all">every hand</option>
      <option value="">deciding player's view</option>
      {#each seats as i (i)}<option value="p{i + 1}">Player {i + 1}'s view</option>{/each}
    </select>
  </label>
  <!-- Who plays each seat of the game on the board (a new game's are chosen in its setup). -->
  {#each seats as i (i)}
    <label title="Who plays Player {i + 1}">Player {i + 1}
      <select value={game.who[i] ?? 'local'} onchange={(e) => game.setWho(i, e.currentTarget.value as Who)} disabled={!!game.remote || !!game.watch}>
        <option value="local">you (at this screen)</option>
        <option value="computer">the computer</option>
        <option value="random">random moves</option>
      </select>
    </label>
  {/each}
  {#if game.who.some((w) => w === 'computer' || w === 'random')}
    <label title="How long the computer thinks per decision">Speed
      <input type="range" min="0" max="1200" step="50" bind:value={settings.aiDelay} onchange={save} />
    </label>
  {/if}
  </details>
  <div class="row2">
    <button onclick={() => (ui.newGame = true)}>New game</button>
    <button class="gold" onclick={() => game.startWatch()} disabled={game.loading} title="The computer plays both sides with random decks, one game after another (W)">Watch games</button>
    <a class="btnlink" href={resolve('/decks')} title="Your decks and the presets (B)">Decks</a>
    <button onclick={downloadReplay} disabled={!game.state} title="Save this game as a replay file (send it with bug reports)">Save replay</button>
    <button onclick={() => file.click()}>Load replay</button>
    <button onclick={copyLink} disabled={!game.state} title="Copy a link that opens this game in history mode">{linkCopied ? 'Link copied' : 'Share link'}</button>
    <button onclick={() => game.run('agent 1')} disabled={!game.state?.pending} title="The random agent answers the current decision">Random move</button>
    <button class="gold" onclick={() => game.enterHistory()} disabled={!game.state} title="Watch the game so far: step and seek, animated both ways (H)">History</button>
    <button class="purple" onclick={() => (ui.engineOpen = !ui.engineOpen)} title="Engine panel: timeline, continuation stack, event trace, inspector (D)">Engine</button>
    <button onclick={() => (ui.summary = true)} disabled={!game.state} title="Life totals over the game and statistics">Stats</button>
    <button onclick={() => (ui.help = true)} title="Keyboard shortcuts (?)">?</button>
  </div>
  <input type="file" bind:this={file} style="display:none" onchange={loadReplay} />
</div>

<style>
  .settings {
    padding: 4px 12px 8px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--muted);
  }
  summary {
    cursor: pointer;
    padding: 4px 0;
  }
  label {
    display: flex;
    gap: 6px;
    align-items: center;
    min-height: 24px;
  }
  label select {
    min-width: 0;
    flex: 1;
  }
  label input[type='range'] {
    flex: 1;
    accent-color: var(--p1);
  }
  /* The actions: a grid of equal buttons filling the panel's width, as many across as fit. */
  .row2 {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 8rem), 1fr));
    gap: var(--sp-1);
    margin-top: var(--sp-1);
  }
  .row2 button,
  .btnlink {
    min-height: var(--control-h);
    padding: 0 var(--sp-2);
    font-size: var(--fs-s);
  }
  /* A link among the buttons, looking like them (it goes to another page). */
  .btnlink {
    display: grid;
    place-items: center;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: var(--control);
    color: var(--text);
    text-decoration: none;
  }
  .btnlink:hover {
    background: var(--control-hover);
  }
  /* A finger: thumb-sized rows and boxes (the controls' own heights come from the tokens). */
  @media (pointer: coarse) {
    .settings {
      gap: var(--sp-2);
      font-size: var(--fs-l);
    }
    label,
    select {
      min-height: var(--control-h);
    }
    input[type='checkbox'] {
      inline-size: 1.375rem;
      block-size: 1.375rem;
    }
  }
  .gold {
    border-color: var(--pick);
  }
  .purple {
    border-color: #6b4ea0;
  }
</style>
