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
  /* A centered column, padded more as the window grows and never into a device's unsafe edges; a
     container (`page`), so what it holds lays out by the column's width (arch: web.table.pages). */
  .page {
    container: page / inline-size;
    max-inline-size: 54rem;
    margin: 0 auto;
    padding-block: clamp(var(--sp-4), 4vi, var(--sp-5)) var(--sp-6);
    padding-inline: max(var(--sp-4), env(safe-area-inset-left), env(safe-area-inset-right));
  }
  .wide {
    max-inline-size: 80rem;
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
