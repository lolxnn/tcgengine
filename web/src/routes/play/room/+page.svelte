<script lang="ts">
  // An online room (docs/architectures/multiplayer.md): /play/room#room=<id>, the id in the fragment
  // (it reaches no server). The lobby opens from the fragment; the room's history is its own
  // document (net/room.ts), not the game store. (Its own page, on the kit, comes in phase 5.)
  import App from '../../../App.svelte';
</script>

<App />
