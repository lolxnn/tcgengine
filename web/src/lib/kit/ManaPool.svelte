<script lang="ts">
  // Mana in a pool. `pool` is W U B R G C (the session's order). Two variants:
  // - `symbols`: each kind's symbol as many times as there is of it, up to three; past that, the symbol
  //   and its count;
  // - `counts`: each kind once, with its count past one: the most compact (a player's header, where
  //   it must fit a strip a few symbols wide).
  //
  //   <ManaPool pool={[0, 0, 0, 0, 2, 0]} />            <ManaPool variant="counts" pool={p.pool} />
  import ManaSymbol from './ManaSymbol.svelte';

  let { pool, size = '', variant = 'symbols' }: { pool: number[]; size?: string; variant?: 'symbols' | 'counts' } = $props();
  const KINDS = ['W', 'U', 'B', 'R', 'G', 'C'];
  const held = $derived(KINDS.map((k, i) => [k, pool[i] ?? 0] as const).filter(([, n]) => n > 0));
</script>

{#if held.length}
  <span class="pool {variant}">
    {#each held as [k, n] (k)}
      {#if variant === 'counts'}
        <span class="kind"><ManaSymbol sym={k} {size} />{#if n > 1}<b>{n}</b>{/if}</span>
      {:else if n <= 3}
        {#each { length: n } as _, i (i)}<ManaSymbol sym={k} {size} />{/each}
      {:else}
        <span class="kind"><ManaSymbol sym={k} {size} /><b>×{n}</b></span>
      {/if}
    {/each}
  </span>
{/if}

<style>
  /* Wraps within what it is given (a player's strip is a few symbols wide). */
  .pool {
    display: inline-flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 2px 4px;
    max-inline-size: 100%;
  }
  .kind {
    display: inline-flex;
    align-items: center;
    gap: 1px;
  }
  b {
    font-size: var(--fs-s);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
</style>
