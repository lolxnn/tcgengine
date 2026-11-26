<script lang="ts">
  // A page outside a game: a way back, its title, its actions, its content, in one readable column.
  //
  //   <Page title={m.games_title()} back={{ href: resolve('/'), label: m.app_name() }} {actions}>…</Page>
  import type { Snippet } from 'svelte';

  let {
    title,
    back,
    actions,
    wide = false,
    children,
  }: {
    title: string;
    /** Where "back" goes, and what it is called. */
    back?: { href: string; label: string };
    actions?: Snippet;
    /** A wider column (a gallery). */
    wide?: boolean;
    children: Snippet;
  } = $props();
</script>

<div class="scroll">
  <main class="page" class:wide>
    {#if back}<a class="back" href={back.href}>← {back.label}</a>{/if}
    <header>
      <h1>{title}</h1>
      {#if actions}<div class="actions">{@render actions()}</div>{/if}
    </header>
    {@render children()}
  </main>
</div>

<style>
  /* The body doesn't scroll (the game screen fills it): a page scrolls itself. */
  .scroll {
    height: 100dvh;
    overflow-y: auto;
  }
  .page {
    max-width: 860px;
    margin: 0 auto;
    padding: var(--sp-5) var(--sp-4) var(--sp-6);
  }
  .wide {
    max-width: 1280px;
  }
  .back {
    display: inline-block;
    margin-bottom: var(--sp-3);
    color: var(--text-muted);
    text-decoration: none;
    font-size: var(--fs-s);
  }
  .back:hover {
    color: var(--text);
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    margin-bottom: var(--sp-4);
  }
  h1 {
    margin: 0;
    font-size: var(--fs-2xl);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
</style>
