<script lang="ts">
  // Mana in a pool: each kind's symbol, as many times as there is of it, up to three; past that, the
  // symbol and its count. `pool` is W U B R G C (the session's order).
  //
  //   <ManaPool pool={[0, 0, 0, 0, 2, 0]} />
  import ManaSymbol from './ManaSymbol.svelte';

  let { pool, size = '' }: { pool: number[]; size?: string } = $props();
  const KINDS = ['W', 'U', 'B', 'R', 'G', 'C'];
  const held = $derived(KINDS.map((k, i) => [k, pool[i] ?? 0] as const).filter(([, n]) => n > 0));
</script>

{#if held.length}
  <span class="pool">
    {#each held as [k, n] (k)}
      {#if n <= 3}
        {#each { length: n } as _, i (i)}<ManaSymbol sym={k} {size} />{/each}
      {:else}
        <span class="many"><ManaSymbol sym={k} {size} />×{n}</span>
      {/if}
    {/each}
  </span>
{/if}

<style>
  .pool {
    display: inline-flex;
    align-items: center;
    gap: 2px;
  }
  .many {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    margin-right: 4px;
    font-size: var(--fs-s);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
</style>
