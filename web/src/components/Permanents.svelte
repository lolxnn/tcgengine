<script lang="ts">
  // A row of permanents, each with its Auras and Equipment tucked behind it.
  import Card from './Card.svelte';
  import { game } from '../lib/game.svelte';
  import type { Obj } from '../lib/types';

  let { list, last }: { list: Obj[]; last: Set<string> } = $props();

  const all = $derived(game.state?.battlefield ?? []);
  const attachedHere = (o: Obj) => !!o.attached && all.some((h) => h.id === o.attached);
</script>

<div class="row">
  {#each list.filter((o) => !attachedHere(o)) as h (h.key)}
    {@const atts = all.filter((o) => o.attached === h.id)}
    {#if atts.length}
      <div class="group">
        <Card o={h} extra="host" last={last.has(h.id)} />
        {#each atts as a (a.key)}<Card o={a} extra="attachment" last={last.has(a.id)} />{/each}
      </div>
    {:else}
      <Card o={h} last={last.has(h.id)} />
    {/if}
  {/each}
</div>

<style>
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: flex-start;
    justify-content: center;
    min-height: 20px;
  }
  .group {
    display: flex;
    align-items: flex-start;
  }
  .group :global(.card.attachment) {
    margin-left: -70px;
    margin-top: 18px;
    z-index: 0;
  }
  .group :global(.card.host) {
    z-index: 1;
  }
</style>
