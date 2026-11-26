<script lang="ts">
  // The site's shell: the kit's tokens, the toasts, the animation setting. Old links (`/#replay=…`,
  // `/#room=…`, `/#coverage`, from before the routes) are sent to their pages here, in the browser:
  // a fragment never reaches the server.
  import '#lib/kit/tokens.css';
  import '../app.css';
  import { resolve } from '$app/paths';
  import Toaster from '#lib/kit/Toaster.svelte';
  import { getLocale } from '#lib/paraglide/runtime.js';
  import { settings } from '../lib/settings.svelte';
  import type { Snippet } from 'svelte';

  let { children }: { children: Snippet } = $props();

  const old = location.pathname === resolve('/') ? location.hash : '';
  const moved = /^#replay=/.test(old)
    ? resolve('/play/replay') + old
    : /^#room=/.test(old)
      ? resolve('/play/room') + location.search + old
      : old === '#coverage'
        ? resolve('/coverage')
        : null;
  if (moved) location.replace(moved);
  document.documentElement.lang = getLocale();
  // The animation setting scales the kit's motion tokens to nothing.
  $effect(() => {
    document.documentElement.classList.toggle('no-motion', !settings.animations);
  });
</script>

{#if !moved}{@render children()}{/if}
<Toaster />
