<script lang="ts">
  // A bottom sheet (phones): slides up over a dimmed backdrop; the backdrop, the handle or Esc
  // closes it. It never covers the screen fully, so the game stays visible above it.
  import type { Snippet } from 'svelte';
  import { fly, fade } from 'svelte/transition';

  let { title = '', onclose, children, tall = false }: { title?: string; onclose: () => void; children: Snippet; tall?: boolean } = $props();
</script>

<svelte:window onkeydown={(e) => e.key === 'Escape' && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="backdrop" transition:fade={{ duration: 150 }} onclick={onclose}></div>
<div class="sheet" class:tall transition:fly={{ y: 400, duration: 200 }} role="dialog" aria-label={title}>
  <button class="handle" onclick={onclose} aria-label="Close"><span></span></button>
  {#if title}
    <header><b>{title}</b><button class="x" onclick={onclose} aria-label="Close">✕</button></header>
  {/if}
  <div class="body">{@render children()}</div>
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.5);
    z-index: 70;
  }
  .sheet {
    position: fixed;
    left: 0;
    right: 0;
    bottom: 0;
    z-index: 71;
    max-height: 78dvh;
    display: flex;
    flex-direction: column;
    background: var(--panel);
    border-top: 1px solid var(--line);
    border-radius: 16px 16px 0 0;
    box-shadow: 0 -12px 40px rgba(0, 0, 0, 0.6);
    padding-bottom: env(safe-area-inset-bottom);
  }
  .sheet.tall {
    height: 78dvh;
  }
  .handle {
    background: none;
    border: none;
    padding: 8px 0 4px;
    display: grid;
    place-items: center;
  }
  .handle span {
    width: 40px;
    height: 5px;
    border-radius: 3px;
    background: var(--line);
  }
  header {
    display: flex;
    align-items: center;
    padding: 0 14px 8px;
    font-size: 16px;
  }
  header b {
    flex: 1;
  }
  .x {
    min-width: 40px;
    min-height: 40px;
  }
  .body {
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 0 14px 14px;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }
</style>
