<script lang="ts">
  // Everything under /decks: the engine starts loading (the card pool is its), as under /play, from
  // the component, never a `load` (lib/play.ts).
  import type { Snippet } from 'svelte';
  import { startPlay } from '../../lib/play';

  let { children }: { children: Snippet } = $props();
  startPlay();
</script>

{@render children()}
