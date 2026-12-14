<script lang="ts">
  // In a room, when there is something to do: someone disconnected, or the room out of step. (That
  // all is well is a dot on the top bar's room button: TopBar.svelte; arch: web.table.phones.)
  import { ui } from '../lib/ui.svelte';
  import { online } from '../net/online.svelte';

  const others = $derived(online.seats.filter((id) => id !== online.me));
  const away = $derived(others.filter((id) => !online.connected.has(id)));
</script>

{#if online.stage === 'playing' && online.forgery}
  <!-- Said once, quietly: a forged record was refused and nothing of it was played (arch: web.online.history). -->
  <div class="bar">
    <span>{online.forgery}</span>
    <button onclick={() => (online.forgery = '')}>OK</button>
  </div>
{/if}
{#if online.stage === 'playing' && (away.length || online.trouble)}
  <div class="bar bad">
    {#if away.length}
      <button onclick={() => (ui.online = true)} title="The room">
        {online.nameOf(online.seats.indexOf(away[0]))} is disconnected. The game is saved here and waits for them.
      </button>
    {/if}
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
