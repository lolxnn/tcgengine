<script lang="ts">
  // The game screen (docs/architectures/web.md §6): the whole window is the table. The top bar; the
  // opponents across the top in panes side by side; you below; the stack beside you all while it isn't
  // empty; your hand and what is asked at the bottom; the log or the menu docked beside it all.
  //
  // Every region is a region of a `Split` (kit): a handle between each two, the shares kept in this
  // browser (lib/table), the floors below in CSS (web.md §6.4, "The table's regions"). One surface.
  //
  // The animations and effects find things by data attributes: `[data-board]` around the table,
  // `[data-key]`/`[data-id]` on cards, `[data-zone]` on zones, `[data-life]` on life totals.
  import { m } from '#lib/paraglide/messages.js';
  import { cssValue } from '#lib/kit/cssValue.svelte.ts';
  import Panel from '#lib/kit/Panel.svelte';
  import Scroller from '#lib/kit/Scroller.svelte';
  import Split from '#lib/kit/Split.svelte';
  import AskBar from './AskBar.svelte';
  import Hand from './Hand.svelte';
  import PlayerHeader from './PlayerHeader.svelte';
  import Seat from './Seat.svelte';
  import StackPanel from './StackPanel.svelte';
  import TopBar from './TopBar.svelte';
  import LifeChart from '../LifeChart.svelte';
  import Log from '../Log.svelte';
  import Settings from '../Settings.svelte';
  import HistoryBar from '../HistoryBar.svelte';
  import WatchBar from '../WatchBar.svelte';
  import EnginePanel from '../EnginePanel.svelte';
  import { game } from '../../lib/game.svelte';
  import { table, type Shares } from '../../lib/table.svelte';
  import { ui } from '../../lib/ui.svelte';
  import type { Seat as SeatN } from '../../lib/types';

  const s = $derived(game.state);
  // The last action's objects pulse.
  const last = $derived(new Set(s?.recent?.at(-1)?.ids ?? []));
  const me = $derived(game.bottom);
  const opponents = $derived(s ? s.players.map((_, i) => i as SeatN).filter((i) => i !== me) : []);
  // The hand shown: yours; at a shared screen, the one of whoever decides now.
  const handSeat = $derived<SeatN>(
    !s || game.remote ? me : s.pending && !game.isComputer(s.pending.decider) ? s.pending.decider : me,
  );

  let side = $state<'log' | 'menu' | null>(null);
  const toggle = (k: 'log' | 'menu') => (side = side === k ? null : k);
  // Docked beside the table, or a bottom sheet over it: CSS decides (`--side`, by the game's width).
  let mainEl = $state<HTMLElement>();
  const sideForm = cssValue(() => mainEl, '--side', 'docked');
  const docked = $derived(!!side && !!s && sideForm.value === 'docked');
  // Your header: in your pane, or under your hand (a phone held upright: `--me-header: foot`).
  const meHeader = cssValue(() => mainEl, '--me-header', 'pane');
  const foot = $derived(meHeader.value === 'foot');

  // Each split's shares and how they change: one place for all of them.
  const split = (name: string) => ({
    shares: table.split(name),
    onchange: (x: Shares) => table.set(name, x),
    ondone: () => table.save(),
  });
  const oppsName = $derived(`opps${opponents.length}`);
</script>

<!-- The game's grid: the main area (the table, and the docked panel beside it), then history's or
     watching's bar and the engine, rows of the grid, never over it. A size container: everything in
     it sizes from it, not from the window. -->
