<script lang="ts">
  // Everything under /play: the engine starts loading here, from the component (never a `load`,
  // which a link's preload would run), and lives as long as the tab (lib/play.ts).
  import type { Snippet } from 'svelte';
  import { startPlay } from '../../lib/play';

  let { children }: { children: Snippet } = $props();
  startPlay();
</script>

{@render children()}
