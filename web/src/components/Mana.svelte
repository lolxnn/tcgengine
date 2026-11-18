<script lang="ts">
  // Mana symbols: "{2}{G}{G}" as pips.
  let { cost }: { cost: string } = $props();
  const pips = $derived([...cost.matchAll(/\{([^}]+)\}/g)].map((m) => m[1]));
</script>

{#each pips as p, i (i)}<span class="pip {/^\d+$/.test(p) ? 'N' : p.length === 1 ? p : 'N'}">{p}</span>{/each}
