<script lang="ts">
  // The decision box on phones (the table has the ask bar): its color says who decides. Board
  // actions are made by clicking the cards; the rest are buttons here. The logic is lib/ask.
  import { game } from '../lib/game.svelte';
  import { settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';
  import Icon from '#lib/kit/Icon.svelte';
  import { online } from '../net/online.svelte';
  import ManaCost from '#lib/kit/ManaCost.svelte';
  import Picker from './Picker.svelte';
  import { outcomeText } from '../lib/format';
  import { Ask, LONG } from '../lib/ask.svelte';

  const a = new Ask();
  const s = $derived(a.s);
  const p = $derived(a.p);
  const primary = $derived(a.primary);
  const loose = $derived(a.loose);
  const shownLoose = $derived(a.shownLoose);
  const responding = $derived(a.responding);
  const pool = $derived(a.pool);
  const sources = $derived(a.sources);
  const canPassTurn = $derived(a.canPassTurn);
</script>

{#if game.history}
  <div class="decision hist">
    <div class="who" style:color="var(--pick)">History mode</div>
    <div class="q">Watching the game</div>
    <div class="hint">Play stops while you watch. ← → step, Space plays, the bar seeks. The game continues from where you left it.</div>
    <button class="primary" onclick={() => game.exitHistory()}><span>Back to the game</span><span class="key">ESC</span></button>
  </div>
{:else if !s}
  <div class="decision">
    <button class="primary" onclick={() => (ui.newGame = true)}><span>New game</span><span class="key">N</span></button>
    <button onclick={() => game.startWatch()} disabled={game.loading}><Icon name="eye" /> Watch games</button>
    <button onclick={() => (ui.online = true)} disabled={game.loading}>Play online</button>
  </div>
{:else if !p}
  <div class="decision over">
    <div class="q">Game over</div>
    <div>{outcomeText(s.outcome)}</div>
    <button onclick={() => (ui.summary = true)}>Game summary</button>
    <button class="primary" onclick={() => (ui.newGame = true)}><span>New game</span><span class="key">N</span></button>
  </div>
{:else if game.passTurn && p.decider === game.passTurn.seat}
  <div class="decision d{p.decider}">
    <div class="who c{p.decider}">Player {p.decider + 1}</div>
    <div class="q">Passing to the end of the turn…</div>
    <div class="hint">Stops if anything goes on the stack or you need to decide something.</div>
    <button onclick={() => (game.passTurn = null)}>Stop passing</button>
  </div>
{:else if game.othersDecide}
  <div class="decision d{p.decider} thinking">
    <div class="who c{p.decider}">{online.nameOf(p.decider)}</div>
    <div class="q">Deciding<span class="dots"><i>.</i><i>.</i><i>.</i></span></div>
  </div>
{:else if game.computerDecides}
  <div class="decision d{p.decider} thinking">
    <div class="who c{p.decider}">Player {p.decider + 1} · computer</div>
    <div class="q">Thinking<span class="dots"><i>.</i><i>.</i><i>.</i></span></div>
    <div class="hint">{p.kind}</div>
  </div>
{:else}
  <div class="decision d{p.decider}">
    <div class="who c{p.decider}">
      Player {p.decider + 1}{responding ? ' · responding' : ''}{p.for !== p.decider ? ` (for Player ${p.for + 1})` : ''}
    </div>
    <div class="q">{a.question}</div>
    <div class="hint">{a.hint}</div>
    {#if p.frame}
      <!-- Shown in the choice dialog (ChoiceDialog.svelte). -->
      <button class="primary" onclick={() => (ui.dialogHidden = null)}><span>Show the choice</span></button>
    {:else}
    {#if s.owed}
      <div class="cost">
        <div><span class="lbl">Still to pay</span> <ManaCost cost={s.owed} /></div>
        {#if pool}<div><span class="lbl">In your pool</span> <ManaCost cost={pool} /></div>{/if}
        {#if sources}<div class="hint">{sources} mana source{sources > 1 ? 's' : ''} can still help: they glow on the board.</div>{/if}
      </div>
    {/if}
    {#if p.cards?.length}
      {#if p.type === 'priority'}<div class="sub">Also playable from other zones:</div>{/if}
      <Picker cards={p.cards} options={a.pickOpts} />
    {/if}
    {#if loose.length > LONG}
      <input class="search" placeholder="Search {loose.length} choices…" bind:value={a.search} />
    {/if}
    {#if shownLoose.length}
      <div class="opts">
        {#each shownLoose as o (o.i)}<button onclick={() => game.respond(o.i)}>{o.label}</button>{/each}
        {#if loose.length > LONG && shownLoose.length === 60}<span class="hint">Type to narrow the list.</span>{/if}
      </div>
    {:else if loose.length > LONG}
      <div class="hint">Nothing matches "{a.search}".</div>
    {/if}
    {#if primary}
      <button class="primary" onclick={() => game.respond(primary.i)} title="Space">
        <span>{a.primaryLabel}</span><span class="key">SPACE</span>
      </button>
    {/if}
    {/if}
  </div>
{/if}

{#if s && !game.history}
  <!-- Always here during a game: rewinds, passing the turn; on phones also the log and history. -->
  <div class="tools" class:compact={ui.compact}>
    <button onclick={() => game.undo()} disabled={!s.answers} title="Undo your last decision (Ctrl+Z)"><Icon name="undo" /> <span>Undo</span></button>
    <button onclick={() => game.undo(true)} disabled={!settings.rewinds || !!game.remote} title="Redo (Ctrl+Shift+Z)"><Icon name="redo" /> <span>Redo</span></button>
    <button onclick={() => game.startPassTurn()} disabled={!canPassTurn || game.locked || !!game.passTurn} title="Pass until the end of the turn; stops if anything goes on the stack (hold Space)"><Icon name="skip" /> <span>Pass turn</span></button>
    <button onclick={() => (ui.report = true)} title="Report something that doesn't work (R): it's saved with the game"><Icon name="report" /> <span>Report</span></button>
    {#if ui.compact}
      <button onclick={() => ui.openSheet('log')} title="Turn, phases and log"><Icon name="log" /> <span>Log</span></button>
      <button onclick={() => game.enterHistory()} title="Watch the game so far"><Icon name="history" /> <span>History</span></button>
    {/if}
  </div>
{/if}

<style>
  .decision {
    margin: 10px;
    border-radius: var(--radius-m);
    padding: 11px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    border: 1px solid var(--line);
    background: var(--surface-2);
  }
  .decision.d0 {
    border-color: var(--p0);
  }
  .decision.d1 {
    border-color: var(--p1);
  }
  .decision.hist,
  .decision.over {
    border-color: var(--pick);
  }
  .who {
    font-size: 11px;
    font-weight: 800;
  }
  .q {
    font-size: 16px;
    font-weight: 700;
  }
  .opts {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 210px;
    overflow: auto;
  }
  .opts button {
    text-align: left;
  }
  .primary {
    font-size: 14px;
    font-weight: 800;
    padding: 9px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: #4d3c17;
    border-color: var(--pick);
  }
  .d0 .primary {
    background: #4d3c17;
    border-color: var(--p0);
  }
  .d1 .primary {
    background: #22374f;
    border-color: var(--p1);
  }
  .sub {
    font-size: 11px;
    color: var(--muted);
  }
  .search {
    min-height: 34px;
  }
  .cost {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 7px 8px;
    border-radius: 8px;
    background: var(--surface-sunken);
    border: 1px dashed var(--pick);
  }
  .lbl {
    color: var(--muted);
    font-size: 11px;
    margin-right: 4px;
  }
  /* Two lines, always: the computer's decisions change several times a second. */
  .thinking .hint {
    height: 33px;
    overflow: hidden;
  }
  /* At the bottom of the decision's area, wherever the decision itself ends. */
  .tools {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
    margin: auto 10px 8px;
  }
  .tools button {
    font-size: 12px;
    padding: 4px 9px;
    white-space: nowrap;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 5px;
  }
  /* Phones: a row of large, equal buttons. */
  .tools.compact {
    display: flex;
    margin: 0;
    padding: 6px 8px calc(6px + env(safe-area-inset-bottom));
    gap: 6px;
    flex-wrap: nowrap;
    background: var(--panel);
    border-top: 1px solid var(--line);
  }
  .tools.compact button {
    flex: 1;
    min-height: 44px;
    font-size: 12px;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 1px;
    padding: 2px 4px;
    line-height: 1.1;
  }
  .tools.compact span {
    font-size: 10px;
    color: var(--muted);
  }
  :global(.compact-shell) .decision {
    margin: 6px 8px;
    padding: 8px 10px;
    gap: 5px;
    box-shadow: none;
  }
  :global(.compact-shell) .q {
    font-size: 15px;
  }
  :global(.compact-shell) .who {
    font-size: 10px;
  }
  :global(.compact-shell) .hint {
    font-size: 12px;
  }
  :global(.compact-shell) .opts {
    max-height: 26dvh;
  }
  :global(.compact-shell) .opts button {
    min-height: 40px;
  }
  :global(.compact-shell) .key {
    display: none;
  }
  :global(.compact-shell) .primary {
    min-height: 46px;
  }
  .dots i {
    font-style: normal;
    animation: blink 1.2s infinite;
  }
  .dots i:nth-child(2) {
    animation-delay: 0.2s;
  }
  .dots i:nth-child(3) {
    animation-delay: 0.4s;
  }
  @keyframes blink {
    0%,
    100% {
      opacity: 0.2;
    }
    50% {
      opacity: 1;
    }
  }
</style>
