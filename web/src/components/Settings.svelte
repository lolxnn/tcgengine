<script lang="ts">
  // Automations, view, opponent, and the game buttons.
  import Select from '#lib/kit/Select.svelte';
  import { game } from '../lib/game.svelte';
  import { settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';
  import { replayLink } from '../lib/share';

  let file: HTMLInputElement;
  const SPEEDS: [string, string][] = [['1', 'Normal'], ['0.5', 'Half'], ['0.25', 'Quarter'], ['0.1', 'A tenth']];

  function save() {
    settings.save();
  }
  function changeView() {
    settings.save();
    game.refresh();
  }
  function changeOpponent() {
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
      <option value="all">both hands</option>
      <option value="">deciding player's view</option>
      <option value="p1">Player 1's view</option>
      <option value="p2">Player 2's view</option>
    </select>
  </label>
  <label title="Who plays Player 2">Player 2
    <select bind:value={settings.opponent} onchange={changeOpponent}>
      <option value="human">you (hot seat)</option>
      <option value="ai">the computer</option>
      <option value="random">random moves</option>
    </select>
  </label>
  {#if settings.opponent !== 'human'}
    <label title="How long the computer thinks per decision">Speed
      <input type="range" min="0" max="1200" step="50" bind:value={settings.aiDelay} onchange={save} />
    </label>
  {/if}
  </details>
  <div class="row2">
    <button onclick={() => (ui.newGame = true)}>New game</button>
    <button class="gold" onclick={() => game.startWatch()} disabled={game.loading} title="The computer plays both sides with random decks, one game after another (W)">Watch games</button>
    <button onclick={() => (ui.deckBuilder = { seat: 0 })} title="Build a deck from the card pool">Deck builder</button>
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
  .row2 {
    display: flex;
    gap: 5px;
    flex-wrap: wrap;
    margin-top: 4px;
  }
  .row2 button {
    padding: 3px 8px;
    font-size: 12px;
  }
  @media (max-width: 760px), (max-height: 520px) {
    .settings {
      padding: 0;
      gap: 8px;
      font-size: 15px;
    }
    label {
      min-height: 40px;
    }
    input[type='checkbox'] {
      width: 22px;
      height: 22px;
    }
    select {
      min-height: 40px;
    }
    .row2 {
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: 8px;
    }
    .row2 button {
      min-height: 44px;
      font-size: 14px;
    }
  }
  .gold {
    border-color: var(--pick);
  }
  .purple {
    border-color: #6b4ea0;
  }
</style>
