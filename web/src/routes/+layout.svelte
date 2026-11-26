<script lang="ts">
  // The site's shell. Old links (`/#replay=…`, `/#room=…`, `/#coverage`, from before the routes) are
  // sent to their pages here, in the browser: a fragment never reaches the server.
  import '../app.css';
  import { resolve } from '$app/paths';
  import { getLocale } from '#lib/paraglide/runtime.js';
  import type { Snippet } from 'svelte';

  let { children }: { children: Snippet } = $props();

  const old = location.pathname === resolve('/') ? location.hash : '';
  const moved = /^#(replay|room)=/.test(old) ? resolve('/play') + old : old === '#coverage' ? resolve('/coverage') : null;
  if (moved) location.replace(moved);
  document.documentElement.lang = getLocale();
</script>

{#if !moved}{@render children()}{/if}
