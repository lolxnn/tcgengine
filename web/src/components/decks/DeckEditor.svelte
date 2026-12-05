<script lang="ts">
  // The deck editor (docs/architectures/web.md §4.2): the deck is the screen. Cards come in through
  // the add bar ("4 Lightning Bolt": only what's searched shows, never the whole pool), into the main
  // deck or the sideboard; the commanders sit above the rest. The deck shows as stacks, a grid or a
  // list, grouped by mana value, type or color, at the card size chosen. A card opens its sheet (its
  // count, sideboard, commander); on a mouse, its quick buttons show over it, and a right click takes
  // one out. It edits `deck` in place and calls `onchange`; the page saves.
  import CardImage from '#lib/kit/CardImage.svelte';
  import CardStack from '#lib/kit/CardStack.svelte';
  import Button from '#lib/kit/Button.svelte';
  import Dialog from '#lib/kit/Dialog.svelte';
  import ManaCost from '#lib/kit/ManaCost.svelte';
  import ManaSymbol from '#lib/kit/ManaSymbol.svelte';
  import Menu from '#lib/kit/Menu.svelte';
  import SearchBox from '#lib/kit/SearchBox.svelte';
  import SegmentedControl from '#lib/kit/SegmentedControl.svelte';
  import Select from '#lib/kit/Select.svelte';
  import { BASICS, BASIC_NAMES, canPair, deckStats, groupCards, parseAdd, partnerAbilities, poolIndex, searchPool, type Entry, type GroupBy } from '../../lib/deckview';
  import { game } from '../../lib/game.svelte';
  import type { Deck } from '../../lib/store/types';
  import { preview } from '#lib/kit/preview.ts';
  import { ui } from '../../lib/ui.svelte';
  import type { PoolCard } from '../../lib/types';

  let { deck = $bindable(), readonly = false, onchange }: { deck: Deck; readonly?: boolean; onchange?: () => void } = $props();

  type Board = 'main' | 'side';
  type Layout = 'stacks' | 'grid' | 'list';

  // The view is the player's, kept across decks and visits.
  const saved = (k: string, d: string) => (typeof localStorage !== 'undefined' && localStorage.getItem(`deck-view-${k}`)) || d;
  let layout = $state<Layout>(saved('layout', 'stacks') as Layout);
  let group = $state<GroupBy>(saved('group', 'mv') as GroupBy);
  let cardW = $state(Number(saved('size', '9')));
  $effect(() => {
    try {
      localStorage.setItem('deck-view-layout', layout);
      localStorage.setItem('deck-view-group', group);
      localStorage.setItem('deck-view-size', String(cardW));
    } catch {
      // Private mode: the view isn't kept.
    }
  });

  let to = $state<Board>('main');
  let query = $state('');
  /** The editor's width: stacks need room, a narrow one shows the grid instead. */
  let width = $state(1000);
  const narrow = $derived(width < 640);
  const shown = $derived<Layout>(layout === 'stacks' && narrow ? 'grid' : layout);

  const byName = $derived(poolIndex(game.pool));
  const main = $derived(new Map(deck.cards));
  const side = $derived(new Map(deck.sideboard ?? []));
  const leaders = $derived(deck.commanders.filter((c) => main.get(c)));
  const identity = $derived(leaders.length ? new Set(leaders.flatMap((c) => [...(byName.get(c)?.identity ?? '')])) : null);
  // The commanders show in their slots, not again in the groups.
  const rest = $derived<[string, number][]>(deck.cards.map(([n, k]): [string, number] => [n, leaders.includes(n) ? k - 1 : k]));
  const groups = $derived(groupCards(rest, byName, group));
  const sideEntries = $derived(groupCards(deck.sideboard ?? [], byName, 'none')[0]?.entries ?? []);
  const stats = $derived(deckStats(deck.cards, byName));
  const total = $derived(deck.cards.reduce((a, [, n]) => a + n, 0));
  const sideTotal = $derived((deck.sideboard ?? []).reduce((a, [, n]) => a + n, 0));
  // The empty slot: with no commander, any card of the deck that can be one (903.3); with one, the
  // second slot only if its partner ability allows one, offering the cards that pair with it (702.124).
  const first = $derived(leaders.length === 1 ? byName.get(leaders[0]) : undefined);
  const pairable = $derived(!!first && partnerAbilities(first).length > 0);
  const inDeck = $derived(deck.cards.map(([n]) => byName.get(n)).filter((c): c is PoolCard => !!c && !leaders.includes(c.name)));
  const eligible = $derived(leaders.length === 0 ? inDeck.filter((c) => c.commander) : first ? inDeck.filter((c) => canPair(first, c)) : []);
  /** It can be made a commander: by itself, or beside the one there is. */
  const leadable = (c: PoolCard | undefined) => !!c && (c.commander || (!!first && canPair(first, c)));

  const add = $derived(parseAdd(query));
  // Outside the commanders' colors, a card can't go in the main deck (903.5c); the sideboard takes any.
  const found = $derived(
    searchPool(game.pool, add.q, 60)
      .filter((c) => to === 'side' || identity === null || [...c.identity].every((x) => identity.has(x)))
      .slice(0, 40),
  );

  const limitOf = (n: string) => (BASIC_NAMES.has(n) ? 99 : leaders.length ? 1 : 4);

  function setBoard(b: Board, m: Map<string, number>) {
    const list = [...m].filter(([, n]) => n > 0);
    if (b === 'main') {
      deck.cards = list;
      deck.commanders = deck.commanders.filter((c) => m.get(c));
      deck.format = deck.commanders.length ? 'commander' : 'constructed';
    } else if (list.length) deck.sideboard = list;
    else delete deck.sideboard;
    onchange?.();
  }
  function change(name: string, d: number, b: Board = 'main') {
    if (readonly) return;
    const m = new Map(b === 'main' ? main : side);
    const now = m.get(name) ?? 0;
    // A commander stays in the deck while it's the commander.
    const floor = b === 'main' && leaders.includes(name) ? 1 : 0;
    m.set(name, Math.max(floor, Math.min(b === 'main' ? limitOf(name) : 99, now + d)));
    setBoard(b, m);
  }
  function move(name: string, from: Board) {
    if (readonly) return;
    change(name, -1, from);
    change(name, 1, from === 'main' ? 'side' : 'main');
  }
  function removeAll(name: string, b: Board) {
    if (readonly) return;
    if (b === 'main' && leaders.includes(name)) lead(name);
    const m = new Map(b === 'main' ? new Map(deck.cards) : side);
    m.delete(name);
    setBoard(b, m);
  }
  // 903.3: one commander, or two whose partner abilities allow it (702.124): a card that pairs with
  // the commander joins it; any other takes its place.
  function lead(name: string) {
    if (readonly) return;
    const c = byName.get(name);
    deck.commanders = leaders.includes(name) ? leaders.filter((x) => x !== name) : first && c && canPair(first, c) ? [first.name, name] : [name];
    if (!main.get(name)) deck.cards = [...deck.cards, [name, 1]];
    deck.format = deck.commanders.length ? 'commander' : 'constructed';
    onchange?.();
  }
  function picked(c: PoolCard) {
    change(c.name, add.n, to);
    query = '';
  }
  // Fill to 60 (Commander: 100) with basic lands, in proportion to the colored mana symbols.
  function fillBasics() {
    const m = new Map(main);
    for (const b of BASIC_NAMES) m.delete(b);
    const missing = (leaders.length ? 100 : 60) - [...m.values()].reduce((a, b) => a + b, 0);
    const sum = Object.values(stats.pips).reduce((a, b) => a + b, 0);
    if (missing <= 0) return setBoard('main', m);
    if (!sum) return game.showError('No colored mana symbols: add some spells first.');
    const shares = Object.entries(stats.pips)
      .filter(([, v]) => v > 0)
      .map(([c, v]) => ({ c, n: Math.floor((v / sum) * missing), r: (v / sum) * missing }));
    let left = missing - shares.reduce((a, s) => a + s.n, 0);
    for (const s of [...shares].sort((a, b) => b.r - b.n - (a.r - a.n))) if (left-- > 0) s.n++;
    for (const s of shares) if (s.n) m.set(BASICS[s.c], s.n);
    setBoard('main', m);
  }

  /** The card whose sheet is open. */
  let sheet = $state<{ name: string; board: Board } | null>(null);
  const sheetCard = $derived(sheet ? byName.get(sheet.name) : undefined);
  const sheetCount = $derived(sheet ? ((sheet.board === 'main' ? main : side).get(sheet.name) ?? 0) : 0);
  $effect(() => {
    if (sheet && !sheetCount) sheet = null;
  });

  const zc = (e: Pick<Entry, 'name' | 'card'>) => (e.card ? { id: e.name, name: e.name, img: e.card.img, text: e.card.text } : null);
  const fine = $derived(!ui.touch && !ui.compact);
