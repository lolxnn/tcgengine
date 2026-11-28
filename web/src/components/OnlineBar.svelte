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
    {#if away.length && online.unreachable}
      <span>{online.unreachableText}</span>
    {/if}
    {#if online.trouble}
      <span>{online.trouble}</span>
      <button onclick={() => online.rewindBy(1)}>Rewind one answer, for everyone</button>
      <button onclick={() => online.rewindBy(10)}>Rewind ten</button>
    {/if}
  </div>
{/if}

<style>
  /* A line of the top bar (TopBar.svelte), in flow under it: it wraps, it covers nothing. */
  .bar {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-2);
    align-items: center;
    justify-content: center;
    padding: var(--sp-1) var(--sp-3);
    font-size: var(--fs-s);
    background: var(--panel);
    border-top: 1px solid var(--line);
  }
  .bar.bad {
    background: var(--danger-surface);
    border-top-color: var(--atk);
  }
</style>
