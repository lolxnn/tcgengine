<script lang="ts">
  // The games (docs/architectures/web.md §4.3): the saved ones to resume, a new one, watch mode,
  // online, a replay file to import. (The one-screen setup comes in phase 5; New game is still the
  // dialog.) Links from before the routes (/play#room=…, /play#replay=…) go to their pages.
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import EmptyState from '#lib/kit/EmptyState.svelte';
  import Page from '#lib/kit/Page.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import GameRow from '../../components/GameRow.svelte';
  import NewGame from '../../components/NewGame.svelte';
  import Online from '../../components/Online.svelte';
  import { game } from '../../lib/game.svelte';
  import { games } from '../../lib/store/games.svelte';
  import { saved } from '../../lib/store/saved.svelte';
  import { ui } from '../../lib/ui.svelte';

  const hash = location.hash;
  if (/^#room=/.test(hash)) void goto(`${resolve('/play/room')}${location.search}${hash}`, { replace: true });
  else if (/^#(r|replay)=/.test(hash)) void goto(`${resolve('/play/replay')}${hash}`, { replace: true });

  void games.refresh();
  // A watched game is listed only when it was kept.
  const shown = $derived(games.list.filter((g) => g.mode !== 'watch' || g.kept));

  let file = $state<HTMLInputElement>();
  async function importReplay() {
    const f = file?.files?.[0];
    if (!f) return;
    const text = await f.text();
    if (file) file.value = '';
    game.loadReplay(text);
  }
</script>

<svelte:head><title>{m.games_title()} · {m.app_name()}</title></svelte:head>

{#snippet actions()}
  <Button variant="primary" disabled={game.loading} onclick={() => (ui.newGame = true)}>{m.games_new()}</Button>
  <Button disabled={game.loading} onclick={() => goto(resolve('/play/watch'))}>{m.games_watch()}</Button>
  <Button disabled={game.loading} onclick={() => (ui.online = true)}>{m.games_online()}</Button>
  <Button variant="quiet" disabled={game.loading} onclick={() => file?.click()}>{m.games_import()}</Button>
  <input bind:this={file} type="file" accept=".tcgreplay,.txt,text/plain" hidden onchange={importReplay} />
{/snippet}

<Page title={m.games_title()} back={{ href: resolve('/'), label: m.app_name() }} {actions}>
  {#if game.loading}<p class="muted">{m.games_loading()}</p>{/if}
  {#if game.error && !game.state}<p class="error">{game.error}</p>{/if}
  {#if games.loaded && !shown.length}
    <EmptyState title={m.games_empty()} hint={m.games_empty_hint()}>
      <Button variant="primary" disabled={game.loading} onclick={() => (ui.newGame = true)}>{m.games_new()}</Button>
    </EmptyState>
  {:else}
    <ul class="list">
      {#each shown as h (h.id)}<GameRow {h} build={saved.build} actions />{/each}
    </ul>
  {/if}
</Page>

{#if ui.newGame}<NewGame />{/if}
{#if ui.online}<Online />{/if}

<style>
  .list {
    display: grid;
    gap: var(--sp-2);
    margin: 0;
    padding: 0;
  }
  .muted {
    color: var(--text-muted);
  }
  .error {
    color: var(--danger);
  }
</style>
