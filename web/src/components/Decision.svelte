<script lang="ts">
  // The decision box: always in the same place; its color says who decides. Board actions are
  // made by clicking the glowing cards; the rest are buttons here.
  import { game } from '../lib/game.svelte';
  import { settings } from '../lib/settings.svelte';
  import { ui } from '../lib/ui.svelte';
  import Mana from './Mana.svelte';
  import { outcomeText } from '../lib/format';

  const PRIMARY: Record<string, string> = {
    priority: 'Pass priority',
    attackers: 'Confirm attackers',
    blockers: 'Confirm blockers',
    mana: 'Done with mana',
    pay: 'Done',
    target: 'Done choosing targets',
    choose: 'Done',
  };
  const HINT: Record<string, string> = {
    priority: 'Click a glowing card to play it, or pass.',
    attackers: 'Click creatures to attack with them, then confirm.',
    blockers: 'Click a creature to block with it, then confirm.',
    mana: 'Click lands to tap them for mana, then Done. Auto-pay does this for you.',
    pay: 'Choose how to pay.',
    target: 'Click a highlighted card or life total.',
    choose: 'Click a highlighted card or choose here.',
  };

  const s = $derived(game.state);
  const p = $derived(s?.pending ?? null);
  const primary = $derived(p?.options.find((o) => o.cat === 'pass' || o.cat === 'done'));
  const loose = $derived(p ? p.options.filter((o) => !game.onBoard(o) && o !== primary) : []);
  const boardActs = $derived(p ? p.options.filter((o) => game.onBoard(o) && o.cat !== 'mana') : []);
  const responding = $derived(!!p && !!s && p.type === 'priority' && p.decider !== s.active);
  const idle = $derived(!!p && p.type === 'priority' && p.options.every((o) => o.cat === 'pass' || o.cat === 'mana'));
  const hint = $derived.by(() => {
    if (!p || !s) return '';
    if (idle)
      return responding ? `Nothing to respond with. Pass to let Player ${s.active + 1} continue.` : 'Nothing you can play right now. Pass to continue the turn.';
    if (s.paying && settings.autoPay && (p.type === 'mana' || p.type === 'pay'))
      return "Auto-pay can't pay this cost with the mana available: Cancel, or tap other sources.";
    if (responding) return `Respond during Player ${s.active + 1}'s turn, or pass.`;
    if (p.type === 'choose' && !boardActs.length) return 'Choose:';
    return HINT[p.type] ?? '';
  });
  // The decider's mana pool as symbols ("{G}{G}{R}").
  const pool = $derived(s && p ? s.players[p.decider].pool.map((n, c) => `{${'WUBRGC'[c]}}`.repeat(n)).join('') : '');
  const sources = $derived(p ? p.options.filter((o) => o.cat === 'mana').length : 0);
  const canPassTurn = $derived(!!p && p.type === 'priority' && !!primary && !s?.stack.length);
</script>

{#if game.history}
  <div class="decision hist">
    <div class="who" style:color="var(--pick)">History mode</div>
    <div class="q">Watching the game</div>
    <div class="hint">Play stops while you watch. ← → step, Space plays, the bar seeks. The game continues from where you left it.</div>
    <button class="primary" onclick={() => game.exitHistory()}><span>Back to the game</span><span class="key">ESC</span></button>
  </div>
{:else if !s}
  <div class="decision"><button class="primary" onclick={() => (ui.newGame = true)}><span>New game</span><span class="key">N</span></button></div>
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
{:else if game.computerDecides}
  <div class="decision d1 thinking">
    <div class="who c1">Player 2 · computer</div>
    <div class="q">Thinking<span class="dots"><i>.</i><i>.</i><i>.</i></span></div>
    <div class="hint">{p.kind}</div>
  </div>
{:else}
  <div class="decision d{p.decider}">
    <div class="who c{p.decider}">
      Player {p.decider + 1}{responding ? ' · responding' : ''}{p.for !== p.decider ? ` (for Player ${p.for + 1})` : ''}
    </div>
    <div class="q">{p.type === 'priority' ? (responding ? 'Respond?' : 'Your move') : p.kind}</div>
    <div class="hint">{hint}</div>
    {#if s.owed}
      <div class="cost">
        <div><span class="lbl">Still to pay</span> <Mana cost={s.owed} /></div>
        {#if pool}<div><span class="lbl">In your pool</span> <Mana cost={pool} /></div>{/if}
        {#if sources}<div class="hint">{sources} mana source{sources > 1 ? 's' : ''} can still help: they glow on the board.</div>{/if}
      </div>
    {/if}
    {#if loose.length}
      <div class="opts">
        {#each loose as o (o.i)}<button onclick={() => game.respond(o.i)}>{o.label}</button>{/each}
      </div>
    {/if}
    {#if primary}
      <button class="primary" onclick={() => game.respond(primary.i)} title="Space">
        <span>{PRIMARY[p.type] ?? primary.label}</span><span class="key">SPACE</span>
      </button>
    {/if}
    <div class="row">
      {#if canPassTurn}
        <button class="small" onclick={() => game.startPassTurn()} title="Pass until the end of the turn; stops if anything goes on the stack (hold Space)">Pass turn ⏭</button>
      {/if}
      {#if settings.rewinds && s.answers > 0}
        <button class="small" onclick={() => game.undo()} title="Undo your last decision (Ctrl+Z)">↶ Undo</button>
      {/if}
    </div>
  </div>
{/if}

<style>
  .decision {
    margin: 10px;
    border-radius: 12px;
    padding: 11px;
    display: flex;
    flex-direction: column;
    gap: 7px;
    border: 2px solid var(--line);
    background: var(--panel2);
    box-shadow: var(--shadow);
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
    letter-spacing: 0.14em;
    text-transform: uppercase;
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
    letter-spacing: 0.06em;
    padding: 9px;
    text-transform: uppercase;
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
  .cost {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 7px 8px;
    border-radius: 8px;
    background: #0d1211;
    border: 1px dashed var(--pick);
  }
  .lbl {
    color: var(--muted);
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    margin-right: 4px;
  }
  .row {
    display: flex;
    gap: 6px;
    justify-content: flex-end;
  }
  .row:empty {
    display: none;
  }
  .small {
    font-size: 11px;
    padding: 3px 8px;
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
