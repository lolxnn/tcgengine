<script lang="ts">
  // One deck in the editor (docs/architectures/web.md §4.2): its header (the art that stands for it,
  // its name edited in place, its format, what's wrong with it, its size, whether it's saved), the
  // Import / Export menu (its list as text, to edit, copy or download; a copy; delete), and the
  // editor. It saves as it changes (half a second after the last change, and when leaving). A preset
  // is read-only: "Make a copy" makes it yours.
  import { goto } from '$app/navigation';
  import { page } from '$app/state';
  import { resolve } from '$app/paths';
  import Button from '#lib/kit/Button.svelte';
  import CardImage from '#lib/kit/CardImage.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import EmptyState from '#lib/kit/EmptyState.svelte';
  import Menu, { type MenuItem } from '#lib/kit/Menu.svelte';
  import TextArea from '#lib/kit/TextArea.svelte';
  import { toast } from '#lib/kit/toast.svelte.ts';
  import { m } from '#lib/paraglide/messages.js';
  import DeckEditor from '../../../components/decks/DeckEditor.svelte';
  import { deckFace, deckProblems, poolIndex } from '../../../lib/deckview';
  import { game } from '../../../lib/game.svelte';
  import { cardsOf, isPreset, library, listOf } from '../../../lib/store/library.svelte';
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

  const byName = $derived(poolIndex(game.pool));
  const face = $derived(deck ? deckFace(deck, byName) : undefined);
  const problems = $derived(deck && game.pool.length ? deckProblems(deck, byName) : []);
  const size = $derived(deck ? deck.cards.reduce((a, [, n]) => a + n, 0) : 0);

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
      await navigator.clipboard.writeText(listOf(deck));
      toast.show('The list is copied');
    } catch {
      toast.error('The clipboard is blocked here.', 3000);
    }
  }
  function download() {
    if (!deck) return;
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([listOf(deck)], { type: 'text/plain' }));
    a.download = `${deck.name || 'deck'}.txt`;
    a.click();
    URL.revokeObjectURL(a.href);
  }
  async function remove() {
    if (!deck) return;
    const name = deck.name;
    clearTimeout(timer);
    await library.remove(deck.id);
    toast.show(m.decks_deleted({ name }));
    await goto(resolve('/decks'));
  }
  function clear() {
    if (!deck) return;
    deck.cards = [];
    deck.commanders = [];
    delete deck.sideboard;
    deck.format = 'constructed';
    changed();
  }

  // The list as text: to read, or (one's own deck) to edit and save over the deck.
  let text = $state<string | null>(null);
  function applyText() {
    if (!deck || text === null || readonly) return;
    const parsed = cardsOf(text);
    deck.cards = parsed.cards;
    deck.commanders = parsed.commanders;
    deck.format = parsed.format;
    if (parsed.sideboard) deck.sideboard = parsed.sideboard;
    else delete deck.sideboard;
    text = null;
    changed();
  }

  const items = $derived<MenuItem[]>(
    readonly
      ? [
          { label: 'Make a copy', onselect: copyDeck },
          { label: 'Copy the list', onselect: copyList },
          { label: 'Download as text', onselect: download },
        ]
      : [
          { label: 'Edit as text…', onselect: () => deck && (text = listOf(deck)) },
          { label: 'Copy the list', onselect: copyList },
          { label: 'Download as text', onselect: download },
          'separator',
          { label: 'Duplicate', onselect: copyDeck },
          { label: 'Remove every card', onselect: clear },
          { label: m.decks_delete(), onselect: remove, danger: true },
        ],
  );
</script>

<svelte:head><title>{deck?.name ?? m.decks_title()} · {m.app_name()}</title></svelte:head>

<svelte:window onbeforeunload={() => void (status === 'saving' && save())} />

