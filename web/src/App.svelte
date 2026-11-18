<script lang="ts">
  // The page: player panels and the decision on the left, the board in the middle, turn, phases
  // and log on the right; panels and dialogs on top. Every state change animates (FLIP).
  import { untrack } from 'svelte';
  import Arrows from './components/Arrows.svelte';
  import Board from './components/Board.svelte';
  import Decision from './components/Decision.svelte';
  import DeckBuilder from './components/DeckBuilder.svelte';
  import EnginePanel from './components/EnginePanel.svelte';
  import Help from './components/Help.svelte';
  import HistoryBar from './components/HistoryBar.svelte';
  import LifeChart from './components/LifeChart.svelte';
  import Log from './components/Log.svelte';
  import NewGame from './components/NewGame.svelte';
  import Overlays from './components/Overlays.svelte';
  import PlayerPanel from './components/PlayerPanel.svelte';
  import Settings from './components/Settings.svelte';
  import Summary from './components/Summary.svelte';
  import TurnPanel from './components/TurnPanel.svelte';
  import { animate, snapshot, type Snapshot } from './lib/animate';
  import { makeFx } from './lib/fx';
  import { game } from './lib/game.svelte';
  import { reducedMotion, settings } from './lib/settings.svelte';
  import { ui } from './lib/ui.svelte';
  import type { State } from './lib/types';

  const fx = makeFx(() => (game.history ? ui.speed : 1));
  let snap: Snapshot | null = null;
  let prev: State | null = null;

  // Before the DOM changes: where everything is. After: animate from there.
  $effect.pre(() => {
    void game.state;
    untrack(() => {
      snap = prev && settings.animations && !reducedMotion ? snapshot(document) : null;
    });
  });
  $effect(() => {
    const s = game.state;
    untrack(() => {
      if (snap && prev && s && prev !== s) animate(document, snap, prev, s, game.history ? ui.speed : 1, fx);
      snap = null;
      prev = s;
    });
  });

  // The game-over summary opens by itself once.
  let shownOver = false;
  $effect(() => {
    const over = !!game.state && !game.state.pending;
    if (over && !shownOver && !game.history) setTimeout(() => (ui.summary = true), 1400);
    shownOver = over;
  });

  function typing(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    return t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable;
  }
  const dialogOpen = () => ui.newGame || !!ui.deckBuilder || ui.help || ui.summary;

  function onKey(e: KeyboardEvent) {
    if (typing(e) || dialogOpen()) return;
    const h = game.history;
    if (h) {
      if (e.key === 'ArrowLeft') game.step(-1);
      else if (e.key === 'ArrowRight') game.step(1);
      else if (e.key === 'Home') game.seek(0);
      else if (e.key === 'End') game.seek(h.steps.length - 1);
      else if (e.key === ' ') game.play(ui.speed);
      else if (e.key === 'Escape' || e.key === 'h') game.exitHistory();
      else return;
      e.preventDefault();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      game.undo(e.shiftKey);
      return;
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    switch (e.key) {
      case ' ': {
        const p = game.state?.pending;
        const o = p?.options.find((x) => x.cat === 'pass' || x.cat === 'done');
        if (o && !game.computerDecides) game.respond(o.i);
        break;
      }
      case 'Escape':
        if (ui.menu) ui.closeMenu();
        else ui.engineOpen = false;
        break;
      case 'd':
        ui.engineOpen = !ui.engineOpen;
        break;
      case 'h':
        game.enterHistory();
        break;
      case 'n':
        ui.newGame = true;
        break;
      case 'b':
        ui.deckBuilder = { seat: 0 };
        break;
      case 's':
        if (game.state) ui.summary = true;
        break;
      case '?':
        ui.help = true;
        break;
      default:
        return;
    }
    e.preventDefault();
  }
</script>

<svelte:window onkeydown={onKey} onclick={() => ui.closeMenu()} />

<div id="app-grid">
  <aside id="left">
    {#if game.state}
      <PlayerPanel seat={game.top} top />
      <Decision />
      <div class="grow"></div>
      <PlayerPanel seat={game.bottom} top={false} />
    {:else}
      <Decision />
      <div class="grow"></div>
    {/if}
    <Settings />
  </aside>
  <Board />
  <aside id="right">
    {#if game.state}
      <TurnPanel />
      <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
      <div class="spark" title="Life totals (S for the full chart)" onclick={() => (ui.summary = true)}>
        <LifeChart points={game.life} width={196} height={46} />
      </div>
      <Log />
    {/if}
  </aside>
</div>

<Arrows />
<Overlays />
{#if ui.engineOpen && game.state && !game.history}<EnginePanel />{/if}
{#if game.history}<HistoryBar />{/if}
{#if ui.newGame}<NewGame />{/if}
{#if ui.deckBuilder}<DeckBuilder />{/if}
{#if ui.summary}<Summary />{/if}
{#if ui.help}<Help />{/if}

<style>
  #app-grid {
    display: grid;
    grid-template-columns: 230px 1fr 220px;
    height: 100vh;
  }
  aside {
    background: var(--panel);
    display: flex;
    flex-direction: column;
    min-height: 0;
    overflow: auto;
  }
  #left {
    border-right: 1px solid var(--line);
  }
  #right {
    border-left: 1px solid var(--line);
  }
  .grow {
    flex: 1;
  }
  .spark {
    margin: 10px 12px 0;
    cursor: pointer;
  }
</style>
