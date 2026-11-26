<script lang="ts">
  // The deck editor (docs/architectures/web.md §4.2): the playable pool as a gallery (search,
  // colors, type, mana value, sort), the deck beside it as a list by type with its curve and colors,
  // or as its text list for typing; basic lands filled in proportion; the commander chosen among its
  // cards that can be one (903.3). It edits `deck` in place and calls `onchange`; the page saves.
  // A narrow editor (its own width: a container) shows the gallery and the deck as tabs.
  import Button from '#lib/kit/Button.svelte';
  import ManaCost from '#lib/kit/ManaCost.svelte';
  import ManaSymbol from '#lib/kit/ManaSymbol.svelte';
  import Select from '#lib/kit/Select.svelte';
  import TextArea from '#lib/kit/TextArea.svelte';
  import TextInput from '#lib/kit/TextInput.svelte';
  import { deckSize } from '../../lib/decks.svelte';
  import { game } from '../../lib/game.svelte';
  import { cardsOf, textOf } from '../../lib/store/library.svelte';
  import type { Deck } from '../../lib/store/types';
  import { ui } from '../../lib/ui.svelte';
  import { zoomable } from '../../lib/zoom';
  import type { PoolCard } from '../../lib/types';

  let { deck = $bindable(), readonly = false, onchange }: { deck: Deck; readonly?: boolean; onchange?: () => void } = $props();

  const BASICS: Record<string, string> = { W: 'Plains', U: 'Island', B: 'Swamp', R: 'Mountain', G: 'Forest' };
  const BASIC_NAMES = new Set(Object.values(BASICS));
  const TYPES = ['Creature', 'Instant', 'Sorcery', 'Artifact', 'Enchantment', 'Planeswalker', 'Battle', 'Land'];

  let query = $state('');
  let colors = $state<Set<string>>(new Set());
  let type = $state('');
  let mvMax = $state(16);
  let sort = $state<'mv' | 'name' | 'color'>('mv');
  let limit = $state(120);
  /** A narrow editor: one pane at a time. */
  let tab = $state<'cards' | 'deck'>('cards');
  /** The deck as a list by type, or as its text. */
  let view = $state<'list' | 'text'>('list');
  let text = $state('');

  const cards = $derived(new Map(deck.cards));
  const leaders = $derived(deck.commanders.filter((c) => cards.get(c)));
  const size = $derived(leaders.length ? 100 : 60);
  const byName = $derived(new Map(game.pool.map((c) => [c.name, c])));
  const identity = $derived(leaders.length ? new Set(leaders.flatMap((c) => [...(byName.get(c)?.identity ?? '')])) : null);

  const pool = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = game.pool.filter((c) => {
      if (q && !`${c.name} ${c.types} ${c.subtypes} ${c.text}`.toLowerCase().includes(q)) return false;
      if (colors.size && ![...(c.colors || 'C')].some((x) => colors.has(x))) return false;
      if (type && !c.types.includes(type)) return false;
      if (c.mv > mvMax) return false;
      // 903.5c: within the commanders' color identity.
      if (identity !== null && [...c.identity].some((x) => !identity.has(x))) return false;
      return true;
    });
    const order = 'WUBRG';
    const key = (c: PoolCard) =>
      sort === 'name' ? c.name : sort === 'color' ? `${c.colors.length ? order.indexOf(c.colors[0]) : 9}${c.mv}${c.name}` : `${String(c.mv).padStart(2, '0')}${c.name}`;
    return list.sort((a, b) => Number(a.land) - Number(b.land) || key(a).localeCompare(key(b)));
  });

  const total = $derived(deckSize(cards));
  const entries = $derived(deck.cards.filter(([, n]) => n > 0));
  const groups = $derived.by(() => {
    const g: Record<string, [string, number][]> = {};
    for (const [n, k] of entries) {
      const c = byName.get(n);
      const t = c ? (TYPES.find((x) => c.types.includes(x)) ?? 'Other') : BASIC_NAMES.has(n) ? 'Land' : 'Unknown';
      (g[t] ||= []).push([n, k]);
    }
    return TYPES.concat(['Other', 'Unknown'])
      .filter((t) => g[t])
      .map((t) => ({ t, list: g[t].sort((a, b) => (byName.get(a[0])?.mv ?? 0) - (byName.get(b[0])?.mv ?? 0) || a[0].localeCompare(b[0])), n: g[t].reduce((a, [, k]) => a + k, 0) }));
  });
  const curve = $derived.by(() => {
    const c = Array(8).fill(0) as number[];
    for (const [n, k] of entries) {
      const card = byName.get(n);
      if (card && !card.land) c[Math.min(7, card.mv)] += k;
    }
    return c;
  });
  const colorCount = $derived.by(() => {
    const out: Record<string, number> = { W: 0, U: 0, B: 0, R: 0, G: 0 };
    for (const [n, k] of entries) {
      const card = byName.get(n);
      if (card && !card.land) for (const x of card.cost.matchAll(/\{([WUBRG])\}/g)) out[x[1]] += k;
    }
    return out;
  });
  const lands = $derived(entries.reduce((a, [n, k]) => a + ((byName.get(n)?.land ?? BASIC_NAMES.has(n)) ? k : 0), 0));
  const unknown = $derived(game.pool.length ? entries.filter(([n]) => !byName.has(n) && !BASIC_NAMES.has(n)).map(([n]) => n) : []);

  function setCards(m: Map<string, number>, commanders = deck.commanders) {
    deck.cards = [...m].filter(([, n]) => n > 0);
    deck.commanders = commanders.filter((c) => m.get(c));
    deck.format = deck.commanders.length ? 'commander' : 'constructed';
    onchange?.();
  }
  function add(n: string, d = 1) {
    if (readonly) return;
    const m = new Map(cards);
    const max = BASIC_NAMES.has(n) ? 99 : leaders.length ? 1 : 4;
    m.set(n, Math.max(0, Math.min(max, (m.get(n) ?? 0) + d)));
    setCards(m);
  }
  // ♛ makes a card the commander (of a deck of 100), or a second one (partners), or takes it back.
  function lead(n: string) {
    if (readonly) return;
    setCards(cards, leaders.includes(n) ? leaders.filter((c) => c !== n) : [...leaders, n].slice(-2));
  }
  // Fill to 60 (Commander: 100) with basic lands in proportion to the colored mana symbols.
  function fillBasics() {
    const m = new Map(cards);
    for (const b of BASIC_NAMES) m.delete(b);
    const missing = size - deckSize(m);
    if (missing <= 0) return setCards(m);
    const sum = Object.values(colorCount).reduce((a, b) => a + b, 0);
    if (!sum) return game.showError('No colored mana symbols: add some spells first.');
    const shares = Object.entries(colorCount)
      .filter(([, v]) => v > 0)
      .map(([c, v]) => ({ c, n: Math.floor((v / sum) * missing), r: (v / sum) * missing }));
    let left = missing - shares.reduce((a, s) => a + s.n, 0);
    for (const s of [...shares].sort((a, b) => b.r - b.n - (a.r - a.n))) if (left-- > 0) s.n++;
    for (const s of shares) if (s.n) m.set(BASICS[s.c], s.n);
    setCards(m);
  }
  function toggleColor(c: string) {
    const s = new Set(colors);
    s.has(c) ? s.delete(c) : s.add(c);
    colors = s;
  }
  // The text view: the list as text; typed changes apply when it loses focus.
  function showText() {
    text = textOf(deck);
    view = 'text';
  }
  function applyText() {
    if (readonly || text === textOf(deck)) return;
    const parsed = cardsOf(text);
    deck.cards = parsed.cards;
    deck.commanders = parsed.commanders;
    deck.format = parsed.format;
    onchange?.();
  }