<div class="page">
  <nav class="top">
    <a class="back" href={resolve('/decks')}>‹ {m.decks_title()}</a>
    <span class="status" aria-live="polite">
      {#if readonly}{m.deck_preset_note()}{:else if status === 'saved'}<i class="dot"></i>{m.deck_saved()}{:else if status === 'saving'}Saving…{/if}
    </span>
  </nav>

  {#if missing}
    <EmptyState title={m.deck_missing()} hint={m.deck_missing_hint()}>
      <Button onclick={() => goto(resolve('/decks'))}>{m.decks_title()}</Button>
    </EmptyState>
  {:else if deck}
    <header>
      <div class="art">
        {#if face}<CardImage img={face.img} name={face.name} text={face.text} />{/if}
      </div>
      <div class="title">
        {#if readonly}
          <h1>{deck.name}</h1>
        {:else}
          <input class="name" aria-label={m.deck_name()} bind:value={deck.name} oninput={changed} spellcheck="false" />
        {/if}
        <p class="facts">
          <b>{deck.commanders.length ? m.decks_commander() : m.decks_constructed()}</b>
          {#if game.pool.length}
            {#if problems.length}
              <span class="warn" title={problems.join('\n')}>⚠ {problems[0]}{problems.length > 1 ? ` (+${problems.length - 1})` : ''}</span>
            {:else}
              <span class="ok">✓ No problems found</span>
            {/if}
          {/if}
          <span>{m.decks_cards({ n: size })}</span>
        </p>
      </div>
      <div class="menu"><Menu label="Import / Export" {items} /></div>
    </header>

    {#if game.loading && !readonly}<p class="note">{m.deck_loading()}</p>{/if}
    <DeckEditor bind:deck {readonly} onchange={changed} />
  {/if}
</div>

{#if text !== null}
  <Dialog title={readonly ? 'The list' : 'Edit as text'} size="m" tall onclose={() => (text = null)}>
    <div class="text">
      <TextArea mono rows={18} readonly={readonly} aria-label="The deck as text" bind:value={text} />
      <p class="note">Lines like "4 Shock"; "Commander: Name"; a "Sideboard" line starts the sideboard.</p>
    </div>
    {#snippet footer()}
      {#if !readonly}<Button variant="primary" onclick={applyText}>Save</Button>{/if}
      <Button variant="quiet" onclick={() => (text = null)}>{m.common_cancel()}</Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  /* The page scrolls as one, in its own box the window's height (the body never scrolls: app.css, for
     the game screen); the editor's add bar sticks under its top. */
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    block-size: 100dvh;
    overflow-y: auto;
    /* No top padding: a sticky bar sticks at the padding's edge, and the deck would show above it. */
    padding: 0 max(var(--sp-4), env(safe-area-inset-left), env(safe-area-inset-right)) max(var(--sp-5), env(safe-area-inset-bottom));
    /* What it holds keeps its height (the box scrolls) rather than shrinking to fit. */
    & > * {
      flex-shrink: 0;
    }
  }
  .top {
    padding-block-start: var(--sp-3);
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--sp-3);
  }
  .back {
    color: var(--text-muted);
    text-decoration: none;
  }
  .back:hover {
    color: var(--text);
  }
  .status {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--text-muted);
    font-size: var(--fs-s);
    text-align: end;
  }
  .dot {
    inline-size: 0.5rem;
    block-size: 0.5rem;
    border-radius: 50%;
    background: var(--ok);
  }
  /* The art, the title and its facts, the menu: one row; on a phone the menu goes under. */
  header {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--sp-2) var(--sp-4);
    padding-block-end: var(--sp-3);
    border-block-end: 1px solid var(--line);
  }
  .art {
    inline-size: clamp(3.5rem, 9vw, 6rem);
  }
  .art:empty {
    aspect-ratio: var(--card-ratio);
    border: 1px dashed var(--line);
    border-radius: var(--radius-m);
  }
  .title {
    display: grid;
    gap: var(--sp-1);
    min-inline-size: 0;
  }
  h1,
  .name {
    margin: 0;
    font-size: clamp(var(--fs-xl), 4vw, 2.25rem);
    font-weight: 700;
    line-height: 1.15;
  }
  h1 {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  /* The name as a heading that can be typed into: a field only when hovered or focused. */
  .name {
    inline-size: 100%;
    padding: 0 var(--sp-1);
    margin-inline-start: calc(-1 * var(--sp-1));
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text);
    font-family: inherit;
  }
  .name:hover {
    border-color: var(--line);
  }
  .name:focus-visible {
    outline: none;
    border-color: var(--accent);
    background: var(--surface-sunken);
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-1) var(--sp-3);
    margin: 0;
    color: var(--text-muted);
  }
  .facts b {
    color: var(--text);
  }
  .ok {
    color: var(--ok);
  }
  .warn {
    min-inline-size: 0;
    color: var(--pick);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  @media (width < 40rem) {
    header {
      grid-template-columns: auto minmax(0, 1fr);
    }
    .menu {
      grid-column: 1 / -1;
      justify-self: start;
    }
  }
  .note {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .text {
    display: grid;
    gap: var(--sp-2);
  }
</style>
