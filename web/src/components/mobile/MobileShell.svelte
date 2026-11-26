<script lang="ts">
  // The phone layout: one column. A header (menu, the turn and step, the log), the opponent's
  // bar, the board (it scrolls), your bar, and the decision with its tools at the bottom, in
  // thumb reach. Everything else opens as a bottom sheet, one at a time.
  import Board from '../Board.svelte';
  import Decision from '../Decision.svelte';
  import HistoryBar from '../HistoryBar.svelte';
  import Log from '../Log.svelte';
  import Settings from '../Settings.svelte';
  import TurnPanel from '../TurnPanel.svelte';
  import CardSheet from './CardSheet.svelte';
  import PlayerBar from './PlayerBar.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { game } from '../../lib/game.svelte';
  import { ui } from '../../lib/ui.svelte';

  const STEP: Record<string, string> = {
    Untap: 'Untap', Upkeep: 'Upkeep', Draw: 'Draw', PrecombatMain: 'Main 1', BeginningOfCombat: 'Combat',
    DeclareAttackers: 'Attackers', DeclareBlockers: 'Blockers', CombatDamage: 'Damage', EndOfCombat: 'End of combat',
    PostcombatMain: 'Main 2', End: 'End step', Cleanup: 'Cleanup',
  };
  const s = $derived(game.state);
  // A dialog, history mode or the engine panel replaces any open sheet.
  $effect(() => {
    if (ui.newGame || ui.deckBuilder || ui.summary || ui.help || ui.engineOpen || game.history) ui.openSheet(null);
  });
</script>

<div class="compact-shell">
  <header>
    <button class="icon" onclick={() => ui.openSheet('menu')} aria-label="Menu">☰</button>
    {#if s}
      <button class="pill t{s.active}" onclick={() => ui.openSheet('log')}>
        <b>T{s.turn}</b> · P{s.active + 1}'s turn · {STEP[s.step ?? ''] ?? ''}
      </button>
    {:else}
      <span class="title">tcg-engine</span>
    {/if}
    <button class="icon" onclick={() => (ui.help = true)} aria-label="Help">?</button>
  </header>
  <div class="opp">{#if s}<PlayerBar seat={game.top} />{/if}</div>
  <div class="board"><Board /></div>
  <div class="me">{#if s}<PlayerBar seat={game.bottom} />{/if}</div>
  <div class="bottom">
    {#if game.history}<HistoryBar inline />{:else}<Decision />{/if}
  </div>
</div>

{#if ui.sheet === 'menu'}
  <Dialog title={m.sheet_menu()} size="s" onclose={() => ui.openSheet(null)}>
    <Settings />
  </Dialog>
{:else if ui.sheet === 'log' && s}
  <Dialog title={m.sheet_turn({ turn: s.turn })} size="m" tall onclose={() => ui.openSheet(null)}>
    <div class="logsheet">
      <details>
        <summary>{m.sheet_phases()}</summary>
        <TurnPanel />
      </details>
      <Log />
    </div>
  </Dialog>
{:else if ui.sheet === 'card'}
  <CardSheet />
{/if}

<style>
  .compact-shell {
    height: 100dvh;
    display: flex;
    flex-direction: column;
    padding-top: env(safe-area-inset-top);
  }
  header {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 4px 6px;
    background: var(--bg2);
    border-bottom: 1px solid var(--line);
  }
  .icon {
    min-width: 44px;
    min-height: 40px;
    font-size: 18px;
    background: none;
    border-color: transparent;
  }
  .pill {
    flex: 1;
    min-height: 36px;
    border-radius: 18px;
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .pill.t0 {
    border-color: var(--p0);
  }
  .pill.t1 {
    border-color: var(--p1);
  }
  .title {
    flex: 1;
    text-align: center;
    font-weight: 800;
    letter-spacing: 0.15em;
    text-transform: uppercase;
  }
  .board {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
  .board > :global(#board) {
    flex: 1;
  }
  .bottom {
    flex: none;
    max-height: 48dvh;
    overflow-y: auto;
    background: var(--bg2);
    border-top: 1px solid var(--line);
  }
  /* Landscape phones: the board takes the left, at full height; the bars, the decision and the
     tools stack in a column on the right. */
  @media (orientation: landscape) and (max-height: 520px) {
    .compact-shell {
      display: grid;
      grid-template-columns: 1fr minmax(260px, 34vw);
      grid-template-rows: auto auto auto 1fr;
      grid-template-areas: 'board header' 'board opp' 'board me' 'board bottom';
      padding-left: env(safe-area-inset-left);
      padding-right: env(safe-area-inset-right);
    }
    header {
      grid-area: header;
    }
    .opp {
      grid-area: opp;
    }
    .me {
      grid-area: me;
    }
    .board {
      grid-area: board;
      border-right: 1px solid var(--line);
    }
    .bottom {
      grid-area: bottom;
      max-height: none;
      min-height: 0;
    }
  }
  .logsheet {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-height: 0;
  }
  details {
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 6px 8px;
  }
  summary {
    min-height: 32px;
    display: flex;
    align-items: center;
    color: var(--muted);
  }
  .logsheet :global(.logwrap) {
    border-top: none;
  }
</style>
