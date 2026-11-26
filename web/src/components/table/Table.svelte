<script lang="ts">
  // The game screen (docs/architectures/web.md §6): the whole window is the table. The top bar;
  // the opponents across the top in panes side by side; you below; your hand and what is asked
  // at the bottom. Every border between panes is a handle (lib/table: kept in this browser), and
  // everything inside a pane is sized from it. The log and the menu open in a side panel.
  //
  // The animations and effects find things by data attributes: `[data-board]` around the table,
  // `[data-key]`/`[data-id]` on cards, `[data-zone]` on zones, `[data-life]` on life totals.
  import { m } from '#lib/paraglide/messages.js';
  import Panel from '#lib/kit/Panel.svelte';
  import Splitter from '#lib/kit/Splitter.svelte';
  import AskBar from './AskBar.svelte';
  import Hand from './Hand.svelte';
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
  import { table } from '../../lib/table.svelte';
  import { ui } from '../../lib/ui.svelte';
  import type { Seat as SeatN } from '../../lib/types';

  const s = $derived(game.state);
  // The last action's objects pulse.
  const last = $derived(new Set(s?.recent?.at(-1)?.ids ?? []));
  const me = $derived(game.bottom);
  const opponents = $derived(s ? (s.players.map((_, i) => i as SeatN).filter((i) => i !== me)) : []);
  const shares = $derived(table.shares(opponents.length));
  // Each opponent's share of the row (its handles), but never narrower than a readable pane: when
  // they can't all have that, the row scrolls, one opponent per view (web.md §6.4).
  const columns = $derived(shares.map((x) => `minmax(min(100%, 22rem), ${x}fr)`).join(' var(--handle) '));
  // The hand shown: yours; at a shared screen, the one of whoever decides now.
  const handSeat = $derived<SeatN>(
    !s || game.remote ? me : s.pending && !game.isComputer(s.pending.decider) ? s.pending.decider : me,
  );

  let height = $state(0);
  let field = $state<HTMLElement>();
  let opps = $state<HTMLElement>();
  let side = $state<'log' | 'menu' | null>(null);
  const toggle = (k: 'log' | 'menu') => (side = side === k ? null : k);
</script>

<!-- The game's grid (web.md §6.4): the top bar; the board, and a docked panel beside it when one is
     open; the hand's handle and row; history's or watching's bar; the engine. Only the board gives
     way. The grid is a size container: everything in it sizes from it, not from the window. -->
<div class="game" class:docked={!!side && !!s} style:--hand={table.hand} bind:clientHeight={height}>
<section
  id="board"
  class="table"
  data-board
  class:paying={!!s?.owed}
