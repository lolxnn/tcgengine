<script lang="ts">
  // One item of a list: its main line (a link when `href` is given: the whole row opens it), lines
  // under it, a mark at the start (a color), and actions at the end that don't open it.
  //
  //   <ListRow href={url} title="Turn 7" meta={['Player 2 to act', '2 minutes ago']} mark="var(--seat-1)">…</ListRow>
  import type { Snippet } from 'svelte';

  let {
    title,
    href = '',
    meta = [],
    mark = '',
    badge = '',
    actions,
    children,
  }: {
    title: string;
    href?: string;
    /** Short facts, shown in a row under the title. */
    meta?: string[];
    /** A color at the start of the row (a seat, a state). */
    mark?: string;
    /** A word set apart next to the title (a mode, a warning). */
    badge?: string;
    actions?: Snippet;
    /** More under the title (a summary). */
    children?: Snippet;
  } = $props();
</script>

<li class="row" style:--mark={mark || 'transparent'}>
  <div class="main">
    <div class="line">
      {#if href}<a class="title" {href}>{title}</a>{:else}<span class="title">{title}</span>{/if}
      {#if badge}<span class="tag">{badge}</span>{/if}
    </div>
    {#if meta.length}<div class="meta">{#each meta as x, i (i)}<span>{x}</span>{/each}</div>{/if}
    {#if children}<div class="more">{@render children()}</div>{/if}
  </div>
  {#if actions}<div class="actions">{@render actions()}</div>{/if}
</li>

<style>
  .row {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    padding: var(--sp-3) var(--sp-4);
    border: 1px solid var(--line);
    border-left: 3px solid var(--mark);
    border-radius: var(--radius-m);
    background: var(--surface-1);
    list-style: none;
  }
  .row:has(.title:hover) {
    border-color: var(--line-strong);
    border-left-color: var(--mark);
  }
  .main {
    flex: 1;
    min-width: 0;
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    flex-wrap: wrap;
  }
  .title {
    color: var(--text);
    font-weight: 700;
    font-size: var(--fs-l);
    text-decoration: none;
  }
  /* The whole row opens it; the actions stay above. */
  a.title::after {
    content: '';
    position: absolute;
    inset: 0;
  }
  /* Not `.badge`: app.css styles that class globally (the board's badges) until it is gone. */
  .tag {
    padding: 1px var(--sp-2);
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    color: var(--text-muted);
    font-size: var(--fs-xs);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-3);
    margin-top: var(--sp-1);
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .more {
    margin-top: var(--sp-2);
  }
  .actions {
    position: relative;
    display: flex;
    gap: var(--sp-1);
  }
</style>
