<script lang="ts">
  // The battlefield column: the top player's hand and half, the middle, the bottom player's.
  import BoardHalf from './BoardHalf.svelte';
  import HandStrip from './HandStrip.svelte';
  import Middle from './Middle.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';

  // The last action's objects pulse.
  const last = $derived(new Set(game.state?.recent?.at(-1)?.ids ?? []));

  // The height left for the two halves: the board's less both hands (HandStrip.svelte's heights;
  // hidden hands are shorter), the divider and the history bar's room.
  let height = $state(800);
  let hands = $state([128, 142]);
  const room = $derived(height - hands[0] - hands[1] - 1 - (game.history ? 64 : 0));
</script>

<section id="board" data-board bind:clientHeight={height} class:history={!!game.history && !ui.compact} class:engine={ui.engineOpen && !ui.compact} class:paying={!!game.state?.owed} class:watching={!!game.watch && !game.history && !ui.compact}>
  {#if game.state}
    <HandStrip seat={game.top} top {last} bind:height={hands[0]} />
    <BoardHalf seat={game.top} top {last} room={room / 2} />
    <Middle {last} />
    <BoardHalf seat={game.bottom} top={false} {last} room={room / 2} />
    <HandStrip seat={game.bottom} top={false} {last} bind:height={hands[1]} />
  {:else if game.loading}
    <div class="empty"><div class="spinner"></div><p class="hint">Loading the engine…</p></div>
  {:else}
    <div class="empty">
      <h1>tcg-engine</h1>
      <p class="hint">A deterministic Magic rules engine, running in this page.</p>
      <button class="big" onclick={() => (ui.newGame = true)}>New game</button>
      <button onclick={() => game.startWatch()}>Watch games 👁</button>
    </div>
  {/if}
</section>

<style>
  #board {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    overflow-x: hidden;
    overflow-y: auto;
    /* No scrollbar (the wheel scrolls): a card in flight must not narrow the board. */
    scrollbar-width: none;
  }
  #board >:global(*) {
    flex-shrink: 0;
    /* The rows fit the board (the hand overlaps, permanents shrink) instead of widening it. */
    min-width: 0;
    max-width: 100%;
  }
  #board.paying :global(.card.mana-only) {
    box-shadow: 0 0 0 3px #7ee08a, 0 0 18px rgba(126, 224, 138, 0.7);
    animation: srcglow 1s ease-in-out infinite alternate;
  }
  @keyframes srcglow {
    to {
      box-shadow: 0 0 0 3px #7ee08a, 0 0 6px rgba(126, 224, 138, 0.3);
    }
  }
  /* The engine panel takes the bottom 44% of the screen: the board scrolls above it. */
  #board.engine {
    padding-bottom: 44vh;
  }
  #board.history {
    padding-bottom: 64px;
  }
  /* The watch bar's room: the board itself is shorter, so the hand stays above the bar. */
  #board.watching {
    margin-bottom: 48px;
  }
  .empty {
    margin: auto;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
  }
  h1 {
    font-size: 40px;
    letter-spacing: 0.2em;
    text-transform: uppercase;
    margin: 0;
    background: linear-gradient(90deg, var(--p0), var(--p1));
    -webkit-background-clip: text;
    background-clip: text;
    color: transparent;
  }
  .big {
    font-size: 16px;
    padding: 10px 26px;
    background: #4d3c17;
    border-color: var(--p0);
    font-weight: 700;
  }
  .spinner {
    width: 36px;
    height: 36px;
    border-radius: 50%;
    border: 3px solid var(--line);
    border-top-color: var(--pick);
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      rotate: 360deg;
    }
  }
</style>
