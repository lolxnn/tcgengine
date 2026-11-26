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
  const columns = $derived(shares.map((x) => `minmax(0, ${x}fr)`).join(' 6px '));
  // The hand shown: yours; at a shared screen, the one of whoever decides now.
  const handSeat = $derived<SeatN>(
    !s || game.remote ? me : s.pending && !game.isComputer(s.pending.decider) ? s.pending.decider : me,
  );

  let field = $state<HTMLElement>();
  let opps = $state<HTMLElement>();
  let side = $state<'log' | 'menu' | null>(null);
  const toggle = (k: 'log' | 'menu') => (side = side === k ? null : k);
</script>

<section
  id="board"
  class="table"
  data-board
  class:paying={!!s?.owed}
  class:bars={!!game.history || (!!game.watch && !game.history)}
  class:engine={ui.engineOpen}
  style:--hand="{table.hand}px"
>
  {#if s}
    <TopBar onlog={() => toggle('log')} onmenu={() => toggle('menu')} />
    <div class="field" bind:this={field} style:grid-template-rows="minmax(0, {table.opp}fr) 6px minmax(0, {1 - table.opp}fr)">
      <div class="opps" bind:this={opps} style:grid-template-columns={columns}>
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
        <StackPanel {last} />
      </div>
    </div>
    <Splitter axis="y" label={m.table_resize_hand()} onmove={(d) => table.moveHand(d)} ondone={() => table.save()} />
    <div class="handrow">
      <Hand seat={handSeat} {last} />
      <AskBar />
    </div>
  {:else if game.loading}
    <div class="empty"><div class="spinner"></div><p>Loading the engine…</p></div>
  {:else}
    <div class="empty"><AskBar /></div>
  {/if}
</section>

{#if side && s}
  <Panel title={side === 'log' ? m.sheet_tab_log() : m.sheet_tab_menu()} onclose={() => (side = null)} width={340}>
    {#if side === 'log'}
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="spark" title="Life totals (S for the full chart)" onclick={() => (ui.summary = true)}>
        <LifeChart points={game.life} width={300} height={46} />
      </div>
      <Log />
    {:else}
      <Settings />
    {/if}
  </Panel>
{/if}

<style>
  .table {
    display: grid;
    grid-template-rows: 44px minmax(0, 1fr) 6px var(--hand);
    height: 100vh;
    height: 100dvh;
    background: var(--surface-0);
    overflow: hidden;
  }
  /* The history or watch bar is fixed at the bottom: the table ends above it. */
  .table.bars {
    height: calc(100dvh - 64px);
  }
  .table.engine {
    height: 56dvh;
  }
  .field {
    display: grid;
    min-height: 0;
  }
  .opps {
    display: grid;
    min-height: 0;
  }
  .mine {
    position: relative;
    display: grid;
    min-height: 0;
  }
  .handrow {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 340px;
    align-items: center;
    gap: 16px;
    padding: 0 14px 0 14px;
    background: var(--surface-1);
    min-height: 0;
    overflow: hidden;
  }
  .handrow > :global(.handstrip) {
    padding-bottom: 8px;
  }
  /* Paying a cost: the mana sources outlined. */
  .paying :global(.card.mana-only) {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .empty {
    grid-row: 1 / -1;
    margin: auto;
    width: 340px;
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
