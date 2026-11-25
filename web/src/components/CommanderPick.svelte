<script lang="ts">
  // A deck's commander: chosen among the cards of its list that can be one (903.3), or any card of the
  // pool by name. It's written into the list itself ("Commander: Name"), so it goes wherever the list does.
  import { commandersOf, parseDeck, setCommanders } from '../lib/decks.svelte';
  import { game } from '../lib/game.svelte';

  let { text = $bindable() }: { text: string } = $props();
  const can = $derived(new Set(game.pool.filter((c) => c.commander).map((c) => c.name)));
  const chosen = $derived(commandersOf(text));
  const inDeck = $derived([...parseDeck(text).keys()].filter((n) => can.has(n) || chosen.includes(n)).sort());

  function pick(e: Event) {
    const sel = e.currentTarget as HTMLSelectElement;
    const i = Number(sel.dataset.slot);
    const next = [...chosen];
    if (sel.value) next[i] = sel.value;
    else next.splice(i, 1);
    text = setCommanders(text, [...new Set(next)]);
    sel.value = chosen[i] ?? '';
  }
</script>

{#if inDeck.length || chosen.length}
  <div class="row">
    <span class="hint">♛ Commander</span>
    <!-- A second one only for partners (702.124): the engine says which pairs are legal. -->
    {#each chosen.length ? [0, 1] : [0] as slot (slot)}
      <select data-slot={slot} value={chosen[slot] ?? ''} onchange={pick} title={slot ? 'A second commander (partner, Background)' : 'The commander'}>
        <option value="">{slot ? 'no partner' : 'none (not a Commander game)'}</option>
        {#each inDeck.filter((n) => n === chosen[slot] || !chosen.includes(n)) as n (n)}<option>{n}</option>{/each}
      </select>
    {/each}
  </div>
{/if}

<style>
  .row {
    display: flex;
    gap: 6px;
    align-items: center;
    flex-wrap: wrap;
    margin: 4px 0;
  }
  select {
    max-width: 200px;
  }
</style>
