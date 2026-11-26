<script lang="ts">
  // What a list shows when it has nothing: what would be here, and the action that adds it.
  //
  //   <EmptyState title={m.games_empty()} hint={m.games_empty_hint()}>{@render startButton()}</EmptyState>
  import type { Snippet } from 'svelte';

  let { title, hint = '', children }: { title: string; hint?: string; children?: Snippet } = $props();
</script>

<div class="empty">
  <p class="title">{title}</p>
  {#if hint}<p class="note">{hint}</p>{/if}
  {#if children}<div class="actions">{@render children()}</div>{/if}
</div>

<style>
  .empty {
    padding: var(--sp-6) var(--sp-4);
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-l);
    text-align: center;
  }
  p {
    margin: 0;
  }
  .title {
    font-size: var(--fs-l);
    font-weight: 700;
  }
  .note {
    margin-top: var(--sp-1);
    color: var(--text-muted);
  }
  .actions {
    display: flex;
    justify-content: center;
    gap: var(--sp-2);
    margin-top: var(--sp-4);
  }
</style>
