<script lang="ts">
  // The landing (docs/architectures/web.md §4.1): what this is, Play, the coverage, and the last
  // games to continue. It never loads the engine: the games come from the game store alone.
  import { resolve } from '$app/paths';
  import { m } from '#lib/paraglide/messages.js';
  import GameRow from '../components/GameRow.svelte';
  import { games } from '../lib/store/games.svelte';

  void games.refresh();
  const recent = $derived(games.list.filter((g) => g.mode !== 'watch' || g.kept).slice(0, 3));
</script>

<svelte:head><title>{m.app_name()}</title></svelte:head>

<div class="scroll">
  <main>
    <h1>{m.app_name()}</h1>
    <p class="tagline">{m.landing_tagline()}</p>
    <nav>
      <a class="go" href={resolve('/play')}><b>{m.landing_play()}</b><span>{m.landing_play_hint()}</span></a>
      <a href={resolve('/decks')}><b>{m.home_decks()}</b><span>{m.home_decks_hint()}</span></a>
      <a href={resolve('/coverage')}><b>{m.landing_coverage()}</b><span>{m.landing_coverage_hint()}</span></a>
    </nav>
    {#if recent.length}
      <h2>{m.landing_continue()}</h2>
      <ul class="games">
        {#each recent as h (h.id)}<GameRow {h} />{/each}
      </ul>
      <a class="all" href={resolve('/play')}>{m.landing_all_games()} →</a>
    {/if}
  </main>
</div>

<style>
  .scroll {
    height: 100dvh;
    overflow-y: auto;
  }
  main {
    max-inline-size: 40rem;
    margin: 0 auto;
    padding-block: clamp(var(--sp-5), 12dvh, 8rem) var(--sp-6);
    padding-inline: max(var(--sp-4), env(safe-area-inset-left), env(safe-area-inset-right));
  }
  h1 {
    margin: 0 0 var(--sp-2);
  }
  h2 {
    margin: var(--sp-5) 0 var(--sp-2);
    font-size: var(--fs-l);
  }
  .tagline {
    color: var(--text-muted);
  }
  /* Side by side while each has room for its line, stacked when not. */
  nav {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(100%, 15rem), 1fr));
    gap: var(--sp-2);
    margin: var(--sp-5) 0;
  }
  nav a {
    display: grid;
    gap: 2px;
    padding: var(--sp-3) var(--sp-4);
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--surface-1);
    color: inherit;
    text-decoration: none;
  }
  nav a:hover {
    border-color: var(--line-strong);
  }
  nav a span {
    color: var(--text-muted);
  }
  .go {
    border-color: var(--accent);
  }
  .games {
    display: grid;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
  }
  .all {
    display: inline-block;
    margin-top: var(--sp-2);
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
</style>
