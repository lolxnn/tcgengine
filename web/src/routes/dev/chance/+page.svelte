<script lang="ts">
  // What chance decides, played on a mock table with the real code (lib/fx.ts `chance`, arch: web.decisions): a d20 and a d6 rolled, a coin won and lost, who chooses who goes first and who does.
  // Development only (a built server answers 404: hooks.server.ts); its labels stay English.
  import { chances } from '../../../lib/animate';
  import { inFx, makeFx } from '../../../lib/fx';
  import type { Chance, State } from '../../../lib/types';

  let seats = $state(4);
  let speed = $state(1);
  const fx = makeFx(() => speed);
  const play = (list: Chance[]) => chances({ chance: list } as unknown as State, fx);
</script>

<div class="page">
  <div class="bar">
    <button onclick={() => play([{ kind: 'die', player: 0, sides: 20, result: 14 }])}>d20 (Player 1)</button>
    <button onclick={() => play([{ kind: 'die', player: 2, sides: 6, result: 6 }])}>d6 (Player 3)</button>
    <button onclick={() => play([{ kind: 'coin', player: 1, won: true }])}>Coin won</button>
    <button onclick={() => play([{ kind: 'coin', player: 0, won: false }])}>Coin lost</button>
    <button onclick={() => play([{ kind: 'chooser', player: seats - 1 }, { kind: 'first', player: 0 }])}>Who goes first</button>
    <button onclick={() => play([{ kind: 'die', player: 0, sides: 20, result: 3 }, { kind: 'die', player: 1, sides: 20, result: 17 }])}>Two rolls</button>
    <label>Seats <input type="number" min="2" max="6" bind:value={seats} /></label>
    <label>Speed <select bind:value={speed}><option value={1}>1</option><option value={0.25}>¼</option></select></label>
  </div>
  <div class="board" data-board>
    {#each Array(seats) as _, i (i)}
      <div class="seat" class:me={i === 0}>
        <span>Player {i + 1}</span>
        <b data-life={i}>20</b>
      </div>
    {/each}
  </div>
  <div id="banner" {@attach inFx}></div>
</div>

<style>
  .page {
    display: grid;
    grid-template-rows: auto 1fr;
    block-size: 100dvh;
    background: var(--surface-0);
    color: var(--text);
  }
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    padding: var(--sp-2);
    border-block-end: 1px solid var(--line);
  }
  .board {
    display: flex;
    flex-wrap: wrap;
    align-content: space-between;
    justify-content: space-around;
    padding: var(--sp-4);
  }
  .seat {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid var(--line);
    border-radius: 8px;
  }
  .seat.me {
    order: 9;
  }
  .seat b {
    font-size: var(--fs-2xl);
  }
</style>
