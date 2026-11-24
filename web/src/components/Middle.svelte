<script lang="ts">
  // Between the two halves: the stack (top resolves first) and exile, floating over the board; on
  // phones, whose log is a sheet, also what happened lately.
  import Card from './Card.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { outcomeText } from '../lib/format';

  let { last }: { last: Set<string> } = $props();
  const s = $derived(game.state!);
  const recent = $derived(game.recent.length ? game.recent : (s.recent ?? []));

  function showExile(ev: MouseEvent) {
    ev.stopPropagation();
    if (ui.compact || ui.touch) {
      ui.openSheet('card', null);
      ui.sheetCards = { title: 'Exile', cards: s.exile };
    } else ui.menu = { x: 260, y: ev.clientY - 160, title: 'Exile', cards: s.exile };
  }
</script>

<div id="middle">
  {#if ui.compact}
  <div class="recent">
    {#if !s.pending}<div class="now over">Game over — {outcomeText(s.outcome)}</div>{/if}
    {#if recent.length}
      {#each recent.slice(0, -1).slice(-2) as r, i (i + r.text)}<div class="before">{r.text}</div>{/each}
      <div class="now">{recent[recent.length - 1].text}</div>
    {:else}
      <div class="before">No actions yet</div>
    {/if}
  </div>
  {/if}
  <button class="chip click exile" data-zone="exile" style:visibility={s.exile.length ? 'visible' : 'hidden'} onclick={showExile}>
    Exile {s.exile.length}
  </button>
  {#if s.stack.length}
    <div class="stack over">
      <span class="hint">Stack{#if s.stack.length > 1}<br />top resolves first{/if}</span>
      <div class="pile">
        {#each s.stack as o, k (o.key)}
          {@const top = k === s.stack.length - 1}
          <Card {o} extra={top ? 'top' : ''} label={top ? 'TOP' : ''} last={last.has(o.id)} />
        {/each}
      </div>
    </div>
  {:else if ui.compact}
    <div class="stack hint">Stack empty</div>
  {/if}
</div>

<style>
  #middle {
    /* A line: what happens must not move the board. */
    border-top: 1px solid var(--line);
    position: relative;
    height: 0;
    z-index: 6;
  }
  .exile {
    position: absolute;
    left: 14px;
    top: 0;
    translate: 0 -50%;
  }
  :global(.compact-shell) .exile {
    position: static;
    translate: none;
  }
  .recent {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .now {
    font-weight: 700;
    font-size: 14px;
  }
  .now,
  .before {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .now.over {
    color: var(--pick);
  }
  :global(.compact-shell) #middle {
    border-bottom: 1px solid var(--line);
    background: rgba(12, 17, 15, 0.85);
    box-sizing: border-box;
    display: flex;
    align-items: center;
    padding: 4px 8px;
    gap: 8px;
    height: 40px;
  }
  :global(.compact-shell) .before {
    display: none;
  }
  :global(.compact-shell) .now {
    font-size: 12px;
  }
  :global(.compact-shell) .pile {
    padding-left: 30px;
  }
  :global(.compact-shell) .pile :global(.card) {
    margin-left: -30px;
  }
  .before {
    color: var(--muted);
    font-size: 12px;
  }
  .stack {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  /* The stack floats over the battlefield instead of stretching the strip. */
  .stack.over {
    position: absolute;
    right: 14px;
    top: 50%;
    translate: 0 -50%;
    z-index: 6;
    padding: 8px 12px;
    border-radius: 12px;
    background: rgba(12, 17, 15, 0.82);
    border: 1px solid var(--line);
    box-shadow: var(--shadow);
    pointer-events: none;
  }
  .stack.over :global(.card) {
    pointer-events: auto;
  }
  .pile {
    display: flex;
    align-items: center;
    padding-left: 44px;
  }
  .pile :global(.card) {
    margin-left: -44px;
  }
  .pile :global(.card.top) {
    box-shadow: 0 0 0 3px var(--pick), 0 0 16px var(--pick);
    z-index: 5;
  }
</style>
