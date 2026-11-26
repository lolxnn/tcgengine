<script lang="ts">
  // Text from the engine or a card (an action's label, a log line, rules text) with its symbols
  // drawn as symbols: "{T}: Add {G}." shows the tap and green mana icons (ManaSymbol), each sized to
  // the text around it. Everything else stays text.
  //
  //   <SymbolText text={o.label} />
  import ManaSymbol from './ManaSymbol.svelte';

  let { text }: { text: string } = $props();

  // Text and symbols, in order (odd parts are what was between braces).
  const parts = $derived((text ?? '').split(/\{([^}]+)\}/));
</script>

{#each parts as p, i (i)}{#if i % 2}<ManaSymbol sym={p} />{:else}{p}{/if}{/each}
