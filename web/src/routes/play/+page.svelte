<script lang="ts">
  // Today's whole game screen, as it was (phase 1 of docs/architectures/web.md: nothing else moves).
  import App from '../../App.svelte';
  import { startPlay } from '../../lib/play';

  startPlay();
</script>

<App />
