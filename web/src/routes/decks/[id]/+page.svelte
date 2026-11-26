<script lang="ts">
  // One deck in the editor (docs/architectures/web.md §4.2): its name, the editor, and what can be
  // done with the deck (copy its list, copy the deck, delete it). It saves as it changes (half a
  // second after the last change, and when leaving). A preset is read-only: "Copy" makes it yours.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import EmptyState from '#lib/kit/EmptyState.svelte';
  import TextInput from '#lib/kit/TextInput.svelte';
  import { toast } from '#lib/kit/toast.svelte.ts';
  import { m } from '#lib/paraglide/messages.js';
  import DeckEditor from '../../../components/decks/DeckEditor.svelte';
  import { game } from '../../../lib/game.svelte';
  import { isPreset, library, textOf } from '../../../lib/store/library.svelte';
  import type { Deck } from '../../../lib/store/types';

  let deck = $state<Deck | null>(null);
  let missing = $state(false);
  let status = $state<'' | 'saving' | 'saved'>('');
  const readonly = $derived(!!deck && isPreset(deck.id));

  $effect(() => {
    const id = page.params.id ?? '';
    void library.get(id).then((d) => {
      deck = d ? structuredClone(d) : null;
      missing = !d;
    });
  });

  let timer: ReturnType<typeof setTimeout> | undefined;
  function changed() {
    if (!deck || readonly) return;
    status = 'saving';
    clearTimeout(timer);
    timer = setTimeout(save, 500);
  }
  async function save() {
    clearTimeout(timer);
    if (!deck || readonly) return;
    await library.save(deck);
    status = 'saved';
  }
  // Leaving the page (or the tab) saves what is pending.
  $effect(() => () => void (status === 'saving' && save()));

  async function copyDeck() {
    if (!deck) return;
    await save();
    const d = await library.copy(deck);
    await goto(resolve('/decks/[id]', { id: d.id }));
  }
  async function copyList() {
    if (!deck) return;
    try {
      await navigator.clipboard.writeText(textOf(deck));
      toast.show('The list is copied');
    } catch {
      toast.error('The clipboard is blocked here.', 3000);
    }
  }
  async function remove() {
    if (!deck) return;
    const name = deck.name;
    clearTimeout(timer);
    await library.remove(deck.id);
    toast.show(m.decks_deleted({ name }));
    await goto(resolve('/decks'));
  }
</script>

<svelte:head><title>{deck?.name ?? m.decks_title()} · {m.app_name()}</title></svelte:head>

<svelte:window onbeforeunload={() => void (status === 'saving' && save())} />

<div class="page">
  <header>
    <a class="back" href={resolve('/decks')}>← {m.decks_title()}</a>
    {#if deck}
      <div class="name">
        {#if readonly}
          <h1>{deck.name}</h1>
        {:else}
          <TextInput aria-label={m.deck_name()} bind:value={deck.name} oninput={changed} />
        {/if}
      </div>
      <span class="status" aria-live="polite">{status === 'saved' ? m.deck_saved() : status === 'saving' ? '…' : ''}</span>
      <div class="acts">
        <Button size="s" onclick={copyList}>Copy list</Button>
        <Button size="s" variant={readonly ? 'primary' : 'secondary'} title={m.decks_copy_title()} onclick={copyDeck}>{m.decks_copy()}</Button>
        {#if !readonly}<Button size="s" variant="danger" onclick={remove}>{m.decks_delete()}</Button>{/if}
      </div>
    {/if}
  </header>
  {#if readonly}<p class="note">{m.deck_preset_note()}</p>{/if}

  <main>
    {#if missing}
      <EmptyState title={m.deck_missing()} hint={m.deck_missing_hint()}>
        <Button onclick={() => goto(resolve('/decks'))}>{m.decks_title()}</Button>
      </EmptyState>
    {:else if deck}
      {#if game.loading && !readonly}<p class="note">{m.deck_loading()}</p>{/if}
      <DeckEditor bind:deck {readonly} onchange={changed} />
    {/if}
  </main>
</div>

<style>
  /* The window, the editor filling what the header leaves (it scrolls its own panes). */
  .page {
    block-size: 100dvh;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3) max(var(--sp-3), env(safe-area-inset-left), env(safe-area-inset-right)) max(var(--sp-3), env(safe-area-inset-bottom));
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
  }
  .back {
    color: var(--text-muted);
    text-decoration: none;
    font-size: var(--fs-s);
  }
  .back:hover {
    color: var(--text);
  }
  .name {
    flex: 1 1 14rem;
    min-inline-size: 0;
    max-inline-size: 28rem;
  }
  h1 {
    margin: 0;
    font-size: var(--fs-xl);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .status {
    min-inline-size: 4ch;
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    margin-inline-start: auto;
  }
  .note {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  main {
    flex: 1;
    min-block-size: 0;
  }
</style>
