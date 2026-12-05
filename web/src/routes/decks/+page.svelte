<script lang="ts">
  // The deck library (docs/architectures/web.md §4.2): your decks as a list (art, name, format and
  // colors, size, last edited; ⋯ for the rest), searched by name or by a card in them, sorted by last
  // edited or name; the presets under them (Copy makes one yours). New deck opens an empty deck;
  // Import is its shortcut with a list: it asks for the list, then opens the new deck.
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import EmptyState from '#lib/kit/EmptyState.svelte';
  import Field from '#lib/kit/Field.svelte';
  import Select from '#lib/kit/Select.svelte';
  import TextArea from '#lib/kit/TextArea.svelte';
  import TextInput from '#lib/kit/TextInput.svelte';
  import { toast } from '#lib/kit/toast.svelte.ts';
  import { m } from '#lib/paraglide/messages.js';
  import DeckRow from '../../components/decks/DeckRow.svelte';
  import { poolIndex } from '../../lib/deckview';
  import { game } from '../../lib/game.svelte';
  import { library, listOf, PRESET_DECKS } from '../../lib/store/library.svelte';
  import type { Deck } from '../../lib/store/types';

  void library.refresh();

  let query = $state('');
  let sort = $state<'edited' | 'name'>('edited');
  const byName = $derived(poolIndex(game.pool));
  // A deck matches by its name, its commanders, or a card in it.
  const match = (d: Deck) => {
    const q = query.trim().toLowerCase();
    return !q || d.name.toLowerCase().includes(q) || [...d.cards, ...(d.sideboard ?? [])].some(([n]) => n.toLowerCase().includes(q));
  };
  const sorted = (l: Deck[]) => (sort === 'name' ? [...l].sort((a, b) => a.name.localeCompare(b.name)) : l);
  const mine = $derived(sorted(library.list.filter(match)));
  const presets = $derived(PRESET_DECKS.filter(match));

  const open = (d: Deck) => goto(resolve('/decks/[id]', { id: d.id }));
  async function create() {
    await open(await library.create(m.decks_new()));
  }
  async function copy(d: Deck) {
    await open(await library.copy(d));
  }
  async function copyList(d: Deck) {
    try {
      await navigator.clipboard.writeText(listOf(d));
      toast.show('The list is copied');
    } catch {
      toast.error('The clipboard is blocked here.', 3000);
    }
  }
  async function remove(d: Deck) {
    await library.remove(d.id);
    toast.show(m.decks_deleted({ name: d.name }));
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

<div class="scroll">
<div class="page">
  <a class="back" href={resolve('/')}>‹ {m.app_name()}</a>
  <header>
    <h1>{m.decks_title()}</h1>
    <div class="acts">
      <Button onclick={() => (importing = true)}>Import</Button>
      <Button variant="primary" onclick={create}>{m.decks_new()}</Button>
    </div>
  </header>

  <div class="tools">
    <div class="q"><TextInput search placeholder="Search decks or a card in them" aria-label="Search decks or a card in them" bind:value={query} /></div>
    <Select aria-label="Sort" bind:value={sort} options={[['edited', 'Last edited'], ['name', 'Name']]} />
  </div>

  <section class="decks">
    {#if mine.length}
      <ul class="list">
        <li class="head" aria-hidden="true"><span></span><span>Deck</span><span>Format</span><span>Cards</span><span>Edited</span><span></span></li>
        {#each mine as d (d.id)}
          <DeckRow
            deck={d}
            {byName}
            items={[
              { label: 'Open', onselect: () => open(d) },
              { label: 'Duplicate', onselect: () => copy(d) },
              { label: 'Copy the list', onselect: () => copyList(d) },
              'separator',
              { label: m.decks_delete(), onselect: () => remove(d), danger: true },
            ]}
          />
        {/each}
      </ul>
    {:else if library.loaded && !query}
      <EmptyState title={m.decks_empty()} hint={m.decks_empty_hint()}>
        <Button variant="primary" onclick={create}>{m.decks_new()}</Button>
        <Button onclick={() => (importing = true)}>Import</Button>
      </EmptyState>
    {:else if query}
      <p class="hint">No deck of yours matches.</p>
    {/if}
  </section>

  {#if presets.length}
    <section class="decks">
      <h2>{m.decks_presets()}</h2>
      <p class="hint">{m.decks_presets_hint()}</p>
      <ul class="list">
        {#each presets as d (d.id)}
          <DeckRow deck={d} {byName}>
            {#snippet action()}<Button size="s" title={m.decks_copy_title()} onclick={() => copy(d)}>{m.decks_copy()}</Button>{/snippet}
          </DeckRow>
        {/each}
      </ul>
    </section>
  {/if}
</div>
</div>

{#if importing}
  <Dialog title={m.decks_import_title()} size="m" onclose={() => (importing = false)}>
    <div class="form">
      <Field label={m.decks_import_list()} hint={'Lines like "4 Shock"; "Commander: Name" makes it a Commander deck; a "Sideboard" line starts the sideboard.'}>
        <TextArea mono rows={12} bind:value={list} placeholder={'Commander: …\n1 Sol Ring\n…\n\nSideboard\n…'} />
      </Field>
      <Field label={m.decks_import_name()}><TextInput bind:value={name} placeholder={m.decks_import_title()} /></Field>
    </div>
    {#snippet footer()}
      <Button variant="primary" disabled={!list.trim()} onclick={importList}>{m.decks_import_go()}</Button>
      <Button variant="quiet" onclick={() => (importing = false)}>{m.common_cancel()}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  /* The page scrolls in its own box, the window's height (the body never scrolls: app.css, for the
     game screen). Inside, one column as wide as a list reads well. */
  .scroll {
    block-size: 100dvh;
    overflow-y: auto;
  }
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    inline-size: min(100%, 64rem);
    margin-inline: auto;
    padding: var(--sp-4) max(var(--sp-4), env(safe-area-inset-left), env(safe-area-inset-right)) max(var(--sp-6), env(safe-area-inset-bottom));
  }
  .back {
    color: var(--text-muted);
    text-decoration: none;
  }
  .back:hover {
    color: var(--text);
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  h1 {
    margin: 0;
    font-size: clamp(var(--fs-2xl), 5vw, 2.5rem);
  }
  .acts {
    display: flex;
    gap: var(--sp-2);
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-3);
  }
  .q {
    flex: 1 1 16rem;
    max-inline-size: 32rem;
  }
  h2 {
    margin: 0 0 var(--sp-1);
    font-size: var(--fs-l);
  }
  .hint {
    margin: 0 0 var(--sp-2);
    color: var(--text-muted);
  }
  /* The rows' columns: art, name, format, size, date, actions (DeckRow uses them as a subgrid). */
  .decks {
    container: decks / inline-size;
  }
  .list {
    display: grid;
    grid-template-columns: auto minmax(0, 2fr) minmax(0, 1fr) auto auto 3rem;
    column-gap: var(--sp-4);
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .head {
    display: grid;
    grid-template-columns: subgrid;
    grid-column: 1 / -1;
    padding-block: var(--sp-2);
    border-block-end: 1px solid var(--line);
    color: var(--text-muted);
    font-size: var(--fs-s);
    font-weight: 600;
  }
  .head span:nth-child(4),
  .head span:nth-child(5) {
    text-align: end;
  }
  @container decks (inline-size < 36rem) {
    .list {
      grid-template-columns: minmax(0, 1fr) 3rem;
    }
    .head {
      display: none;
    }
  }
  .form {
    display: grid;
    gap: var(--sp-3);
  }
</style>
