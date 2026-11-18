<script lang="ts">
  // The popover menu (several actions of one card, a graveyard or exile), the card preview, the
  // banner and errors.
  import Card from './Card.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';

  let menuEl = $state<HTMLDivElement>();
  let zoomEl = $state<HTMLDivElement>();
  const menuTop = $derived(ui.menu && menuEl ? Math.max(8, Math.min(ui.menu.y, innerHeight - menuEl.offsetHeight - 10)) : (ui.menu?.y ?? 0));
  const zoomTop = $derived(ui.zoom && zoomEl ? Math.max(8, Math.min(innerHeight - zoomEl.offsetHeight - 8, ui.zoom.top - 100)) : 0);
</script>

{#if ui.menu}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="menu" bind:this={menuEl} style:left="{ui.menu.x}px" style:top="{menuTop}px" onclick={(e) => e.stopPropagation()}>
    {#if ui.menu.title}<b>{ui.menu.title}</b>{/if}
    {#each ui.menu.options ?? [] as o (o.i)}
      <button
        onclick={() => {
          ui.closeMenu();
          game.respond(o.i);
        }}>{o.label}</button
      >
    {/each}
    {#if ui.menu.cards}
      <div class="cards">
        {#each ui.menu.cards as o (o.key)}<Card {o} />{:else}<span class="hint">empty</span>{/each}
      </div>
    {/if}
  </div>
{/if}

{#if ui.zoom}
  <div class="zoom" bind:this={zoomEl} style:left={ui.zoom.left ? 'auto' : '240px'} style:right={ui.zoom.left ? '232px' : 'auto'} style:top="{zoomTop}px">
    {#if ui.zoom.img}<img src={ui.zoom.img} alt={ui.zoom.name} />{:else}<b>{ui.zoom.name}</b>{/if}
    {#if ui.zoom.text}<pre>{ui.zoom.text}</pre>{/if}
  </div>
{/if}

<div id="banner"></div>

{#if game.error}
  <button class="error" onclick={() => game.showError('')}>{game.error}</button>
{/if}

<style>
  .menu {
    position: fixed;
    z-index: 40;
    display: flex;
    flex-direction: column;
    gap: 4px;
    background: var(--panel2);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 8px;
    box-shadow: var(--shadow);
    max-width: 400px;
  }
  .menu button {
    text-align: left;
  }
  .cards {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    max-width: 380px;
    max-height: 60vh;
    overflow: auto;
    --card-w: 80px;
    --card-h: 111px;
  }
  .zoom {
    position: fixed;
    pointer-events: none;
    z-index: 30;
    width: 290px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 14px;
    padding: 6px;
    box-shadow: var(--shadow);
  }
  .zoom img {
    width: 100%;
    border-radius: 11px;
    display: block;
  }
  .zoom pre {
    white-space: pre-wrap;
    margin: 6px 2px 2px;
    font: 12px/1.4 system-ui, sans-serif;
  }
  :global(#banner) {
    position: fixed;
    left: 230px;
    right: 220px;
    top: 42%;
    z-index: 26;
    pointer-events: none;
    text-align: center;
    display: none;
    font-size: 40px;
    font-weight: 900;
    letter-spacing: 0.22em;
    text-transform: uppercase;
  }
  :global(#banner span) {
    padding: 10px 40px;
    border-radius: 12px;
    background: rgba(8, 10, 10, 0.85);
    box-shadow: 0 0 40px currentColor;
    border: 2px solid currentColor;
  }
  .error {
    position: fixed;
    left: 50%;
    top: 12px;
    transform: translateX(-50%);
    background: #5c1d17;
    border: 1px solid #c0493d;
    color: #ffd9d4;
    padding: 8px 14px;
    border-radius: 8px;
    z-index: 60;
    max-width: 80vw;
  }
</style>
