<script lang="ts">
  // A shared replay link (/play/replay#r=…): saved as a game of mode "replay", or found again if it
  // was opened before (by its hash), then shown at its start in history mode on the game's page.
  // The one place navigation creates something (docs/architectures/web.md §1.3): links from
  // outside aren't preloaded, and opening the same link twice finds the same game.
  import { onMount } from 'svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import EmptyState from '#lib/kit/EmptyState.svelte';
  import Page from '#lib/kit/Page.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { game } from '../../../lib/game.svelte';
  import { replayFromHash, replayHash } from '../../../lib/share';
  import { games } from '../../../lib/store/games.svelte';
  import { saved } from '../../../lib/store/saved.svelte';

  let bad = $state(false);

  onMount(async () => {
    const text = await replayFromHash(location.hash);
    if (!text) return void (bad = true);
    await game.ready;
    const source = await replayHash(text);
    const found = await games.bySource(source);
    if (found) return void goto(resolve('/play/g/[id]', { id: found.id }), { replace: true });
    saved.nextSource = source;
    saved.quiet = true;
    if (!game.loadReplay(text) || !saved.id) return void (bad = true);
    game.enterHistory();
    game.seek(0);
    void goto(resolve('/play/g/[id]', { id: saved.id }), { replace: true });
  });
</script>

{#if bad}
  <Page title={m.replay_bad()} back={{ href: resolve('/play'), label: m.gamepage_back() }}>
    <EmptyState title={m.replay_bad()} hint={m.replay_bad_hint()} />
  </Page>
{:else}
  <Page title={m.replay_opening()}><p></p></Page>
{/if}
