<script lang="ts">
  // Build a deck from the playable card pool: search and filter the gallery, click to add, see
  // the curve and colors, fill with basic lands, save it in this browser, use it in a game.
  import Dialog from '#lib/kit/Dialog.svelte';
  import { m } from '#lib/paraglide/messages.js';
  import { commandersOf, decks, deckSize, formatDeck, parseDeck, type DeckList } from '../lib/decks.svelte';
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import { zoomable } from '../lib/zoom';
  import type { PoolCard } from '../lib/types';

  const seat = ui.deckBuilder?.seat ?? 0;
  const BASICS: Record<string, string> = { W: 'Plains', U: 'Island', B: 'Swamp', R: 'Mountain', G: 'Forest' };
  const BASIC_NAMES = new Set(Object.values(BASICS));
  const TYPES = ['Creature', 'Instant', 'Sorcery', 'Artifact', 'Enchantment', 'Planeswalker', 'Land'];

  let deck = $state<DeckList>(parseDeck(ui.decks[seat]));
  /** The commanders, among the deck's cards. */
  let chosen = $state<string[]>(commandersOf(ui.decks[seat]));
  const leaders = $derived(chosen.filter((c) => deck.get(c)));
  const size = $derived(leaders.length ? 100 : 60);
  let name = $state('');
  let query = $state('');
  let colors = $state<Set<string>>(new Set());
  let type = $state('');
  let mvMax = $state(16);
  let sort = $state<'mv' | 'name' | 'color'>('mv');
  let limit = $state(150);
  let copied = $state(false);
  /** Phones show one pane at a time. */
  let tab = $state<'cards' | 'deck'>('cards');

  const byName = $derived(new Map(game.pool.map((c) => [c.name, c])));
  const identity = $derived(leaders.length ? new Set(leaders.flatMap((c) => [...(byName.get(c)?.identity ?? '')])) : null);
  const pool = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = game.pool.filter((c) => {
      if (q && !`${c.name} ${c.types} ${c.subtypes} ${c.text}`.toLowerCase().includes(q)) return false;
      if (colors.size) {
        const cs = c.colors || 'C';
        if (![...cs].some((x) => colors.has(x))) return false;
      }
      if (type && !c.types.includes(type)) return false;
      if (c.mv > mvMax) return false;
      // 903.5c: within the commanders' color identity.
      if (identity !== null && [...c.identity].some((x) => !identity.has(x))) return false;
      return true;
    });
    const order = 'WUBRG';
    const key = (c: PoolCard) =>
      sort === 'name' ? c.name : sort === 'color' ? `${c.colors.length ? order.indexOf(c.colors[0]) : 9}${c.mv}${c.name}` : `${String(c.mv).padStart(2, '0')}${c.name}`;
    return list.sort((a, b) => (Number(a.land) - Number(b.land)) || key(a).localeCompare(key(b)));
  });

  const total = $derived(deckSize(deck));
  const entries = $derived([...deck].filter(([, n]) => n > 0));
  const groups = $derived.by(() => {
    const g: Record<string, [string, number][]> = {};
    for (const [n, k] of entries) {
      const c = byName.get(n);
      const t = c ? (TYPES.find((x) => c.types.includes(x)) ?? 'Other') : BASIC_NAMES.has(n) ? 'Land' : 'Unknown';
      (g[t] ||= []).push([n, k]);
    }
    return TYPES.concat(['Other', 'Unknown']).filter((t) => g[t]).map((t) => ({ t, list: g[t], n: g[t].reduce((a, [, k]) => a + k, 0) }));
  });
  const curve = $derived.by(() => {
    const c = Array(8).fill(0) as number[];
    for (const [n, k] of entries) {
      const card = byName.get(n);
      if (!card || card.land) continue;
      c[Math.min(7, card.mv)] += k;
    }
    return c;
  });
  const colorCount = $derived.by(() => {
    const m: Record<string, number> = { W: 0, U: 0, B: 0, R: 0, G: 0 };
    for (const [n, k] of entries) {
      const card = byName.get(n);
      if (!card || card.land) continue;
      for (const x of card.cost.matchAll(/\{([WUBRG])\}/g)) m[x[1]] += k;
    }
    return m;
  });
  const lands = $derived(entries.reduce((a, [n, k]) => a + ((byName.get(n)?.land ?? BASIC_NAMES.has(n)) ? k : 0), 0));

  function add(n: string, d = 1) {
    const m = new Map(deck);
    const max = BASIC_NAMES.has(n) ? 99 : leaders.length ? 1 : 4;
    m.set(n, Math.max(0, Math.min(max, (m.get(n) ?? 0) + d)));
    if (!m.get(n)) m.delete(n);
    deck = m;
  }
  // ♛ makes a card the commander (of a deck of 100), or a second one, or takes it back.
  function lead(n: string) {
    chosen = leaders.includes(n) ? leaders.filter((c) => c !== n) : [...leaders, n].slice(-2);
  }
  // Fill to 60 (Commander: 100) with basic lands in proportion to the colored mana symbols.
  function fillBasics() {
    const m = new Map(deck);
    for (const b of BASIC_NAMES) m.delete(b);
    const missing = size - deckSize(m);
    if (missing <= 0) return (deck = m);
    const sum = Object.values(colorCount).reduce((a, b) => a + b, 0);
    if (!sum) return game.showError('No colored mana symbols: add some spells first.');
    const shares = Object.entries(colorCount).filter(([, v]) => v > 0).map(([c, v]) => ({ c, n: Math.floor((v / sum) * missing), r: (v / sum) * missing }));
    let left = missing - shares.reduce((a, s) => a + s.n, 0);
    for (const s of [...shares].sort((a, b) => b.r - b.n - (a.r - a.n))) if (left-- > 0) s.n++;
    for (const s of shares) if (s.n) m.set(BASICS[s.c], s.n);
    deck = m;
  }
  function use() {
    ui.decks[seat] = formatDeck(deck, leaders);
    ui.deckBuilder = null;
    ui.newGame = true;
  }
  function save() {
    const n = name.trim();
    if (!n) return game.showError('Name the deck first.');
    decks.save(n, formatDeck(deck, leaders));
  }
  function load(e: Event) {
    const sel = e.currentTarget as HTMLSelectElement;
    const found = decks.all().find(([k]) => k === sel.value);
    if (found) {
      deck = parseDeck(found[1]);
      chosen = commandersOf(found[1]);
      name = found[0].replace(/^★ /, '');
    }
    sel.value = '';
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(formatDeck(deck, leaders));
      copied = true;
      setTimeout(() => (copied = false), 1200);
    } catch {
      game.showError('The clipboard is blocked here.');
    }
  }
  function toggleColor(c: string) {
    const s = new Set(colors);
    s.has(c) ? s.delete(c) : s.add(c);
    colors = s;
  }
  function pips(cost: string) {
    return [...cost.matchAll(/\{([^}]+)\}/g)].map((m) => m[1]);
  }
  function close() {
    ui.deckBuilder = null;
  }
