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
  import Online from './components/Online.svelte';
  import OnlineBar from './components/OnlineBar.svelte';
  import Overlays from './components/Overlays.svelte';
  import ChoiceDialog from './components/ChoiceDialog.svelte';
  import Report from './components/Report.svelte';
  import PlayerPanel from './components/PlayerPanel.svelte';
  import Settings from './components/Settings.svelte';
  import Summary from './components/Summary.svelte';
  import TurnPanel from './components/TurnPanel.svelte';
  import WatchBar from './components/WatchBar.svelte';
  import MobileShell from './components/mobile/MobileShell.svelte';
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

  // The game-over summary opens by itself when a game ends while you play (not when a finished
  // game is loaded or restored).
  let wasPlaying: boolean | null = null;
  $effect(() => {
    const s = game.state;
    const playing = !!s?.pending;
    if (s && !playing && wasPlaying && !game.history && !game.watch) setTimeout(() => (ui.summary = true), 1400);
    wasPlaying = s ? playing : null;
  });
  // A room's link opens the lobby.
  $effect(() => {
    if (!game.loading && /^#room=/.test(location.hash)) untrack(() => (ui.online = true));
  });
  // One dialog at a time: opening the new-game dialog or the deck builder closes the others.
  $effect(() => {
    if (ui.newGame || ui.deckBuilder)
      untrack(() => {
        ui.summary = false;
        ui.help = false;
      });
  });

  let spaceTimer: ReturnType<typeof setTimeout> | undefined;
  function onKeyUp(e: KeyboardEvent) {
    if (e.key !== ' ' || ui.choiceOpen) return;
    if (spaceTimer) {
      clearTimeout(spaceTimer);
      spaceTimer = undefined;
      const p = game.state?.pending;
      const o = p?.options.find((x) => x.cat === 'pass' || x.cat === 'done');
      if (o && !game.locked && !game.history) game.respond(o.i);
    }
  }

  function typing(e: KeyboardEvent) {
    const t = e.target as HTMLElement;
    return t.tagName === 'INPUT' || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || t.isContentEditable;
  }
  const dialogOpen = () => ui.newGame || ui.online || !!ui.deckBuilder || ui.help || ui.summary || ui.choiceOpen || ui.report;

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
    if (game.watch) {
      const keys: Record<string, () => void> = {
        ' ': () => game.pauseWatch(!game.watch!.paused),
        ArrowRight: () => game.stepWatch(),
        n: () => game.nextWatched(),
        Escape: () => game.stopWatch(),
      };
      if (keys[e.key]) {
        keys[e.key]();
        e.preventDefault();
        return;
      }
    }
    switch (e.key) {
      case 'w':
        if (!game.loading && !game.watch) game.startWatch();
        break;
      case ' ':
        // A tap passes (or confirms) once; holding passes to the end of the turn (on key up,
        // so the hold can be told apart).
        if (!e.repeat && !spaceTimer) {
          spaceTimer = setTimeout(() => {
            spaceTimer = undefined;
            game.startPassTurn();
          }, 450);
        }
        break;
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
      case 'r':
        ui.report = true;
        e.preventDefault();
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

<svelte:window onkeydown={onKey} onkeyup={onKeyUp} onclick={() => ui.closeMenu()} />

{#if ui.compact}
  <MobileShell />
{:else}
<div id="app-grid">
  <aside id="left">
    {#if game.state}
      <PlayerPanel seat={game.top} top />
      <div class="decide"><Decision /></div>
      <PlayerPanel seat={game.bottom} top={false} />
    {:else}
      <Decision />
      <div class="grow"></div>
    {/if}
    <Settings />
  </aside>
  <Board />
  <aside id="right" class:open={ui.rightOpen}>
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

{/if}

{#if game.state && !ui.compact}
  <button class="drawer" class:open={ui.rightOpen} onclick={(e) => { e.stopPropagation(); ui.rightOpen = !ui.rightOpen; }} title="Turn, phases and log">
    {ui.rightOpen ? '✕' : `T${game.state.turn} ☰`}
  </button>
{/if}

<Arrows />
<Overlays />
<ChoiceDialog />
{#if ui.report}<Report />{/if}
{#if ui.engineOpen && game.state && !game.history}<EnginePanel />{/if}
{#if game.history && !ui.compact}<HistoryBar />{/if}
{#if game.watch && !game.history}<WatchBar />{/if}
{#if ui.newGame}<NewGame />{/if}
{#if ui.online}<Online />{/if}
<OnlineBar />
{#if ui.deckBuilder}<DeckBuilder />{/if}
{#if ui.summary}<Summary />{/if}
{#if ui.help}<Help />{/if}

<style>
  #app-grid {
    display: grid;
    grid-template-columns: var(--left-w) 1fr var(--right-w);
    height: 100vh;
  }
  aside {
    background: var(--panel);
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow-x: hidden;
    overflow-y: auto;
    scrollbar-width: none;
  }
  #left > :global(*:not(.decide)) {
    flex-shrink: 0;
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
  /* The space between the two players, whatever the decision needs: it scrolls inside. */
  .decide {
    flex: 1 1 0;
    min-height: 190px;
    display: flex;
    flex-direction: column;
    overflow-y: auto;
    scrollbar-width: none;
  }
  .decide > :global(*) {
    flex-shrink: 0;
  }
  .drawer {
    display: none;
  }
  @media (max-width: 1180px) {
    #right {
      position: fixed;
      right: 0;
      top: 0;
      bottom: 0;
      width: 260px;
      z-index: 35;
      translate: 100% 0;
      transition: translate 0.2s ease;
      box-shadow: var(--shadow);
    }
    #right.open {
      translate: 0 0;
    }
    .drawer.open {
      right: 270px;
    }
    .drawer {
      display: block;
      position: fixed;
      right: 10px;
      top: 10px;
      transition: right 0.2s ease;
      z-index: 36;
      font-weight: 700;
      border-color: var(--pick);
    }
  }
  .spark {
    margin: 10px 12px 0;
    cursor: pointer;
  }
</style>