</script>

{#snippet card(e: Entry, b: Board)}
  <div class="slot" class:fine>
    <button
      type="button"
      class="hit"
      aria-label="{e.name}, {e.count}{b === 'side' ? ' in the sideboard' : ''}"
      onclick={() => (sheet = { name: e.name, board: b })}
      oncontextmenu={(ev) => {
        if (!fine || readonly) return;
        ev.preventDefault();
        change(e.name, -1, b);
      }}
    >
      <CardImage img={e.card?.img} name={e.name} types={e.card?.types} text={e.card?.text}>
        {#if e.count > 1}<span class="count" aria-hidden="true">{e.count}</span>{/if}
      </CardImage>
    </button>
    {#if fine && !readonly}
      <div class="quick">
        <button type="button" aria-label="One less {e.name}" onclick={() => change(e.name, -1, b)}>−</button>
        <button type="button" aria-label="One more {e.name}" onclick={() => change(e.name, 1, b)}>+</button>
      </div>
    {/if}
  </div>
{/snippet}

{#snippet line(e: Entry, b: Board)}
  <div class="line">
    {#if !readonly}<button type="button" class="pm" aria-label="One less {e.name}" onclick={() => change(e.name, -1, b)}>−</button>{/if}
    <b class="k">{e.count}</b>
    {#if !readonly}<button type="button" class="pm" aria-label="One more {e.name}" onclick={() => change(e.name, 1, b)}>+</button>{/if}
    <button type="button" class="nm" class:bad={!e.card && !BASIC_NAMES.has(e.name)} onclick={() => (sheet = { name: e.name, board: b })} {@attach preview(zc(e))}>{e.name}</button>
    <span class="cost"><ManaCost cost={e.card?.cost ?? ''} /></span>
  </div>
{/snippet}

{#snippet section(label: string, count: number, entries: Entry[], b: Board)}
  <section class="group">
    <h3>{label} <span>{count}</span></h3>
    {#if shown === 'stacks'}
      <CardStack>{#each entries as e (e.name)}{@render card(e, b)}{/each}</CardStack>
    {:else if shown === 'grid'}
      <div class="grid">{#each entries as e (e.name)}{@render card(e, b)}{/each}</div>
    {:else}
      <div class="rows">{#each entries as e (e.name)}{@render line(e, b)}{/each}</div>
    {/if}
  </section>
{/snippet}

<div class="editor" bind:clientWidth={width} style:--card-w="{cardW}rem">
  <div class="bar">
    {#if !readonly}
      <div class="add">
        <SearchBox
          bind:value={query}
          items={found}
          key={(c) => c.name}
          onpick={picked}
          label="Add a card"
          placeholder={game.pool.length ? 'Add a card, e.g. 4 Lightning Bolt' : 'Loading the cards…'}
          empty={game.pool.length ? 'No playable card by that name' : ''}
        >
          {#snippet row(c: PoolCard)}
            {@const n = (to === 'main' ? main : side).get(c.name) ?? 0}
            <div class="hitrow" {@attach preview({ id: c.name, name: c.name, img: c.img, text: c.text })}>
              <span class="thumb"><CardImage img={c.img} name={c.name} preview={false} /></span>
              <span class="what"><b>{add.n > 1 ? `${add.n} × ` : ''}{c.name}</b><small>{c.types}{c.subtypes ? ` — ${c.subtypes}` : ''}</small></span>
              {#if n}<span class="have">{n} in</span>{/if}
              <ManaCost cost={c.cost} />
            </div>
          {/snippet}
        </SearchBox>
      </div>
      <SegmentedControl label="Add to" bind:value={to} options={[['main', 'Main'], ['side', 'Sideboard']]} />
    {/if}
    <span class="grow"></span>
    <SegmentedControl label="Layout" size="s" bind:value={layout} options={[['stacks', 'Stacks'], ['grid', 'Grid'], ['list', 'List']]} />
    <Select aria-label="Group by" bind:value={group} options={[['mv', 'By mana value'], ['type', 'By type'], ['color', 'By color'], ['none', 'No groups']]} />
    {#if shown !== 'list'}<input class="size" type="range" min="5" max="12" step="0.5" aria-label="Card size" bind:value={cardW} />{/if}
  </div>

  <div class="stats">
    <span><b>{stats.creatures}</b> creatures</span>
    <span><b>{stats.spells}</b> spells</span>
    <span><b>{stats.lands}</b> lands</span>
    {#each Object.entries(stats.pips).filter(([, v]) => v) as [c, v] (c)}<span class="pip"><ManaSymbol sym={c} size="1rem" /><b>{v}</b></span>{/each}
    <span class="grow"></span>
    {#if !readonly}<Button size="s" variant="quiet" onclick={fillBasics} title="Fill to {leaders.length ? 100 : 60} with basic lands, in proportion to the colored mana symbols">Fill with basics</Button>{/if}
  </div>

  <div class="body">
    <div class="leaders">
      {#each leaders as c (c)}
        {@const pc = byName.get(c)}
        <div class="leader">
          {@render card({ name: c, count: 1, card: pc }, 'main')}
          <span class="role">Commander</span>
        </div>
      {/each}
      {#if !readonly && (leaders.length === 0 || pairable)}
        <div class="empty-slot">
          <span class="role">{leaders.length ? 'Partner' : 'No commander'}</span>
          {#if eligible.length}
            <Menu label={leaders.length ? 'Add a partner' : 'Choose'} align="start" items={eligible.map((c) => ({ label: c.name, onselect: () => lead(c.name) }))} />
          {:else}
            <small>{leaders.length ? 'None in the deck pairs with it: add one' : 'A legendary creature from the deck: add one'}</small>
          {/if}
        </div>
      {/if}
    </div>

    <div class="cards" class:columns={shown === 'stacks'} class:flow={shown === 'list'}>
      {#each groups as g (g.key)}
        {@render section(g.label, g.count, g.entries, 'main')}
      {:else}
        <p class="hint">{readonly ? 'No cards.' : 'Empty: search above to add cards.'}</p>
      {/each}
      {#if sideEntries.length || to === 'side'}
        <div class="sideboard">
          {@render section('Sideboard', sideTotal, sideEntries, 'side')}
        </div>
      {/if}
    </div>
  </div>
  <p class="sr" aria-live="polite">{total} cards</p>
</div>

{#if sheet}
  {@const s = sheet}
  <Dialog title={s.name} size="s" onclose={() => (sheet = null)}>
    <div class="sheet">
      <div class="big"><CardImage img={sheetCard?.img} name={s.name} types={sheetCard?.types} text={sheetCard?.text} preview={false} /></div>
      <div class="acts">
        <p class="where">{s.board === 'main' ? (leaders.includes(s.name) ? 'Commander' : 'Main deck') : 'Sideboard'}</p>
        {#if !readonly}
          <div class="count">
            <Button onclick={() => change(s.name, -1, s.board)} aria-label="One less">−</Button>
            <b>{sheetCount}</b>
            <Button onclick={() => change(s.name, 1, s.board)} aria-label="One more">+</Button>
          </div>
          {#if !(s.board === 'main' && leaders.includes(s.name))}
            <Button wide onclick={() => (move(s.name, s.board), (sheet = null))}>{s.board === 'main' ? 'To sideboard' : 'To main deck'}</Button>
          {/if}
          {#if s.board === 'main' && (leadable(sheetCard) || leaders.includes(s.name))}
            <Button wide onclick={() => lead(s.name)}>{leaders.includes(s.name) ? 'Not commander' : 'Commander'}</Button>
          {/if}
          <Button wide variant="danger" onclick={() => (removeAll(s.name, s.board), (sheet = null))}>Remove{sheetCount > 1 ? ` all ${sheetCount}` : ''}</Button>
        {:else}
          <p><b>{sheetCount}</b> in the deck</p>
        {/if}
      </div>
    </div>
  </Dialog>
{/if}

<style>
  /* The editor fills its page's width; the page scrolls. Cards are --card-w wide (the size slider). */
  .editor {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    min-inline-size: 0;
  }
  .bar {
    position: sticky;
    inset-block-start: 0;
    z-index: 2;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2) var(--sp-3);
    padding-block: var(--sp-2);
    background: var(--surface-0);
  }
  .add {
    flex: 1 1 20rem;
    max-inline-size: 30rem;
    min-inline-size: 0;
  }
  .grow {
    flex: 1;
  }
  .size {
    inline-size: 7rem;
    accent-color: var(--accent);
  }
  .hitrow {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-1);
  }
  .thumb {
    flex: none;
    inline-size: 2.25rem;
  }
  .what {
    display: grid;
    flex: 1;
    min-inline-size: 0;
  }
  .what :is(b, small) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .what small,
  .have {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .stats {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-1) var(--sp-3);
    color: var(--text-muted);
  }
  .stats b {
    color: var(--text);
  }
  .pip {
    display: inline-flex;
    align-items: center;
    gap: 3px;
  }
  .leaders {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: var(--sp-4);
    margin-block-end: var(--sp-4);
  }
  .leader,
  .empty-slot {
    display: grid;
    justify-items: center;
    gap: var(--sp-1);
    /* A size larger than the deck's cards, but on a phone a third of its width at most, so the deck
       starts on the first screen. */
    inline-size: min(calc(var(--card-w) * 1.2), 30vw);
  }
  .empty-slot {
    align-content: center;
    aspect-ratio: var(--card-ratio);
    padding: var(--sp-2);
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius-m);
    text-align: center;
  }
  .empty-slot small {
    color: var(--text-muted);
  }
  .role {
    color: var(--text-muted);
    font-size: var(--fs-xs);
    font-weight: 800;
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }
  /* Stacks: one column per group, side by side, wrapping onto more rows where they don't fit; the
     sideboard last, set apart. List: the groups flow down columns about a row's reading width wide,
     as many as fit (one on a phone), never splitting a group. Grid: the groups one under the other. */
  .cards {
    display: grid;
    gap: var(--sp-5);
  }
  .cards.flow {
    display: block;
    columns: 20rem;
    column-gap: var(--sp-5);
  }
  .flow > :global(*) {
    break-inside: avoid;
    margin-block-end: var(--sp-5);
  }
  .cards.columns {
    grid-template-columns: repeat(auto-fit, var(--card-w));
    justify-content: center;
    align-items: start;
    gap: var(--sp-5) var(--sp-4);
  }
  .columns .sideboard {
    padding-inline-start: var(--sp-4);
    border-inline-start: 1px solid var(--line);
    inline-size: calc(var(--card-w) + var(--sp-4));
  }
  .sideboard {
    min-inline-size: 0;
  }
  .group {
    min-inline-size: 0;
  }
  h3 {
    display: flex;
    justify-content: space-between;
    gap: var(--sp-2);
    margin: 0 0 var(--sp-2);
    padding-block-end: var(--sp-1);
    border-block-end: 1px solid var(--line);
    font-size: var(--fs-m);
  }
  h3 span {
    color: var(--text-muted);
    font-weight: 400;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(var(--card-w), 30%), 1fr));
    gap: var(--sp-2);
  }
  .slot {
    position: relative;
  }
  .hit {
    display: block;
    inline-size: 100%;
    padding: 0;
    border: 0;
    border-radius: 4.75% / 3.4%;
    background: none;
    cursor: pointer;
  }
  .hit:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  /* Copies: beside the title bar, half off the card's left edge, so the name and the cost stay
     readable, in a stack too (where only the title bar shows). */
  .count {
    position: absolute;
    inset-block-start: 2.2%;
    inset-inline-start: -0.55rem;
    z-index: 1;
    display: grid;
    place-items: center;
    min-inline-size: 1.25rem;
    block-size: 1.25rem;
    padding-inline: 4px;
    border-radius: 999px;
    background: var(--surface-0);
    border: 1px solid var(--pick);
    color: var(--pick);
    font-weight: 800;
    font-size: var(--fs-s);
    font-variant-numeric: tabular-nums;
  }
  /* On a mouse: − and + over the bottom of the card under the pointer. */
  .quick {
    position: absolute;
    inset-inline: 0;
    inset-block-end: 6%;
    display: flex;
    justify-content: center;
    gap: var(--sp-1);
    opacity: 0;
    pointer-events: none;
    transition: opacity var(--dur-fast) var(--ease);
  }
  .slot:is(:hover, :focus-within) .quick {
    opacity: 1;
    pointer-events: auto;
  }
  .quick button {
    min-inline-size: 2rem;
    block-size: 2rem;
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-s);
    background: var(--surface-0);
    color: var(--text);
    font-size: var(--fs-l);
    cursor: pointer;
  }
  .quick button:hover {
    background: var(--control-hover);
  }
  .rows {
    display: grid;
  }
  .line {
    display: flex;
    align-items: center;
    gap: var(--sp-1);
    min-block-size: var(--control-h-s);
  }
  .pm {
    display: grid;
    place-items: center;
    block-size: calc(var(--control-h-s) - var(--sp-1));
    aspect-ratio: 1;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--control);
    color: var(--text);
    cursor: pointer;
  }
  .k {
    min-inline-size: 2ch;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .nm {
    flex: 1;
    min-inline-size: 0;
    padding: 0;
    border: 0;
    background: none;
    color: var(--text);
    font: inherit;
    text-align: start;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }
  .nm.bad {
    color: var(--danger);
    text-decoration: line-through;
  }
  .cost {
    white-space: nowrap;
  }
  .hint {
    margin: 0;
    color: var(--text-muted);
  }
  .sheet {
    display: grid;
    grid-template-columns: minmax(0, 55%) minmax(0, 1fr);
    gap: var(--sp-3);
    align-items: start;
  }
  .acts {
    display: grid;
    gap: var(--sp-2);
    inline-size: 100%;
  }
  .where {
    margin: 0;
    color: var(--text-muted);
  }
  .count {
    display: flex;
    align-items: center;
    gap: var(--sp-3);
  }
  .count b {
    min-inline-size: 3ch;
    text-align: center;
    font-size: var(--fs-xl);
  }
  .sr {
    position: absolute;
    inline-size: 1px;
    block-size: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
