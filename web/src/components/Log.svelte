<script lang="ts">
  // The game log: turns (click one to rewind to it), steps, events; repeats folded ("×7").
  import { game } from '../lib/game.svelte';

  const STEP_NAMES: Record<string, string> = {
    Untap: 'Untap', Upkeep: 'Upkeep', Draw: 'Draw', PrecombatMain: 'Main 1', BeginningOfCombat: 'Beginning of combat',
    DeclareAttackers: 'Attackers', DeclareBlockers: 'Blockers', CombatDamage: 'Damage', EndOfCombat: 'End of combat',
    PostcombatMain: 'Main 2', End: 'End', Cleanup: 'Cleanup',
  };

  let box: HTMLDivElement;
  let filter = $state('');

  const lines = $derived.by(() => {
    const out: { text: string; n: number }[] = [];
    for (const l of game.state?.log ?? []) {
      const last = out[out.length - 1];
      if (last && last.text === l) last.n++;
      else out.push({ text: l, n: 1 });
    }
    const f = filter.trim().toLowerCase();
    return f ? out.filter((l) => l.text.startsWith('—') || l.text.toLowerCase().includes(f)) : out;
  });

  $effect(() => {
    void lines;
    if (box) box.scrollTop = box.scrollHeight;
  });

  function rewindTurn(text: string) {
    const turn = parseInt(text.match(/Turn (\d+)/)?.[1] ?? '0');
    const n = game.tree().nodes.find((x) => x[4] && x[2] === turn);
    if (n) game.rewindTo(n[0]);
    else game.showError('No decision of yours in that turn.');
  }
</script>

<div class="logwrap">
  <input class="filter" placeholder="Filter the log…" bind:value={filter} />
  <div class="log" bind:this={box}>
    {#each lines as l, i (i)}
      {#if l.text.startsWith('—')}
        <button class="turn {/Player 1/.test(l.text) ? 'c0' : 'c1'}" title="Rewind to the start of this turn" onclick={() => rewindTurn(l.text)}>
          {l.text.replace(/—/g, '').trim()}
        </button>
      {:else if STEP_NAMES[l.text]}
        <div class="step">{STEP_NAMES[l.text]}</div>
      {:else}
        <div class="ev">{l.text}{#if l.n > 1} <span class="hint">×{l.n}</span>{/if}</div>
      {/if}
    {/each}
  </div>
</div>

<style>
  .logwrap {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    margin-top: 8px;
    border-top: 1px solid var(--line);
  }
  .filter {
    margin: 6px 10px 2px;
    font-size: 12px;
  }
  .log {
    flex: 1;
    overflow: auto;
    padding: 6px 10px;
    font-size: 12px;
    line-height: 1.45;
  }
  .turn {
    display: block;
    margin-top: 8px;
    font-weight: 700;
    background: none;
    border: none;
    padding: 0;
    text-align: left;
  }
  .turn:hover {
    text-decoration: underline;
  }
  .step {
    color: #5f6b66;
    font-size: 11px;
  }
  .ev {
    color: #cfd5d0;
  }
</style>
