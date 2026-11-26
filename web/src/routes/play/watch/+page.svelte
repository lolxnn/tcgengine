<script lang="ts">
  // Watch mode (docs/architectures/web.md §3): the computer plays every seat, game after game. A
  // reload finds the last watched game, paused at its next decision; only that one is kept, unless
  // the player keeps it. Leaving the page stops watching.
  import { onDestroy, onMount } from 'svelte';
  import App from '../../../App.svelte';
  import { game } from '../../../lib/game.svelte';
  import { saved } from '../../../lib/store/saved.svelte';

  onMount(async () => {
    await game.ready;
    if (game.watch || game.loading) return;
    const last = await saved.lastWatched();
    if (last && (await saved.open(last.id)) === 'ok') return;
    game.startWatch();
  });
  onDestroy(() => game.stopWatch());
</script>

<App />
