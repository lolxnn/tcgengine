<script lang="ts">
  import { asset, resolve } from '$app/paths';
  import { ruleMap } from '../lib/rules';
  // The coverage map as a page (/coverage): docs/coverage.svg's four panels, browsable.
  // Data: static/coverage.json, written by scripts/coverage-map.py (not part of a build: a page
  // without it says so).
  //
  // Each level is a list of sections, one row each: its name, a thin segmented bar of its
  // states, the share done and the counts; a row opens the section. The bottom level shows the
  // items themselves: cards and rules as a grid of cells (grouped by state), gaps and keywords
  // as ranked bars; each with its details on hover, and a searchable table.

  type Leaf = { n: string; s: string; w?: number; d?: string; i?: string };
  type Node = { n: string; c: (Node | Leaf)[] };
  type Panel = { title: string; kind: 'grid' | 'weighted'; note: string; legend: [string, string][]; c: Node[] };
  type Data = {
    generated: string;
    indicators: [string, string][];
    next: { n: string; w: number; d: string }[];
    panels: Panel[];
  };

  // Block order in every bar: done first, then partial or blocked, then the rest.
  const ORDER = ['good', 'good-untested', 'warning', 'critical', 'none'];

  let data = $state<Data | null>(null);
  let error = $state('');
  let panel = $state(0);
  let path = $state<number[]>([]);
  let tip = $state<{ title: string; state: string; detail?: string; img?: string; rule?: string; x: number; y: number } | null>(null);
  // The Comprehensive Rules text by number (lib/rules.ts), loaded with the rules panel.
  let rulesText = $state<Map<string, string> | null>(null);
  $effect(() => {
    if (data?.panels[panel]?.title.startsWith('Comprehensive') && !rulesText) void ruleMap().then((m) => (rulesText = m));
  });
  // Scryfall's image of a card (the path after its "normal" size; images (c) Wizards of the Coast).
  const image = (i?: string) => (i ? `https://cards.scryfall.io/normal/front/${i}` : undefined);
  const isRules = $derived(!!data?.panels[panel]?.title.startsWith('Comprehensive'));
  let query = $state('');
  let only = $state<string | null>(null);

  fetch(asset('coverage.json'))
    .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`coverage.json: ${r.status}`))))
    .then((d: Data) => (data = d))
    .catch((e) => (error = `${e}. Run scripts/coverage-map.py to write web/static/coverage.json.`));

  const isLeaf = (x: Node | Leaf): x is Leaf => !('c' in x);
  function counts(x: Node | Leaf, out: Record<string, number> = {}): Record<string, number> {
    if (isLeaf(x)) out[x.s] = (out[x.s] ?? 0) + (x.w ?? 1);
    else for (const c of x.c) counts(c, out);
    return out;
  }
  const sum = (c: Record<string, number>) => Object.values(c).reduce((a, b) => a + b, 0);
  const done = (c: Record<string, number>) => (c['good'] ?? 0) + (c['good-untested'] ?? 0);
  const share = (c: Record<string, number>) => (sum(c) ? done(c) / sum(c) : 0);
  const fmt = (n: number) => n.toLocaleString('en-US');
  const pct = (x: number) => (x > 0 && x < 0.001 ? '<0.1%' : `${(100 * x).toFixed(x < 0.1 ? 1 : 0)}%`);

  let view = $derived.by(() => {
    if (!data) return null;
    const p = data.panels[panel];
    let node: Node = { n: p.title, c: p.c };
    const trail: Node[] = [node];
    for (const i of path) {
      const next = node.c[i];
      if (!next || isLeaf(next)) break;
      node = next;
      trail.push(node);
    }
    const cnt = counts(node);
    return { p, node, trail, cnt, leaves: node.c.every(isLeaf) };
  });
  // The legend's labels, in block order (the panel's own order otherwise).
  let legend = $derived(
    view ? [...view.p.legend].sort((a, b) => ORDER.indexOf(a[0]) - ORDER.indexOf(b[0])) : [],
  );
  const label = (s: string) => view?.p.legend.find(([k]) => k === s)?.[1] ?? s;
  let rows = $derived(
    view && !view.leaves
      ? (view.node.c as Node[]).map((c, i) => ({ c, i, cnt: counts(c) })).filter((r) => sum(r.cnt) > 0)
      : [],
  );
  let maxRow = $derived(Math.max(1, ...rows.map((r) => sum(r.cnt))));
  let items = $derived.by(() => {
    if (!view || !view.leaves) return [];
    const q = query.trim().toLowerCase();
    const all = view.node.c as Leaf[];
    const text = (l: Leaf) => (isRules ? `${l.n} ${rulesText?.get(l.n) ?? ''}` : l.n).toLowerCase();
    const out = all.filter((l) => (!only || l.s === only) && (!q || text(l).includes(q)));
    // Rules in rule-number order (107.2 before 107.10), cards by name; gaps by size.
    return view.p.kind === 'weighted'
      ? out.sort((a, b) => (b.w ?? 1) - (a.w ?? 1))
      : out.sort((a, b) => a.n.localeCompare(b.n, 'en', { numeric: true }));
  });
  // The cell grid groups the same items by state.
  let byState = $derived([...items].sort((a, b) => ORDER.indexOf(a.s) - ORDER.indexOf(b.s)));
  let notes = $derived(items.some((l) => l.d));
  let maxItem = $derived(Math.max(1, ...items.map((l) => l.w ?? 1)));

  function open(i: number) {
    path = [...path, i];
    query = '';
    only = null;
    tip = null;
  }
  function up(depth: number) {
    path = path.slice(0, depth);
    query = '';
    only = null;
    tip = null;
  }
  function pick(i: number) {
    panel = i;
    up(0);
  }
  function hover(e: MouseEvent, title: string, state: string, detail?: string, img?: string) {
    const rule = isRules ? rulesText?.get(title) : undefined;
    tip = { title, state, detail, img, rule, x: e.clientX, y: e.clientY };
  }
  // A gap id without its kind ("prose/attacks-alone": "attacks alone"); the section names the kind.
  const pretty = (n: string) => n.replace(/^(prose|keyword|layout|cost|type|quarantine)\//, '').replaceAll('-', ' ');
  const segments = (c: Record<string, number>) => ORDER.filter((s) => c[s]).map((s) => ({ s, n: c[s] }));
</script>

<div class="page">
  <header class="top">
    <div>
      <h1>Coverage</h1>
      <p class="sub">What the engine plays and follows{data ? ` · generated ${data.generated}` : ''}</p>
    </div>
    <a class="btn" href={resolve('/play')}>Back to the simulator</a>
  </header>

  {#if error}
    <p class="error">{error}</p>
  {:else if !data || !view}
    <p class="sub">Loading…</p>
  {:else}
    <section class="kpis" aria-label="Key indicators">
      {#each data.indicators as [k, v]}
        <div class="kpi">
          <span class="kpi-label">{k}</span>
          <span class="kpi-value">{v}</span>
        </div>
      {/each}
    </section>

    <div class="tabbar"><div class="tabs" role="tablist">
      {#each data.panels as p, i}
        <button role="tab" aria-selected={i === panel} class:on={i === panel} onclick={() => pick(i)}>{p.title}</button>
      {/each}
    </div></div>

    <section class="sheet">
      <nav class="crumbs" aria-label="Where you are">
        {#each view.trail as t, d}
          {#if d > 0}<span class="sep" aria-hidden="true">/</span>{/if}
          {#if d < view.trail.length - 1}
            <button class="crumb" onclick={() => up(d)}>{t.n}</button>
          {:else}
            <span class="crumb here">{t.n}</span>
          {/if}
        {/each}
      </nav>

      <div class="headline">
        <span class="hero">{pct(share(view.cnt))}</span>
        <span class="hero-text">
          done · {fmt(done(view.cnt))} of {fmt(sum(view.cnt))}{view.p.kind === 'weighted' ? ' card uses' : ''}
        </span>
      </div>
      <p class="note">{view.p.note}</p>

      <!-- The whole, split by state: a tall segmented bar, its legend below. -->
      <div class="tall" role="img" aria-label={segments(view.cnt).map((g) => `${label(g.s)}: ${fmt(g.n)}`).join(', ')}>
        {#each segments(view.cnt) as g}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <span
            class="seg s-{g.s}"
            style:flex-grow={g.n}
            onmousemove={(e) => hover(e, label(g.s), g.s, `${fmt(g.n)} · ${pct(g.n / sum(view.cnt))}`)}
            onmouseleave={() => (tip = null)}
          >
            {#if g.n / sum(view.cnt) > 0.07}<b>{pct(g.n / sum(view.cnt))}</b>{/if}
          </span>
        {/each}
      </div>
      <div class="legend">
        {#each legend.filter(([s]) => view.cnt[s]) as [s, l]}
          {#if view.leaves}
            <button class="pill" class:off={only && only !== s} aria-pressed={only === s} onclick={() => (only = only === s ? null : s)}>
              <i class="sw s-{s}"></i>{l}<span class="pill-n">{fmt(view.cnt[s] ?? 0)}</span>
            </button>
          {:else}
            <span class="pill static"><i class="sw s-{s}"></i>{l}<span class="pill-n">{fmt(view.cnt[s] ?? 0)}</span></span>
          {/if}
        {/each}
      </div>

      {#if !view.leaves}
        <!-- Sections: one row each, opened by a click. -->
        <div class="rows">
          <div class="row head" aria-hidden="true">
            <span>Section</span><span>States</span><span class="num">Done</span><span class="num">Items</span><span></span>
          </div>
          {#each rows as r (r.i)}
            <button class="row" onclick={() => open(r.i)}>
              <span class="row-name">{r.c.n}</span>
              <span class="row-bar">
                <span class="thin" style:width="{Math.max(6, (100 * sum(r.cnt)) / maxRow)}%">
                  {#each segments(r.cnt) as g}<i class="s-{g.s}" style:flex-grow={g.n}></i>{/each}
                </span>
              </span>
              <span class="num strong">{pct(share(r.cnt))}</span>
              <span class="num">{fmt(sum(r.cnt))}</span>
              <span class="chev" aria-hidden="true">›</span>
            </button>
          {/each}
        </div>
        <p class="footnote">Bar length: the section's size; colours: its items' states. Open a section to see its items.</p>
      {:else}
        <div class="tools">
          <input type="search" placeholder="Search {view.node.n}" bind:value={query} aria-label="Search" />
          <span class="sub">{fmt(items.length)} shown</span>
        </div>

        {#if view.p.kind === 'grid'}
          <!-- Every item a cell, grouped by state. -->
          <div class="waffle" role="img" aria-label="{fmt(items.length)} items by state; the table below lists them">
            {#each byState as l}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <i class="cell s-{l.s}" onmousemove={(e) => hover(e, l.n, l.s, l.d, image(l.i))} onmouseleave={() => (tip = null)}></i>
            {/each}
          </div>
          <table class="table">
            <colgroup>
              <col style:width={isRules ? '88px' : '38%'} />
              {#if isRules}<col />{/if}
              <col style:width="190px" />
              {#if notes}<col style:width={isRules ? '30%' : 'auto'} />{/if}
            </colgroup>
            <thead><tr><th>{isRules ? 'Rule' : 'Name'}</th>{#if isRules}<th>Text</th>{/if}<th>State</th>{#if notes}<th>Note</th>{/if}</tr></thead>
            <tbody>
              {#each items.slice(0, 500) as l}
                <tr
                  onmousemove={(e) => (l.i || isRules) && hover(e, l.n, l.s, l.d, image(l.i))}
                  onmouseleave={() => (tip = null)}
                >
                  <td class="strong nowrap">{l.n}</td>
                  {#if isRules}<td><span class="clamp">{(rulesText?.get(l.n) ?? '').replace(/^\S+\s/, '')}</span></td>{/if}
                  <td class="nowrap"><i class="sw s-{l.s}"></i>{label(l.s)}</td>
                  {#if notes}<td class="sub"><span class="clamp">{l.d ?? ''}</span></td>{/if}
                </tr>
              {/each}
            </tbody>
          </table>
          {#if items.length > 500}<p class="footnote">Showing 500 of {fmt(items.length)}: search to narrow.</p>{/if}
        {:else}
          <!-- Ranked bars: each item sized by the cards that use it. -->
          <div class="ranked">
            {#each items.slice(0, 300) as l}
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <div class="rank" onmousemove={(e) => hover(e, pretty(l.n), l.s, l.d)} onmouseleave={() => (tip = null)}>
                <span class="rank-name" title={l.n}>{pretty(l.n)}</span>
                <span class="rank-bar"><i class="s-{l.s}" style:width="{Math.max(0.5, (100 * (l.w ?? 1)) / maxItem)}%"></i></span>
                <span class="num">{fmt(l.w ?? 1)}</span>
                <span class="rank-state"><i class="sw s-{l.s}"></i>{label(l.s)}</span>
              </div>
            {/each}
          </div>
          {#if items.length > 300}<p class="footnote">Showing the 300 largest of {fmt(items.length)}: search to narrow.</p>{/if}
        {/if}
      {/if}
    </section>

    {#if panel === 2 && path.length === 0 && data.next.length}
      <section class="sheet">
        <h2>Next to build</h2>
        <p class="note">Open gaps that are the only certain gap of the most cards.</p>
        <div class="ranked">
          {#each data.next as g}
            {@const top = Math.max(...data.next.map((x) => x.w))}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="rank" onmousemove={(e) => hover(e, g.n, 'warning', g.d)} onmouseleave={() => (tip = null)}>
              <span class="rank-name">{g.n}</span>
              <span class="rank-bar"><i class="s-warning" style:width="{(100 * g.w) / top}%"></i></span>
              <span class="num">{fmt(g.w)}</span>
              <span class="rank-state sub">cards</span>
            </div>
          {/each}
        </div>
      </section>
    {/if}
  {/if}

  {#if tip}
    <!-- The cursor's point: the tip is anchored to it, below and right, flipped to stay on screen
         (arch: web.table.floats); without anchor positioning, moved back inside the window by its own size. -->
    <div class="tipat" style:--x="{tip.x}px" style:--y="{tip.y}px"></div>
    <div class="tip" class:withimg={tip.img} style:--x="{tip.x}px" style:--y="{tip.y}px">
      {#if tip.img}<img src={tip.img} alt={tip.title} />{/if}
      <span class="tip-title">{tip.title}</span>
      {#if tip.rule}<span class="tip-rule">{tip.rule.replace(/^\S+\s/, '')}</span>{/if}
      <span class="tip-state"><i class="sw s-{tip.state}"></i>{label(tip.state)}</span>
      {#if tip.detail}<span class="tip-detail">{tip.detail}</span>{/if}
    </div>
  {/if}
</div>

<style>
  /* Chart chrome and ink: the dark-surface tokens of the dataviz palette; status colours fixed. */
  .page {
    --plane: #0d0d0d;
    --surface: #1a1a19;
    --raise: #232321;
    --ink: #f0efec;
    --ink-2: #c3c2b7;
    --ink-3: #898781;
    --hair: rgba(255, 255, 255, 0.1);
    --good: #0ca30c;
    --warning: #fab219;
    --critical: #d03b3b;
    --none: #4b4a46;
    font-family: system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif;
    font-size: 14px;
    line-height: 1.45;
    color: var(--ink);
    background: var(--plane);
    block-size: 100dvh;
    overflow-y: auto;
    box-sizing: border-box;
    padding: clamp(20px, 4vi, 32px) 16px clamp(48px, 6vi, 64px);
    /* A container (`coverage`): its tables lay out by the page's width (arch: web.table.layout). */
    container: coverage / inline-size;
  }
  .page > * {
    max-inline-size: 68rem;
    margin-left: auto;
    margin-right: auto;
  }
  .top {
    display: flex;
    justify-content: space-between;
    align-items: flex-end;
    gap: 16px;
    margin-bottom: 24px;
  }
  h1 {
    font-size: 28px;
    font-weight: 650;
    letter-spacing: -0.01em;
    margin: 0;
  }
  h2 {
    font-size: 16px;
    font-weight: 600;
    margin: 0 0 4px;
  }
  .sub {
    color: var(--ink-2);
    margin: 4px 0 0;
  }
  .error {
    color: #f08a7e;
  }
  .btn {
    color: var(--ink);
    text-decoration: none;
    border: 1px solid var(--hair);
    background: var(--surface);
    border-radius: 8px;
    padding: 8px 14px;
    white-space: nowrap;
  }
  .btn:hover {
    background: var(--raise);
  }

  /* Key indicators: a row of stat tiles. */
  .kpis {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 12px;
    margin-bottom: 28px;
  }
  .kpi {
    background: var(--surface);
    border: 1px solid var(--hair);
    border-radius: 10px;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .kpi-label {
    color: var(--ink-2);
    font-size: 13px;
  }
  .kpi-value {
    font-size: 17px;
    font-weight: 600;
    line-height: 1.3;
  }

  .tabbar {
    margin-bottom: 16px;
  }
  .tabs {
    display: flex;
    gap: 4px;
    padding: 4px;
    background: var(--surface);
    border: 1px solid var(--hair);
    border-radius: 10px;
    width: fit-content;
    max-width: 100%;
    flex-wrap: wrap;
  }
  .tabs button {
    font: inherit;
    font-weight: 500;
    color: var(--ink-2);
    background: transparent;
    border: 0;
    border-radius: 7px;
    padding: 7px 14px;
    cursor: pointer;
  }
  .tabs button:hover {
    color: var(--ink);
  }
  .tabs button.on {
    color: var(--ink);
    background: var(--raise);
    box-shadow: inset 0 0 0 1px var(--hair);
  }

  .sheet {
    background: var(--surface);
    border: 1px solid var(--hair);
    border-radius: 12px;
    padding: 20px 24px 24px;
    margin-bottom: 16px;
  }
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    margin-bottom: 14px;
    font-size: 13px;
  }
  .crumb {
    font: inherit;
    color: var(--ink-2);
    background: none;
    border: 0;
    padding: 2px 4px;
    border-radius: 4px;
    cursor: pointer;
  }
  .crumb:hover {
    color: var(--ink);
    background: var(--raise);
  }
  .crumb.here {
    color: var(--ink);
    font-weight: 600;
    cursor: default;
  }
  .sep {
    color: var(--ink-3);
  }
  .headline {
    display: flex;
    align-items: baseline;
    gap: 12px;
    flex-wrap: wrap;
  }
  .hero {
    font-size: 48px;
    font-weight: 650;
    line-height: 1.05;
    letter-spacing: -0.02em;
  }
  .hero-text {
    color: var(--ink-2);
    font-size: 15px;
  }
  .note {
    color: var(--ink-2);
    margin: 8px 0 16px;
  }
  .footnote {
    color: var(--ink-3);
    font-size: 13px;
    margin: 12px 0 0;
  }

  /* The tall segmented bar of the whole, and its legend. */
  .tall {
    display: flex;
    gap: 2px;
    height: 28px;
  }
  .seg {
    min-width: 3px;
    border-radius: 4px;
    display: flex;
    align-items: center;
    padding-left: 8px;
    font-size: 13px;
  }
  .seg b {
    font-weight: 600;
    color: #fff;
  }
  .seg.s-warning b {
    color: #0b0b0b;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin: 12px 0 20px;
  }
  .pill {
    font: inherit;
    font-size: 13px;
    color: var(--ink);
    display: inline-flex;
    align-items: center;
    gap: 8px;
    background: var(--raise);
    border: 1px solid var(--hair);
    border-radius: 999px;
    padding: 4px 12px 4px 10px;
    cursor: pointer;
  }
  .pill.static {
    cursor: default;
  }
  .pill.off {
    opacity: 0.45;
  }
  .pill-n {
    color: var(--ink-2);
    font-variant-numeric: tabular-nums;
  }
  .sw {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 3px;
    flex: none;
    vertical-align: -1px;
    margin-right: 6px;
  }
  .pill .sw,
  .tip-state .sw,
  .rank-state .sw {
    margin-right: 0;
  }

  /* Section rows. */
  .rows {
    display: flex;
    flex-direction: column;
  }
  .row {
    display: grid;
    grid-template-columns: minmax(160px, 1.4fr) 3fr 64px 80px 16px;
    align-items: center;
    gap: 16px;
    padding: 10px 8px;
    font: inherit;
    color: var(--ink);
    text-align: left;
    background: none;
    border: 0;
    border-top: 1px solid var(--hair);
    cursor: pointer;
  }
  .row:hover {
    background: var(--raise);
  }
  .row:hover .chev {
    color: var(--ink);
  }
  .row.head {
    cursor: default;
    border-top: 0;
    color: var(--ink-3);
    font-size: 12px;
    padding-top: 0;
    padding-bottom: 6px;
  }
  .row.head:hover {
    background: none;
  }
  .row-name {
    font-weight: 500;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .thin {
    display: flex;
    gap: 2px;
    height: 8px;
  }
  .thin i {
    display: block;
    min-width: 2px;
    border-radius: 999px;
  }
  .num {
    text-align: right;
    font-variant-numeric: tabular-nums;
    color: var(--ink-2);
  }
  .strong {
    color: var(--ink);
    font-weight: 600;
  }
  .chev {
    color: var(--ink-3);
    font-size: 18px;
    line-height: 1;
  }

  /* The bottom level. */
  .tools {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-bottom: 16px;
  }
  .tools input {
    font: inherit;
    color: var(--ink);
    background: var(--plane);
    border: 1px solid var(--hair);
    border-radius: 8px;
    padding: 8px 12px;
    width: min(360px, 100%);
  }
  .tools input:focus {
    outline: 2px solid var(--ink-2);
    outline-offset: 1px;
  }
  .waffle {
    display: grid;
    grid-template-columns: repeat(auto-fill, 14px);
    gap: 2px;
    margin-bottom: 20px;
  }
  .cell {
    display: block;
    width: 14px;
    height: 14px;
    border-radius: 3px;
  }
  .cell:hover {
    outline: 2px solid var(--ink);
    outline-offset: 0;
  }
  .table {
    width: 100%;
    table-layout: fixed;
    border-collapse: collapse;
    font-size: 13px;
  }
  .table th {
    text-align: left;
    color: var(--ink-3);
    font-weight: 500;
    font-size: 12px;
    padding: 0 8px 6px;
  }
  .table td {
    border-top: 1px solid var(--hair);
    padding: 7px 8px;
    vertical-align: top;
  }
  .ranked {
    display: flex;
    flex-direction: column;
  }
  .rank {
    display: grid;
    grid-template-columns: minmax(180px, 1.3fr) 3fr 64px 130px;
    gap: 16px;
    align-items: center;
    padding: 6px 8px;
    border-top: 1px solid var(--hair);
  }
  .rank:hover {
    background: var(--raise);
  }
  .rank-name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .rank-bar {
    height: 12px;
  }
  .rank-bar i {
    display: block;
    height: 100%;
    border-radius: 0 4px 4px 0;
  }
  .rank-state {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink-2);
    font-size: 13px;
  }

  .tipat {
    position: fixed;
    left: var(--x);
    top: var(--y);
    anchor-name: --tip-at;
    pointer-events: none;
  }
  .tip {
    --gap: var(--sp-4);
    position: fixed;
    z-index: 50;
    left: calc(var(--x) + var(--gap));
    top: calc(var(--y) + var(--gap));
    translate: min(0px, calc(100vw - var(--x) - var(--gap) - 100% - var(--sp-2))) min(0px, calc(100dvh - var(--y) - var(--gap) - 100% - var(--sp-2)));
    width: max-content;
    max-width: min(20rem, calc(100vw - 2 * var(--sp-2)));
    background: var(--raise);
    border: 1px solid var(--hair);
    border-radius: 8px;
    padding: 10px 12px;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5);
    display: flex;
    flex-direction: column;
    gap: 4px;
    pointer-events: none;
  }
  @supports (position-anchor: --a) {
    .tip {
      left: auto;
      top: auto;
      translate: none;
      position-anchor: --tip-at;
      position-area: block-end span-inline-end;
      position-try-fallbacks: flip-inline, flip-block, flip-block flip-inline;
      margin: var(--gap);
    }
  }
  /* A card's tip: the card at a readable size (a card's shape), its caption under it. */
  .tip.withimg {
    width: 16rem;
  }
  .tip img {
    display: block;
    width: 100%;
    height: auto;
    aspect-ratio: var(--card-ratio);
    border-radius: 10px;
    background: var(--plane);
  }
  .tip-rule {
    font-size: 13px;
    line-height: 1.5;
    color: var(--ink);
  }
  .clamp {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
    overflow-wrap: anywhere;
    line-height: 1.5;
  }
  .nowrap {
    white-space: nowrap;
  }
  .table tbody tr:hover td {
    background: var(--raise);
  }
  .tip-title {
    font-weight: 600;
  }
  .tip-state {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    color: var(--ink-2);
    font-size: 13px;
  }
  .tip-detail {
    color: var(--ink-2);
    font-size: 13px;
  }

  /* Status fills; "implemented, no test" is the good green with a hatch (not colour alone). */
  .s-good,
  .s-good-untested {
    background-color: var(--good);
  }
  .s-good-untested {
    background-image: repeating-linear-gradient(45deg, transparent 0 3px, rgba(0, 0, 0, 0.4) 3px 5px);
  }
  .s-warning {
    background-color: var(--warning);
  }
  .s-critical {
    background-color: var(--critical);
  }
  .s-none {
    background-color: var(--none);
  }

  @container coverage (inline-size < 45rem) {
    .hero {
      font-size: 40px;
    }
    .sheet {
      padding: 16px;
    }
    .row {
      grid-template-columns: 1fr 56px 16px;
      row-gap: 8px;
    }
    .row-bar {
      grid-column: 1 / -1;
      grid-row: 2;
    }
    .row > .num:not(.strong) {
      display: none;
    }
    .row.head {
      display: none;
    }
    .rank {
      grid-template-columns: 1fr 56px;
      row-gap: 6px;
    }
    .rank-bar {
      grid-column: 1 / -1;
      grid-row: 2;
    }
    .rank-state {
      display: none;
    }
  }
</style>
