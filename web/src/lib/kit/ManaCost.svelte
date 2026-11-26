<script lang="ts">
  // A cost as printed: "{2}{G}{G}" as its symbols, in a row. `size` as for ManaSymbol.
  //
  //   <ManaCost cost="{1}{U}{U}" />
  import ManaSymbol from './ManaSymbol.svelte';

  let { cost, size = '' }: { cost: string; size?: string } = $props();
  const syms = $derived([...cost.matchAll(/\{([^}]+)\}/g)].map((m) => m[1]));
</script>

<span class="cost">{#each syms as s, i (i)}<ManaSymbol sym={s} {size} />{/each}</span>

<style>
  .cost {
    display: inline-flex;
    align-items: center;
    gap: 1px;
  }
</style>
