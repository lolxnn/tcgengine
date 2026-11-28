<script lang="ts">
  // What went wrong (hooks.client.ts logs it whole, with its stack): the status and the message, so a
  // screenshot or a report says what broke; then the way back. Saved games are in this browser's
  // database, untouched by a page's error.
  import { page } from '$app/state';
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import EmptyState from '#lib/kit/EmptyState.svelte';
  import { m } from '#lib/paraglide/messages.js';
</script>

<svelte:head><title>{m.error_title({ status: page.status })}</title></svelte:head>

<main>
  <EmptyState title={m.error_title({ status: page.status })} hint={page.error?.message ?? ''}>
    <Button variant="primary" onclick={() => location.reload()}>{m.error_reload()}</Button>
    <Button onclick={() => location.assign(resolve('/play'))}>{m.error_games()}</Button>
  </EmptyState>
  <p class="note">{m.error_note()}</p>
</main>

<style>
  main {
    max-inline-size: 40rem;
    margin: 0 auto;
    padding: var(--sp-6) var(--sp-4);
  }
  .note {
    margin-top: var(--sp-3);
    color: var(--text-muted);
    font-size: var(--fs-s);
    text-align: center;
  }
</style>
