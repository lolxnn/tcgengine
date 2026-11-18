<script lang="ts">
  // Between the two halves: what happened lately, the stack (top resolves first), exile.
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
  <div class="recent">
    {#if !s.pending}<div class="now over">Game over — {outcomeText(s.outcome)}</div>{/if}
    {#if recent.length}
      {#each recent.slice(0, -1).slice(-2) as r, i (i + r.text)}<div class="before">{r.text}</div>{/each}
      <div class="now">{recent[recent.length - 1].text}</div>
    {:else}
      <div class="before">No actions yet</div>
    {/if}
  </div>
  <button class="chip click" data-zone="exile" style:visibility={s.exile.length ? 'visible' : 'hidden'} onclick={showExile}>
    Exile {s.exile.length}
  </button>
  {#if s.stack.length}
    <div class="stack">
      <span class="hint">Stack{#if s.stack.length > 1}<br />top resolves first{/if}</span>
      <div class="pile">
        {#each s.stack as o, k (o.key)}
          {@const top = k === s.stack.length - 1}
          <Card {o} extra={top ? 'top' : ''} label={top ? 'TOP' : ''} last={last.has(o.id)} />
        {/each}
      </div>
    </div>
  {:else}
    <div class="stack hint">Stack empty</div>
  {/if}
</div>

<style>
  #middle {
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    background: rgba(12, 17, 15, 0.85);
    padding: 6px 14px;
    display: flex;
    gap: 16px;
    align-items: center;
    min-height: 58px;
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
  .now.over {
    color: var(--pick);
  }
  :global(.compact-shell) #middle {
    padding: 4px 8px;
    gap: 8px;
    min-height: 40px;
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