</script>

<!-- Replaced by the deck editor at /decks/[id] (docs/architectures/web.md §4.2, phase 4); only its
     frame is the kit's. -->
{#snippet head()}
    <header>
      <h2>{m.deckbuilder_title()}</h2>
      <input class="search" placeholder="Search names, types, rules text…" bind:value={query} />
      <div class="colors">
        {#each ['W', 'U', 'B', 'R', 'G', 'C'] as c (c)}
          <button class="pipbtn" class:on={colors.has(c)} onclick={() => toggleColor(c)} title={c === 'C' ? 'Colorless' : c}><span class="pip {c}">{c === 'C' ? '◇' : c}</span></button>
        {/each}
      </div>
      <select bind:value={type}>
        <option value="">All types</option>
        {#each TYPES as t (t)}<option>{t}</option>{/each}
      </select>
      <label class="hint">MV ≤ <input type="number" min="0" max="16" bind:value={mvMax} style="width:52px" /></label>
      <select bind:value={sort} title="Sort">
        <option value="mv">by mana value</option><option value="color">by color</option><option value="name">by name</option>
      </select>
    </header>
{/snippet}

<Dialog label={m.deckbuilder_title()} size="wide" full onclose={close} header={head}>
  <div class="builder">
    <div class="tabs">
      <button class:on={tab === 'cards'} onclick={() => (tab = 'cards')}>Cards ({pool.length})</button>
      <button class:on={tab === 'deck'} onclick={() => (tab = 'deck')}>Deck ({total})</button>
    </div>
    <div class="body" data-tab={tab}>
      <div class="gallery">
        <div class="hint count">{pool.length} cards · {ui.touch || ui.compact ? 'tap to add; remove in the Deck tab' : 'click to add, right-click to remove'}</div>
        <div class="grid">
          {#each pool.slice(0, limit) as c (c.name)}
            {@const n = deck.get(c.name) ?? 0}
            <button class="pc" class:in={n > 0} use:zoomable={{ id: c.name, name: c.name, img: c.img, text: c.text }} onclick={() => add(c.name)} oncontextmenu={(e) => { e.preventDefault(); add(c.name, -1); }} aria-label={c.name}>
              {#if c.img}<img loading="lazy" src={c.img} alt={c.name} />{:else}<div class="noimg"><b>{c.name}</b><br />{c.types}<br />{c.text.slice(0, 120)}</div>{/if}
              {#if n}<span class="qty">{n}</span>{/if}
            </button>
          {/each}
        </div>
        {#if pool.length > limit}<button class="more" onclick={() => (limit += 150)}>Show more ({pool.length - limit} left)</button>{/if}
      </div>
      <aside class="deck">
        <div class="deckhead">
          <input placeholder="Deck name" bind:value={name} />
          <button onclick={save} title="Save in this browser">Save</button>
          <select onchange={load}>
            <option value="">Load…</option>
            {#each decks.all() as [n] (n)}<option>{n}</option>{/each}
          </select>
          {#if name && decks.saved[name]}<button onclick={() => decks.remove(name)} title="Delete this saved deck">🗑</button>{/if}
        </div>
        <div class="stats">
          <span class="big" class:ok={total === size} class:warn={total < size}>{total}</span><span class="hint">{leaders.length ? `of 100 · ♛ ${leaders.join(' & ')} · ` : 'cards · '}{lands} lands</span>
          <span class="grow"></span>
          {#each Object.entries(colorCount).filter(([, v]) => v) as [c, v] (c)}<span class="pip {c}">{c}</span><span class="hint">{v}</span>{/each}
        </div>
        <div class="curve" title="Mana curve (spells)">
          {#each curve as v, i (i)}
            <div class="bar"><div class="fill" style:height="{(v / Math.max(1, ...curve)) * 100}%"></div><span>{v || ''}</span><small>{i === 7 ? '7+' : i}</small></div>
          {/each}
        </div>
        <div class="list">
          {#each groups as g (g.t)}
            <div class="gh">{g.t} <span class="hint">{g.n}</span></div>
            {#each g.list as [n, k] (n)}
              {@const c = byName.get(n)}
              <div class="line">
                <button class="pm" onclick={() => add(n, -1)}>−</button><b>{k}</b><button class="pm" onclick={() => add(n, 1)}>+</button>
                {#if c?.commander || leaders.includes(n)}<button class="pm crown" class:on={leaders.includes(n)} onclick={() => lead(n)} title={leaders.includes(n) ? 'Not the commander' : 'Make it the commander'}>♛</button>{/if}
                <span class="nm" class:bad={!c && !BASIC_NAMES.has(n)} use:zoomable={c ? { id: c.name, name: c.name, img: c.img, text: c.text } : null}>{n}</span>
                <span class="cost">{#each pips(c?.cost ?? '') as p, i (i)}<span class="pip {/^\d+$/.test(p) ? 'N' : p}">{p}</span>{/each}</span>
              </div>
            {/each}
          {:else}
            <div class="hint">Empty: click cards on the left.</div>
          {/each}
        </div>
        <div class="actions">
          <button onclick={fillBasics} title="Fill to {size} with basic lands, in proportion to the colored mana symbols">Auto basics</button>
          <button onclick={() => { deck = new Map(); chosen = []; }}>Clear</button>
          <button onclick={copy}>{copied ? 'Copied ✓' : 'Copy list'}</button>
          <span class="grow"></span>
          <button class="go" onclick={use}>Use for Player {seat + 1}</button>
        </div>
      </aside>
    </div>
  </div>
</Dialog>

<style>
  .builder {
    height: calc(100dvh - 150px);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  header {
    display: flex;
    gap: 8px;
    align-items: center;
    flex-wrap: wrap;
  }
  header h2 {
    margin: 0 8px 0 0;
    font-size: var(--fs-xl);
  }
  .search {
    flex: 1;
    min-width: 220px;
    padding: 6px 10px;
  }
  .colors {
    display: flex;
    gap: 2px;
  }
  .pipbtn {
    padding: 3px 4px;
    background: none;
    border-color: transparent;
    opacity: 0.45;
  }
  .pipbtn.on {
    opacity: 1;
    border-color: var(--pick);
  }
  .tabs {
    display: none;
  }
  @media (max-width: 760px), (max-height: 520px) {
    .builder {
      height: 100%;
    }
    header {
      gap: 6px;
    }
    header h2 {
      display: none;
    }
    .search {
      min-width: 0;
      flex-basis: 100%;
      order: -1;
      min-height: 40px;
    }
    .tabs {
      display: flex;
      gap: 6px;
      margin-bottom: 8px;
    }
    .tabs button {
      flex: 1;
      min-height: 40px;
    }
    .tabs button.on {
      border-color: var(--pick);
      background: #4d3c17;
    }
    .body {
      grid-template-columns: 1fr !important;
    }
    .body[data-tab='cards'] .deck,
    .body[data-tab='deck'] .gallery {
      display: none;
    }
    .grid {
      grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)) !important;
    }
    .pm {
      min-width: 36px;
      min-height: 32px;
    }
    .actions button {
      min-height: 42px;
    }
  }
  .body {
    flex: 1;
    display: grid;
    grid-template-columns: 1fr 360px;
    gap: 12px;
    min-height: 0;
  }
  .gallery {
    overflow: auto;
    min-height: 0;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(118px, 1fr));
    gap: 8px;
  }
  .pc {
    position: relative;
    padding: 0;
    border: 2px solid transparent;
    border-radius: 9px;
    background: none;
    aspect-ratio: 63 / 88;
    overflow: hidden;
    transition: transform 0.1s, border-color 0.1s;
  }
  .pc:hover {
    transform: translateY(-3px) scale(1.03);
    z-index: 2;
  }
  .pc.in {
    border-color: var(--pick);
  }
  .pc img,
  .pc .noimg {
    width: 100%;
    height: 100%;
    display: block;
    border-radius: 7px;
  }
  .pc .noimg {
    background: #26302c;
    padding: 6px;
    font-size: 10px;
    text-align: left;
    overflow: hidden;
  }
  .qty {
    position: absolute;
    right: 4px;
    top: 4px;
    background: var(--pick);
    color: #111;
    font-weight: 900;
    border-radius: 50%;
    width: 22px;
    height: 22px;
    display: grid;
    place-items: center;
  }
  .count {
    margin-bottom: 6px;
  }
  .more {
    margin: 10px auto;
    display: block;
  }
  .deck {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-height: 0;
    background: var(--panel2);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 10px;
  }
  .deckhead {
    display: flex;
    gap: 6px;
  }
  .deckhead input {
    flex: 1;
    min-width: 0;
  }
  .deckhead select {
    width: 90px;
  }
  .stats {
    display: flex;
    align-items: baseline;
    gap: 6px;
    flex-wrap: wrap;
  }
  .big {
    font-size: 26px;
    font-weight: 900;
  }
  .big.ok {
    color: var(--act);
  }
  .big.warn {
    color: var(--pick);
  }
  .grow {
    flex: 1;
  }
  .curve {
    display: flex;
    gap: 4px;
    height: 70px;
    align-items: flex-end;
  }
  .bar {
    flex: 1;
    height: 100%;
    display: flex;
    flex-direction: column;
    justify-content: flex-end;
    align-items: center;
    position: relative;
    font-size: 10px;
  }
  .fill {
    width: 100%;
    background: linear-gradient(to top, var(--p1), var(--p0));
    border-radius: 3px 3px 0 0;
    min-height: 1px;
    transition: height 0.2s;
  }
  .bar span {
    position: absolute;
    top: 0;
    color: var(--text);
  }
  .bar small {
    color: var(--muted);
  }
  .list {
    flex: 1;
    overflow: auto;
    min-height: 0;
  }
  .gh {
    font-weight: 800;
    font-size: 11px;
    letter-spacing: 0.12em;
    text-transform: uppercase;
    color: var(--muted);
    margin: 8px 0 3px;
  }
  .line {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 1px 0;
  }
  .pm {
    padding: 0 6px;
    line-height: 16px;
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
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .nm.bad {
    color: var(--atk);
    text-decoration: line-through;
  }
  .cost {
    white-space: nowrap;
  }
  .actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .go {
    background: #4d3c17;
    border-color: var(--pick);
    font-weight: 700;
  }
</style>