>
  {#if s}
    <TopBar onlog={() => toggle('log')} onmenu={() => toggle('menu')} />
    <div class="field" bind:this={field} style:grid-template-rows="minmax(0, {table.opp}fr) var(--handle) minmax(0, {1 - table.opp}fr)">
      <div class="opps" class:many={opponents.length > 1} bind:this={opps} style:grid-template-columns={columns}>
        {#each opponents as seat, i (seat)}
          {#if i}
            <Splitter
              axis="x"
              label={m.table_resize_cols()}
              onmove={(d) => table.moveColumn(opponents.length, i - 1, d, opps?.clientWidth ?? 1000)}
              ondone={() => table.save()}
            />
          {/if}
          <Seat {seat} {last} />
        {/each}
      </div>
      <Splitter axis="y" label={m.table_resize_rows()} onmove={(d) => table.moveOpponents(d, field?.clientHeight ?? 800)} ondone={() => table.save()} />
      <div class="mine">
        <Seat seat={me} mine {last} />
      </div>
      <StackPanel {last} />
    </div>
    <Splitter axis="y" label={m.table_resize_hand()} onmove={(d) => table.moveHand(d, height || 800)} ondone={() => table.save()} />
    <!-- The hand and the question side by side while both have room for their content, the
         question under the hand when not: the row wraps by itself. -->
    <div class="handrow">
      <div class="hand"><Hand seat={handSeat} {last} /></div>
      <div class="ask"><AskBar /></div>
    </div>
  {:else if game.loading}
    <div class="empty"><div class="spinner"></div><p>Loading the engine…</p></div>
  {:else}
    <div class="empty"><AskBar /></div>
  {/if}
</section>

{#if side && s}
  <div class="side">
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
  </div>
{/if}

<!-- History's and watching's bars, and the engine: rows of the grid, never over it. -->
{#if s && game.history}
  <div class="bar"><HistoryBar /></div>
{:else if s && game.watch}
  <div class="bar"><WatchBar /></div>
{/if}
{#if ui.engineOpen && s && !game.history}
  <div class="engine"><EnginePanel /></div>
{/if}
</div>

<style>
  /* The window, less the device's unsafe edges. A size container named `game`: what is inside
     sizes from it (cqi, cqb, container queries), never from the window. */
  .game {
    container: game / size;
    block-size: 100dvh;
    display: grid;
    grid-template:
      'table side' minmax(0, 1fr)
      'bar   bar' auto
      'engine engine' auto
      / minmax(0, 1fr) auto;
    padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
    background: var(--surface-0);
    overflow: hidden;
  }
  /* The top bar, the board (it gives way), the hand's handle and row (as tall as the hand's share
     of the game, more if the question wraps under it). */
  .table {
    grid-area: table;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr) auto auto;
    min-block-size: 0;
    min-inline-size: 0;
  }
  /* A docked panel: beside the table, the table giving it room (its cards shrink by their own
     containers). Where the game is too narrow to share, the panel is a bottom sheet instead
     (kit/Panel.svelte asks its container). */
  .side {
    grid-area: side;
    display: grid;
    min-block-size: 0;
  }
  .bar {
    grid-area: bar;
    container: bar / inline-size;
  }
  .engine {
    grid-area: engine;
    block-size: 44cqb;
  }
  /* The board: a size container (`board`) for what floats on it (the stack). */
  .field {
    container: board / size;
    position: relative;
    display: grid;
    min-height: 0;
  }
  /* The opponents side by side; when the board can't give each a readable pane, the row scrolls
     sideways, snapping one opponent into view at a time, with a dot per opponent where the browser
     draws scroll markers (`::scroll-marker`; elsewhere the row simply scrolls). */
  .opps {
    display: grid;
    min-height: 0;
    overflow-x: auto;
    overscroll-behavior-x: contain;
    scroll-snap-type: x mandatory;
    scrollbar-width: none;
  }
  .opps > :global(.pane) {
    scroll-snap-align: start;
  }
  .opps.many {
    scroll-marker-group: after;
    anchor-name: --opps;
  }
  /* The dots along the bottom edge of the opponents' row (anchored to it). */
  .opps.many::scroll-marker-group {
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
  /* A dot per opponent only while the row scrolls (a scroll-state container query: every opponent
     in view needs no dots). */
  .opps.many {
    container-type: scroll-state;
  }
  .opps.many > :global(.pane)::scroll-marker {
    content: none;
  }
  @container scroll-state(scrollable: inline) {
    .opps.many > :global(.pane)::scroll-marker {
      content: '';
    }
  }
  .opps.many > :global(.pane)::scroll-marker {
    inline-size: var(--sp-2);
    block-size: var(--sp-2);
    border-radius: 50%;
    background: var(--text-muted);
    pointer-events: auto;
  }
  .opps.many > :global(.pane)::scroll-marker:target-current {
    background: var(--accent);
  }
  .mine {
    position: relative;
    display: grid;
    min-height: 0;
  }
  /* The hand takes what the question leaves; when the row can't hold both at their content's
     least (the hand's few cards, the question's longest button), the question wraps under the
     hand, the whole width. The hand is a share of the game's height (its handle). */
  .handrow {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: var(--sp-2) var(--sp-4);
    padding: var(--sp-2) var(--sp-3) var(--sp-2);
    background: var(--surface-1);
    min-block-size: 0;
    overflow: hidden;
  }
  /* The question keeps its own width (room for its answers on one line); the hand takes the rest,
     down to a few cards' width, below which the question goes under it. */
  .hand {
    flex: 1 1 18rem;
    min-inline-size: 0;
    block-size: max(5.5rem, var(--hand) * 100cqb);
  }
  .ask {
    flex: 0 1 26rem;
    min-inline-size: 0;
  }
  /* Paying a cost: the mana sources outlined. */
  .paying :global(.card.mana-only) {
    box-shadow: 0 0 0 2px var(--accent);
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
