<script lang="ts">
  // Mana symbols: "{2}{G}{G}" as pips; a Phyrexian symbol "{B/P}" in its color, marked Φ.
  let { cost }: { cost: string } = $props();
  const pips = $derived(
    [...cost.matchAll(/\{([^}]+)\}/g)].map((m) => {
      const p = m[1];
      const phyrexian = /^([WUBRG])\/P$/.exec(p);
      if (phyrexian) return { cls: phyrexian[1], text: 'Φ', title: `{${p}}: ${phyrexian[1]} or 2 life` };
      return { cls: /^\d+$/.test(p) || p.length !== 1 ? 'N' : p, text: p, title: `{${p}}` };
    }),
  );
</script>

{#each pips as p, i (i)}<span class="pip {p.cls}" title={p.title}>{p.text}</span>{/each}
