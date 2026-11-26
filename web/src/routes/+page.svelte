<script lang="ts">
  // The landing, a placeholder until it lists games and decks (docs/architectures/web.md §4.1). It
  // never loads the engine.
  import { resolve } from '$app/paths';
  import { m } from '#lib/paraglide/messages.js';
</script>

<svelte:head><title>{m.app_name()}</title></svelte:head>

<main>
  <h1>{m.app_name()}</h1>
  <p class="tagline">{m.landing_tagline()}</p>
  <nav>
    <a class="go" href={resolve('/play')}><b>{m.landing_play()}</b><span>{m.landing_play_hint()}</span></a>
    <a href={resolve('/coverage')}><b>{m.landing_coverage()}</b><span>{m.landing_coverage_hint()}</span></a>
  </nav>
  <p class="soon">{m.landing_decks_soon()}</p>
</main>

<style>
  main {
    max-width: 40rem;
    margin: 0 auto;
    padding: 12vh 16px 32px;
  }
  h1 {
    margin: 0 0 8px;
  }
  .tagline,
  .soon {
    color: var(--muted);
  }
  nav {
    display: grid;
    gap: 10px;
    margin: 28px 0;
  }
  a {
    display: grid;
    gap: 2px;
    padding: 14px 16px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel);
    color: inherit;
    text-decoration: none;
  }
  a:hover {
    border-color: var(--muted);
  }
  a span {
    color: var(--muted);
  }
  .go {
    border-color: var(--p0);
  }
</style>