</script>

<div class="editor" class:readonly>
  {#if !readonly}
    <div class="filters">
      <div class="q"><TextInput search placeholder="Search names, types, rules text…" aria-label="Search the card pool" bind:value={query} /></div>
      <div class="colors" role="group" aria-label="Colors">
        {#each ['W', 'U', 'B', 'R', 'G', 'C'] as c (c)}
          <button type="button" class="pip" class:on={colors.has(c)} aria-pressed={colors.has(c)} onclick={() => toggleColor(c)} title={c === 'C' ? 'Colorless' : c}><ManaSymbol sym={c} size="1.125rem" /></button>
        {/each}
      </div>
      <Select bind:value={type} aria-label="Type" options={[['', 'All types'], ...TYPES.map((t): [string, string] => [t, t])]} />
      <Select bind:value={sort} aria-label="Sort" options={[['mv', 'By mana value'], ['color', 'By color'], ['name', 'By name']]} />
      <label class="mv">MV ≤ <input type="number" min="0" max="16" bind:value={mvMax} /></label>
    </div>
    <div class="tabs" role="tablist">
      <button type="button" role="tab" aria-selected={tab === 'cards'} class:on={tab === 'cards'} onclick={() => (tab = 'cards')}>Cards · {pool.length}</button>
      <button type="button" role="tab" aria-selected={tab === 'deck'} class:on={tab === 'deck'} onclick={() => (tab = 'deck')}>Deck · {total}</button>
    </div>
  {/if}

  <div class="body" data-tab={tab}>
    {#if !readonly}
      <div class="gallery">
        <p class="hint">{pool.length} cards · {ui.touch || ui.compact ? 'tap to add; remove in the deck' : 'click to add, right-click to remove'}</p>
        <div class="grid">
          {#each pool.slice(0, limit) as c (c.name)}
            {@const n = cards.get(c.name) ?? 0}
            <button
              type="button"
              class="pc"
              class:in={n > 0}
              use:zoomable={{ id: c.name, name: c.name, img: c.img, text: c.text }}
              onclick={() => add(c.name)}
              oncontextmenu={(e) => {
                e.preventDefault();
                add(c.name, -1);
              }}
              aria-label="{c.name}{n ? `, ${n} in the deck` : ''}"
            >
              {#if c.img}<img loading="lazy" src={c.img} alt="" />{:else}<span class="noimg"><b>{c.name}</b><br />{c.types}</span>{/if}
              {#if n}<span class="qty">{n}</span>{/if}
            </button>
          {/each}
        </div>
        {#if pool.length > limit}<div class="more"><Button onclick={() => (limit += 120)}>Show more · {pool.length - limit} left</Button></div>{/if}
      </div>
    {/if}

    <aside class="deck">
      <div class="stats">
        <span class="big" class:ok={total === size} class:warn={total !== size}>{total}</span>
        <span class="hint">/ {size}{leaders.length ? ` · ♛ ${leaders.join(' & ')}` : ''} · {lands} lands</span>
        <span class="grow"></span>
        {#each Object.entries(colorCount).filter(([, v]) => v) as [c, v] (c)}<ManaSymbol sym={c} /><span class="hint">{v}</span>{/each}
      </div>
      <div class="curve" title="Mana curve (spells)">
        {#each curve as v, i (i)}
          <div class="bar"><div class="fill" style:block-size="{(v / Math.max(1, ...curve)) * 100}%"></div><span>{v || ''}</span><small>{i === 7 ? '7+' : i}</small></div>
        {/each}
      </div>
      {#if unknown.length}<p class="bad">Not in the pool: {unknown.join(', ')}</p>{/if}
      <div class="views" role="tablist">
        <button type="button" role="tab" aria-selected={view === 'list'} class:on={view === 'list'} onclick={() => (view = 'list')}>List</button>
        <button type="button" role="tab" aria-selected={view === 'text'} class:on={view === 'text'} onclick={showText}>Text</button>
      </div>
      {#if view === 'text'}
        <div class="text"><TextArea mono readonly={readonly} aria-label="The deck as text" bind:value={text} onblur={applyText} /></div>
      {:else}
        <div class="list">
          {#each groups as g (g.t)}
            <div class="gh">{g.t} <span class="hint">{g.n}</span></div>
            {#each g.list as [n, k] (n)}
              {@const c = byName.get(n)}
              <div class="line">
                {#if !readonly}<button type="button" class="pm" aria-label="One less {n}" onclick={() => add(n, -1)}>−</button>{/if}
                <b class="k">{k}</b>
                {#if !readonly}<button type="button" class="pm" aria-label="One more {n}" onclick={() => add(n, 1)}>+</button>{/if}
                {#if !readonly && (c?.commander || leaders.includes(n))}
                  <button type="button" class="pm crown" class:on={leaders.includes(n)} aria-pressed={leaders.includes(n)} onclick={() => lead(n)} title={leaders.includes(n) ? 'Not the commander' : 'Make it the commander'}>♛</button>
                {:else if leaders.includes(n)}<span class="crown on">♛</span>{/if}
                <span class="nm" class:bad={game.pool.length > 0 && !c && !BASIC_NAMES.has(n)} use:zoomable={c ? { id: c.name, name: c.name, img: c.img, text: c.text } : null}>{n}</span>
                <span class="cost"><ManaCost cost={c?.cost ?? ''} /></span>
              </div>
            {/each}
          {:else}
            <p class="hint">Empty: add cards from the pool.</p>
          {/each}
        </div>
      {/if}
      {#if !readonly}
        <div class="actions">
          <Button size="s" onclick={fillBasics} title="Fill to {size} with basic lands, in proportion to the colored mana symbols">Fill with basics</Button>
          <Button size="s" variant="quiet" onclick={() => setCards(new Map(), [])}>Clear</Button>
        </div>
      {/if}
    </aside>
  </div>
</div>

<style>
  /* It fills what its page gives it; a container (`editor`): narrow, one pane at a time. */
  .editor {
    container: editor / inline-size;
    block-size: 100%;
    min-block-size: 0;
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
  }
  .q {
    flex: 1 1 16rem;
    min-inline-size: 0;
  }
  .colors {
    display: flex;
    gap: 2px;
  }
  .pip {
    display: grid;
    place-items: center;
    block-size: var(--control-h);
    aspect-ratio: 1;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    background: none;
    opacity: 0.45;
    cursor: pointer;
  }
  .pip.on {
    opacity: 1;
    border-color: var(--pick);
  }
  .mv {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .mv input {
    inline-size: 4ch;
    min-block-size: var(--control-h);
  }
  .tabs,
  .views {
    display: flex;
    gap: var(--sp-1);
  }
  .tabs {
    display: none;
  }
  .tabs button,
  .views button {
    flex: 1;
    min-block-size: var(--control-h-s);
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--control);
    color: var(--text-muted);
    font: inherit;
    cursor: pointer;
  }
  .tabs button.on,
  .views button.on {
    color: var(--text);
    border-color: var(--line-strong);
    background: var(--surface-2);
  }
  .body {
    flex: 1;
    min-block-size: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(17rem, 24rem);
    gap: var(--sp-3);
  }
  .readonly .body {
    grid-template-columns: minmax(0, 36rem);
    justify-content: center;
  }
  /* A narrow editor: the gallery or the deck, by its tabs. */
  @container editor (inline-size < 44rem) {
    .tabs {
      display: flex;
    }
    .body {
      grid-template-columns: minmax(0, 1fr);
    }
    .body[data-tab='cards'] .deck,
    .body[data-tab='deck'] .gallery {
      display: none;
    }
    .readonly .body .deck {
      display: flex;
    }
  }
  .gallery {
    overflow: auto;
    min-block-size: 0;
  }
  .hint {
    margin: 0 0 var(--sp-2);
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  /* As many cards across as fit at a readable size. */
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 7rem), 1fr));
    gap: var(--sp-2);
  }
  .pc {
    position: relative;
    padding: 0;
    border: 2px solid transparent;
    border-radius: var(--radius-m);
    background: none;
    aspect-ratio: var(--card-ratio);
    overflow: hidden;
    cursor: pointer;
    transition: translate var(--dur-fast) var(--ease), border-color var(--dur-fast) var(--ease);
  }
  .pc:hover {
    translate: 0 -3px;
  }
  .pc.in {
    border-color: var(--pick);
  }
  .pc img,
  .noimg {
    display: block;
    inline-size: 100%;
    block-size: 100%;
  }
  .noimg {
    padding: var(--sp-1);
    background: var(--surface-2);
    font-size: var(--fs-xs);
    text-align: start;
    overflow: hidden;
  }
  .qty {
    position: absolute;
    inset-block-start: var(--sp-1);
    inset-inline-end: var(--sp-1);
    display: grid;
    place-items: center;
    inline-size: 1.4rem;
    aspect-ratio: 1;
    border-radius: 50%;
    background: var(--pick);
    color: var(--surface-0);
    font-weight: 900;
  }
  .more {
    display: grid;
    justify-content: center;
    margin-block: var(--sp-3);
  }
  .deck {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    min-block-size: 0;
    padding: var(--sp-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--surface-1);
  }
  .stats {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: var(--sp-1);
  }
  .big {
    font-size: var(--fs-2xl);
    font-weight: 900;
  }
  .big.ok {
    color: var(--ok);
  }
  .big.warn {
    color: var(--pick);
  }
  .grow {
    flex: 1;
  }
  .curve {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-1);
    block-size: 4rem;
  }
  .bar {
    position: relative;
    flex: 1;
    block-size: 100%;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
    font-size: var(--fs-xs);
  }
  .fill {
    inline-size: 100%;
    min-block-size: 1px;
    border-radius: 3px 3px 0 0;
    background: var(--accent);
    transition: block-size var(--dur) var(--ease);
  }
  .bar span {
    position: absolute;
    inset-block-start: 0;
  }
  .bar small {
    color: var(--text-muted);
  }
  .bad {
    margin: 0;
    color: var(--danger);
    font-size: var(--fs-s);
  }
  .list {
    flex: 1;
    min-block-size: 0;
    overflow: auto;
  }
  .text {
    flex: 1;
    min-block-size: 0;
    display: grid;
  }
  .text :global(textarea) {
    block-size: 100%;
    min-block-size: 12lh;
    resize: none;
  }
  .gh {
    margin: var(--sp-2) 0 var(--sp-1);
    color: var(--text-muted);
    font-size: var(--fs-xs);
    font-weight: 800;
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
  .pm:hover {
    background: var(--control-hover);
  }
  .k {
    min-inline-size: 2ch;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }
  .crown {
    opacity: 0.4;
  }
  .crown.on {
    opacity: 1;
    color: var(--pick);
    border-color: var(--pick);
  }
  .nm {
    flex: 1;
    min-inline-size: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .nm.bad {
    color: var(--danger);
    text-decoration: line-through;
  }
  .cost {
    white-space: nowrap;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
</style>
