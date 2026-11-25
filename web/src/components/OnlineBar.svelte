<script lang="ts">
  // While in a room: who is connected, and what to do when the game is in trouble.
  import { ui } from '../lib/ui.svelte';
  import { online } from '../net/online.svelte';

  const others = $derived(online.seats.filter((id) => id !== online.me));
  const away = $derived(others.filter((id) => !online.connected.has(id)));
</script>

{#if online.stage === 'playing'}
  <div class="bar" class:bad={!!online.trouble || away.length > 0}>
    <button onclick={() => (ui.online = true)} title="The room">
      {#if away.length}
        {online.nameOf(online.seats.indexOf(away[0]))} is disconnected. The game is saved here and waits for them.
      {:else}
        Online
      {/if}
    </button>
    {#if online.trouble}
      <span>{online.trouble}</span>
      <button onclick={() => online.rewindBy(1)}>Rewind one answer, for everyone</button>
      <button onclick={() => online.rewindBy(10)}>Rewind ten</button>
    {/if}
  </div>
{/if}

<style>
  .bar {
    position: fixed;
    left: 50%;
    top: 6px;
    translate: -50% 0;
    z-index: 40;
    display: flex;
    gap: 8px;
    align-items: center;
    font-size: 12px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 2px 8px;
  }
  .bar.bad {
    border-color: var(--atk);
  }
</style>
