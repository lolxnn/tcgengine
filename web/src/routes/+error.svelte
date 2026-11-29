<script lang="ts">
  // What went wrong (hooks.client.ts logs it whole, with its stack): the status and the message, so a
  // screenshot or a report says what broke; then the way back. Saved games are in this browser's
  // database, untouched by a page's error. A game's page that broke offers that game as a file: a
  // reload reopens it at the same answer, which may break again, and the file is what reproduces it.
  import { page } from '$app/state';
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import EmptyState from '#lib/kit/EmptyState.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { games } from '../lib/store/games.svelte';

  const gameId = $derived(page.route.id === '/play/g/[id]' ? (page.params.id ?? '') : '');

  async function download() {
    const text = await games.replayText(gameId);
    if (!text) return;
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([text], { type: 'text/plain' }));
    a.download = `game-${gameId}-crash.tcgreplay`;
    a.click();
    // (Revoked once the download has started: at once, some browsers cancel it.)
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  }
</script>

<svelte:head><title>{m.error_title({ status: page.status })}</title></svelte:head>

<main>
  <EmptyState title={m.error_title({ status: page.status })} hint={page.error?.message ?? ''}>
    {#if gameId}<Button variant="primary" onclick={download}>{m.error_download()}</Button>{/if}
    <Button variant={gameId ? 'secondary' : 'primary'} onclick={() => location.reload()}>{m.error_reload()}</Button>
    <Button onclick={() => location.assign(resolve('/play'))}>{m.error_games()}</Button>
  </EmptyState>
  <p class="note">{gameId ? m.error_note_game() : m.error_note()}</p>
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