<div class="game">
  <div class="main" bind:this={mainEl}>
    <Split class="cols" regions={docked ? ['table', 'side'] : ['table']} axis="x" label={m.table_resize_side()} {...split('game')}>
      {#snippet region(id)}
        {#if id === 'table'}{@render tableArea()}{:else}{@render sidePanel()}{/if}
      {/snippet}
    </Split>
    {#if side && s && !docked}{@render sidePanel()}{/if}
  </div>
  {#if s && game.history}
    <div class="bar"><HistoryBar /></div>
  {:else if s && game.watch}
    <div class="bar"><WatchBar /></div>
  {/if}
  {#if ui.engineOpen && s && !game.history}
    <div class="engine"><EnginePanel /></div>
  {/if}
</div>

{#snippet tableArea()}
  <section id="board" class="table" data-board class:paying={!!s?.owed}>
    {#if s}
      <TopBar onlog={() => toggle('log')} onmenu={() => toggle('menu')} />
      <Split class="rows" regions={['board', 'hand']} axis="y" label={m.table_resize_hand()} {...split('main')}>
        {#snippet region(id)}
          {#if id === 'board'}{@render board()}{:else}{@render handRow()}{/if}
        {/snippet}
      </Split>
    {:else if game.loading}
      <div class="empty"><div class="spinner"></div><p>Loading the engine…</p></div>
    {:else}
      <div class="empty"><AskBar /></div>
    {/if}
  </section>
{/snippet}

<!-- The board: the players, and the stack beside them while it isn't empty (a band under them on a
     narrow board). A size container (`board`). -->
{#snippet board()}
  <div class="board">
    <!-- The stack is always there (empty, it says so): a spell cast never moves the battlefields. -->
    <Split class="boardsplit" regions={['players', 'stack']} axis="x" label={m.table_resize_stack()} {...split('board')} turned={split('boardY')}>
      {#snippet region(id)}
        {#if id === 'players'}
          <Split class="players" regions={['opps', 'mine']} axis="y" label={m.table_resize_rows()} {...split('players')}>
            {#snippet region(r)}
              {#if r === 'mine'}
                <Seat seat={me} mine header={!foot} {last} />
              {:else if opponents.length === 1}
                <Seat seat={opponents[0]} {last} />
              {:else}
                <!-- Side by side; where the board can't give each a readable pane, the row scrolls,
                     one opponent per view, with a dot each where the browser draws scroll markers. -->
                <Scroller axis="x" snap class="opps">
                  <Split class="oppsplit" regions={opponents.map((o) => `o${o}`)} axis="x" label={m.table_resize_cols()} {...split(oppsName)}>
                    {#snippet region(o)}<Seat seat={Number(o.slice(1)) as SeatN} {last} />{/snippet}
                  </Split>
                </Scroller>
              {/if}
            {/snippet}
          </Split>
        {:else}
          <StackPanel {last} />
        {/if}
      {/snippet}
    </Split>
  </div>
{/snippet}

<!-- Your hand and the question, side by side (one under the other when narrow: then your header
     between them, under your hand). -->
{#snippet handRow()}
  <div class="handrow">
    <Split class="handsplit" regions={['hand', 'ask']} axis="x" label={m.table_resize_ask()} {...split('handrow')} turned={split('handrowY')}>
      {#snippet region(id)}
        {#if id === 'ask'}
          <div class="ask"><AskBar /></div>
        {:else if foot && s}
          <div class="hand foot">
            <div class="strip"><Hand seat={handSeat} {last} /></div>
            <div class="mehead"><PlayerHeader seat={me} below /></div>
          </div>
        {:else}
          <div class="hand"><Hand seat={handSeat} {last} /></div>
        {/if}
      {/snippet}
    </Split>
  </div>
{/snippet}

{#snippet sidePanel()}
  <Panel title={side === 'log' ? m.sheet_tab_log() : m.sheet_tab_menu()} onclose={() => (side = null)}>
    {#if side === 'log'}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="spark" title="Life totals (S for the full chart)" onclick={() => (ui.summary = true)}>
        <LifeChart points={game.life} height={46} />
      </div>
      <Log />
    {:else}
      <Settings />
    {/if}
  </Panel>
{/snippet}

<style>
  /* The window, less the device's unsafe edges. A size container named `game`: what is inside sizes
     from it (cqi, cqb, container queries), never from the window. One surface. */
  .game {
    /* A player's pane at least: the header's line (a short pane always has the line:
       PlayerHeader.svelte) and a row of small cards. */
    --pane-floor: 5rem;
    container: game / size;
    block-size: 100dvh;
    display: grid;
    grid-template-rows: minmax(0, 1fr) auto auto;
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
    background: var(--surface-1);
    overflow: hidden;
  }
  /* A wrapper of one region is a block whose content takes its whole (definite) height, never a grid
     of `auto` tracks: those measure their content, and a size container measured at a trial size
     restyles every card in it (web.md §6.4, "What layout must never measure"). Here, the board, the
     hand row, the hand and the question too. */
  .main {
    --side: docked;
    --me-header: pane;
    display: block;
    min-block-size: 0;
  }
  /* A phone held upright: your header under your hand (web.md §6.4, "Phones"). */
  @container game (inline-size < 36rem) {
    .main {
      --me-header: foot;
    }
  }
  .main > :global(.cols) {
    block-size: 100%;
  }
  /* A game too narrow to share its width with the docked panel (three panels' width): the panel is a
     bottom sheet over it (kit/Panel.svelte, the same width), and no region. */
  @container game (inline-size < 66rem) {
    .main {
      --side: sheet;
    }
  }
  .bar {
    container: bar / inline-size;
  }
  .engine {
    block-size: 44cqb;
  }
  /* The top bar over the board and the hand row. */
  .table {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    min-block-size: 0;
    min-inline-size: 0;
  }
  .board {
    container: board / size;
    position: relative;
    display: block;
    min-block-size: 0;
  }
  .board > :global(.boardsplit) {
    block-size: 100%;
  }

  /* The floors: what each region needs at least (web.md §6.4, "The table's regions"). */
  /* The table: a pane's worth beside the panel (never more than the game: alone, it is all of it);
     the panel: its controls and a column of the log. */
  .main :global(.cols) {
    --floor-table: min(100%, 24rem);
    --floor-side: 16rem;
  }
  /* The board: the opponents' and your floors and the handle; the hand row: what the question needs,
     from tokens (its text, a line and a hint on two lines, with the gaps and the row's padding: 6rem;
     and two rows of answers): the main one is never out of sight (measured at every size of /dev/sizes:
     173px needed at most, 180px given); a longer question scrolls the ask bar. Not `min-content`: the
     grid then measured the hand row's content on every layout, a third of the table's style
     recalculation (profiled 2026-11-28). */
  .table :global(.rows) {
    --floor-board: calc(2 * var(--pane-floor) + var(--handle));
    --floor-hand: calc(2 * var(--control-h-l) + 6rem);
  }
  /* A narrow row's two floors (web.md §6.4, "Phones"): the hand, cards about 3.75rem wide (their strip
     7.5rem with its padding), and your header's line (2rem); the ask bar, the question's line (1.25rem)
     and one row of answers, the gap and the padding. */
  .game {
    --hand-y: calc(7.5rem + 2rem);
    --ask-y: calc(var(--control-h-l) + 1.25rem + 10px + 2 * var(--sp-2));
  }
  /* A narrow game: the question under the hand (below), so the row holds both. */
  @container game (inline-size < 36rem) {
    .table :global(.rows) {
      --floor-hand: calc(var(--hand-y) + var(--handle) + var(--ask-y));
    }
  }
  /* A short game (a phone held sideways): the hand row is the question's line and a row of answers
     beside the hand (the ask bar's answers in one row, AskBar.svelte), not two rows of them. */
  @container game (block-size < 30rem) and (inline-size >= 36rem) {
    .table :global(.rows) {
      --floor-hand: calc(var(--ask-y) + 1.5rem);
    }
  }
  /* The players: a pane's worth of width; the stack: a card (the board's unit) and its padding. The
     stack scrolls down (`--stack-axis`, StackPanel.svelte). */
  .board :global(.boardsplit) {
    --floor-players: 20rem;
    --floor-stack: 9rem;
    --stack-axis: y;
  }
  .board :global(.players) {
    --floor-opps: var(--pane-floor);
    --floor-mine: var(--pane-floor);
  }
  /* A board too narrow for a column beside the players (20rem and a stack's 9rem, and room to see the
     battlefields: under 36rem, a phone held upright): the stack is a band under them, one line of
     small cards (StackPanel.svelte), resizable the same. */
  @container board (inline-size < 36rem) {
    /* A floor is along the split's axis: here heights (the players: two panes and their handle). */
    .board :global(.boardsplit) {
      --split-axis: y;
      --floor-players: calc(2 * var(--pane-floor) + var(--handle));
      /* One line: a thumbnail (1.25rem wide: 1.75rem tall) and its padding (StackPanel.svelte). */
      --floor-stack: 2.25rem;
      --stack-axis: x;
    }
  }
  /* Each opponent a readable pane at least (or the whole row, if narrower): beyond that the row
     scrolls, snapping one opponent into view at a time. */
  /* 18rem: the header's line (the name 4.5rem, the life, five zones) and a battlefield to read. */
  .board :global(.oppsplit) {
    --floor: min(100%, 18rem);
    block-size: 100%;
  }
  .board :global(.opps) {
    scroll-marker-group: after;
    anchor-name: --opps;
    container-type: scroll-state;
  }
  .board :global(.oppsplit > .region) {
    scroll-snap-align: start;
  }
  /* A dot per opponent along the row's bottom edge, only while the row scrolls (a scroll-state query). */
  .board :global(.opps::scroll-marker-group) {
    position: absolute;
    position-anchor: --opps;
    left: anchor(left);
    right: anchor(right);
    bottom: anchor(bottom);
    display: flex;
    justify-content: center;
    gap: var(--sp-2);
    padding-block: var(--sp-1);
    pointer-events: none;
  }
  .board :global(.oppsplit > .region::scroll-marker) {
    content: none;
  }
  @container scroll-state(scrollable: inline) {
    .board :global(.oppsplit > .region::scroll-marker) {
      content: '';
    }
  }
  .board :global(.oppsplit > .region::scroll-marker) {
    inline-size: var(--sp-2);
    block-size: var(--sp-2);
    border-radius: 50%;
    background: var(--text-muted);
    pointer-events: auto;
  }
  .board :global(.oppsplit > .region::scroll-marker:target-current) {
    background: var(--accent);
  }

  /* The hand row: the hand (a few cards' width at least) and the question (its longest answer). An
     inline-size container: its query is on width. */
  .handrow {
    container: handrow / inline-size;
    display: block;
    min-block-size: 0;
  }
  .handrow > :global(.handsplit) {
    block-size: 100%;
  }
  /* The hand: a few cards; the question: its answers two to a row (18rem; three wrap to two rows). */
  .handrow :global(.handsplit) {
    --floor-hand: 12rem;
    --floor-ask: 18rem;
  }
  /* A row too narrow for both (the hand's 12rem and the question's 18rem, and a handle: under 36rem):
     the question under the hand, the whole width; floors are heights then. */
  @container handrow (inline-size < 36rem) {
    .handrow :global(.handsplit) {
      --split-axis: y;
      --floor-hand: var(--hand-y);
      --floor-ask: var(--ask-y);
    }
  }
  /* The hand's strip and the ask bar take the whole height inside the padding (the strip, a size
     container, sizes its cards from it in one pass; the ask bar centers its content itself). */
  .hand,
  .ask {
    display: block;
    box-sizing: border-box;
    min-inline-size: 0;
    min-block-size: 0;
    padding: var(--sp-2) var(--sp-3);
  }
  /* Your hand and, under it, your header (a phone held upright): the strip takes what the line leaves
     (a size container sized by flex, not by its cards); the line is a `pane` container of its own,
     so it takes the narrow pane's one-line form (PlayerHeader.svelte). */
  .hand.foot {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    padding-block-end: 0;
  }
  .foot > .strip {
    flex: 1 1 0;
    min-block-size: 0;
  }
  .foot > .mehead {
    container: pane / inline-size;
    flex: none;
  }

  /* Paying a cost: the mana sources outlined. */
  .paying :global(.card.mana-only) {
    box-shadow: 0 0 0 2px var(--accent);
  }
  /* A source with a price (a sacrifice, life, a creature tapped): auto-pay leaves it to the player. */
  .paying :global(.card.mana-only.priced) {
    box-shadow: none;
    outline: 2px dashed var(--accent);
  }
  .empty {
    grid-row: 1 / -1;
    margin: auto;
    inline-size: min(22rem, 100% - 2 * var(--sp-4));
    text-align: center;
    color: var(--text-muted);
  }
  .spinner {
    width: 32px;
    height: 32px;
    margin: 0 auto 10px;
    border-radius: 50%;
    border: 3px solid var(--line);
    border-top-color: var(--accent);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      rotate: 360deg;
    }
  }
  .spark {
    cursor: pointer;
    margin-bottom: 10px;
  }
</style>
