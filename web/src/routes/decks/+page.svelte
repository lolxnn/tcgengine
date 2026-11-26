<script lang="ts">
  // The deck library (docs/architectures/web.md §4.2): your decks as tiles, the presets under them
  // (Copy makes one yours), a new deck, a list imported. A deck opens in the editor (/decks/[id]).
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import EmptyState from '#lib/kit/EmptyState.svelte';
  import Field from '#lib/kit/Field.svelte';
  import Page from '#lib/kit/Page.svelte';
  import TextArea from '#lib/kit/TextArea.svelte';
  import TextInput from '#lib/kit/TextInput.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import DeckTile from '../../components/decks/DeckTile.svelte';
  import { library, PRESET_DECKS } from '../../lib/store/library.svelte';
  import type { Deck } from '../../lib/store/types';

  void library.refresh();

  let query = $state('');
  const match = (d: Deck) => {
    const q = query.trim().toLowerCase();
    return !q || `${d.name} ${d.commanders.join(' ')}`.toLowerCase().includes(q);
  };
  const mine = $derived(library.list.filter(match));
  const presets = $derived(PRESET_DECKS.filter(match));

  const open = (d: Deck) => goto(resolve('/decks/[id]', { id: d.id }));
  async function create() {
    await open(await library.create(m.decks_new()));
  }
  async function copy(d: Deck) {
    await open(await library.copy(d));
  }

  let importing = $state(false);
  let name = $state('');
  let list = $state('');
  async function importList() {
    if (!list.trim()) return;
    const d = await library.create(name || m.decks_import_title(), list);
    importing = false;
    name = list = '';
    await open(d);
  }
</script>

<svelte:head><title>{m.decks_title()} · {m.app_name()}</title></svelte:head>

{#snippet actions()}
  <Button variant="primary" onclick={create}>{m.decks_new()}</Button>
  <Button onclick={() => (importing = true)}>{m.decks_import()}</Button>
{/snippet}

<Page title={m.decks_title()} back={{ href: resolve('/'), label: m.app_name() }} {actions} wide>
  <div class="search"><TextInput search placeholder={m.decks_search()} aria-label={m.decks_search()} bind:value={query} /></div>

  <section>
    <h2>{m.decks_yours()}</h2>
    {#if mine.length}
      <div class="grid">
        {#each mine as d (d.id)}<DeckTile deck={d} />{/each}
      </div>
    {:else if library.loaded && !query}
      <EmptyState title={m.decks_empty()} hint={m.decks_empty_hint()}>
        <Button variant="primary" onclick={create}>{m.decks_new()}</Button>
        <Button onclick={() => (importing = true)}>{m.decks_import()}</Button>
      </EmptyState>
    {/if}
  </section>

  <section>
    <h2>{m.decks_presets()}</h2>
    <p class="hint">{m.decks_presets_hint()}</p>
    <div class="grid">
      {#each presets as d (d.id)}
        <DeckTile deck={d}>
          {#snippet action()}<Button size="s" title={m.decks_copy_title()} onclick={() => copy(d)}>{m.decks_copy()}</Button>{/snippet}
        </DeckTile>
      {/each}
    </div>
  </section>
</Page>

{#if importing}
  <Dialog title={m.decks_import_title()} size="m" onclose={() => (importing = false)}>
    <div class="form">
      <Field label={m.decks_import_name()}><TextInput bind:value={name} /></Field>
      <Field label={m.decks_import_list()} hint={m.decks_import_hint()}>
        <TextArea mono rows={12} bind:value={list} placeholder={'4 Shock\n20 Mountain\n…'} />
      </Field>
    </div>
    {#snippet footer()}
      <Button variant="primary" disabled={!list.trim()} onclick={importList}>{m.decks_import_go()}</Button>
      <Button variant="quiet" onclick={() => (importing = false)}>{m.common_cancel()}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .search {
    max-inline-size: 24rem;
    margin-block-end: var(--sp-4);
  }
  section + section {
    margin-block-start: var(--sp-6);
  }
  h2 {
    margin: 0 0 var(--sp-2);
    font-size: var(--fs-l);
  }
  .hint {
    margin: 0 0 var(--sp-3);
    color: var(--text-muted);
  }
  /* As many tiles across as fit at a readable width, one on a phone. */
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 15rem), 1fr));
    gap: var(--sp-3);
  }
  .form {
    display: grid;
    gap: var(--sp-3);
  }
</style>
