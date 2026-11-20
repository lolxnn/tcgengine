<script lang="ts">
  // The coverage map as a page (#coverage): the four panels of docs/coverage.svg, browsable.
  // Data: public/coverage.json, written by scripts/coverage-map.py. Click a block to zoom into
  // it; the breadcrumb goes back; at the bottom level each item is a cell with its details on
  // hover, and a searchable list.

  type Leaf = { n: string; s: string; w?: number; d?: string };
  type Node = { n: string; c: (Node | Leaf)[] };
  type Panel = { title: string; kind: 'grid' | 'weighted'; note: string; legend: [string, string][]; c: Node[] };
  type Data = {
    generated: string;
    indicators: [string, string][];
    next: { n: string; w: number; d: string }[];
    panels: Panel[];
  };

  const STATES = ['good', 'good-untested', 'warning', 'critical', 'none'];

  let data = $state<Data | null>(null);
  let error = $state('');
  let panel = $state(0);
  let path = $state<number[]>([]);
  let hover = $state<{ leaf: Leaf; x: number; y: number } | null>(null);
  let query = $state('');
  let only = $state<string | null>(null);
  let width = $state(900);

  fetch('./coverage.json')
    .then((r) => (r.ok ? r.json() : Promise.reject(new Error(`coverage.json: ${r.status}`))))
    .then((d: Data) => (data = d))
    .catch((e) => (error = `${e}. Run scripts/coverage-map.py to write web/public/coverage.json.`));

  const isLeaf = (x: Node | Leaf): x is Leaf => !('c' in x);
  const weight = (x: Node | Leaf): number => (isLeaf(x) ? (x.w ?? 1) : x.c.reduce((a, c) => a + weight(c), 0));
  function counts(x: Node | Leaf, out: Record<string, number> = {}): Record<string, number> {
    if (isLeaf(x)) out[x.s] = (out[x.s] ?? 0) + (x.w ?? 1);
    else for (const c of x.c) counts(c, out);
    return out;
  }
  const done = (c: Record<string, number>) => (c['good'] ?? 0) + (c['good-untested'] ?? 0);
  const total = (c: Record<string, number>) => Object.values(c).reduce((a, b) => a + b, 0);
  const pct = (c: Record<string, number>) => (total(c) ? (100 * done(c)) / total(c) : 0);

  let current = $derived.by(() => {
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
    return { panel: p, node, trail };
  });
  let atLeaves = $derived(!!current && current.node.c.every(isLeaf));
  let leaves = $derived(
    current && atLeaves
      ? (current.node.c as Leaf[]).filter(
          (l) => (!only || l.s === only) && (!query || l.n.toLowerCase().includes(query.toLowerCase())),
        )
      : [],
  );

  // Squarified treemap (Bruls, Huizing, van Wijk), as scripts/coverage-map.py draws it.
  type Rect = { x: number; y: number; w: number; h: number };
  function squarify(sizes: number[], x: number, y: number, w: number, h: number): Rect[] {
    const sum = sizes.reduce((a, b) => a + b, 0);
    if (!sum) return sizes.map(() => ({ x, y, w: 0, h: 0 }));
    const areas = sizes.map((s) => (s * w * h) / sum);
    const out: Rect[] = [];
    const worst = (row: number[], side: number) => {
      const s = row.reduce((a, b) => a + b, 0);
      return Math.max(...row.map((a) => Math.max((side * side * a) / (s * s), (s * s) / (side * side * a))));
    };
    let i = 0;
    while (i < areas.length) {
      const side = Math.min(w, h);
      const row = [areas[i++]];
      while (i < areas.length && worst([...row, areas[i]], side) <= worst(row, side)) row.push(areas[i++]);
      const s = row.reduce((a, b) => a + b, 0);
      if (w >= h) {
        const cw = s / h;
        let cy = y;
        for (const a of row) {
          out.push({ x, y: cy, w: cw, h: a / cw });
          cy += a / cw;
        }
        x += cw;
        w -= cw;
      } else {
        const rh = s / w;
        let cx = x;
        for (const a of row) {
          out.push({ x: cx, y, w: a / rh, h: rh });
          cx += a / rh;
        }
        y += rh;
        h -= rh;
      }
    }
    return out;
  }

  const HEIGHT = 520;
  // Blocks for the current node's children (sorted by weight, largest first).
  let blocks = $derived.by(() => {
    if (!current) return [];
    const kids = current.node.c.map((c, i) => ({ c, i, w: weight(c) })).filter((k) => k.w > 0);
    if (!atLeaves || current.panel.kind === 'weighted') kids.sort((a, b) => b.w - a.w);
    if (atLeaves && current.panel.kind === 'grid') return [];
    const rects = squarify(
      kids.map((k) => k.w),
      0,
      0,
      width,
      HEIGHT,
    );
    return kids.map((k, j) => ({ ...k, r: rects[j], cnt: counts(k.c) }));
  });
  // At the bottom of a grid panel: equal cells, as large as fit.
  let cell = $derived.by(() => {
    const n = leaves.length;
    if (!n) return 0;
    // Each cell takes its size plus the 2px gap.
    const fits = (s: number) => Math.floor((width + 2) / (s + 2)) * Math.floor((HEIGHT + 2) / (s + 2)) >= n;
    let size = Math.min(48, Math.floor(Math.sqrt((width * HEIGHT) / n)));
    while (size > 3 && !fits(size)) size--;
    return size;
  });

  function zoom(i: number) {
    path = [...path, i];
    query = '';
    only = null;
  }
  function back(depth: number) {
    path = path.slice(0, depth);
    query = '';
    only = null;
  }
  function pick(i: number) {
    panel = i;
    back(0);
  }
  function show(e: MouseEvent, leaf: Leaf) {
    hover = { leaf, x: e.clientX, y: e.clientY };
  }
  const label = (s: string) => current?.panel.legend.find(([k]) => k === s)?.[1] ?? s;
</script>

<div class="page">
  <header>
    <div>
      <h1>Coverage</h1>
      <p class="muted">
        What the engine plays and follows{#if data}, generated {data.generated}{/if}. Click a block to zoom in.
      </p>
    </div>
    <a class="back" href="./">← Simulator</a>
  </header>

  {#if error}
    <p class="error">{error}</p>
  {:else if !data || !current}
    <p class="muted">Loading…</p>
  {:else}
    <section class="tiles">
      {#each data.indicators as [k, v]}
        <div class="tile"><span class="muted">{k}</span><strong>{v}</strong></div>
      {/each}
    </section>

    <nav class="tabs">
      {#each data.panels as p, i}
        <button class:on={i === panel} onclick={() => pick(i)}>{p.title}</button>
      {/each}
    </nav>

    <div class="crumbs">
      {#each current.trail as t, d}
        {#if d > 0}<span class="muted">›</span>{/if}
        <button class="crumb" disabled={d === current.trail.length - 1} onclick={() => back(d)}>{t.n}</button>
      {/each}
      <span class="muted">
        — {pct(counts(current.node)).toFixed(1)}% done ({done(counts(current.node)).toLocaleString()} of
        {total(counts(current.node)).toLocaleString()}{current.panel.kind === 'weighted' ? ' cards' : ''})
      </span>
    </div>
    <p class="muted note">{current.panel.note}</p>

    <div class="legend">
      {#each current.panel.legend as [s, l]}
        <button class="key" class:dim={only && only !== s} disabled={!atLeaves} onclick={() => (only = only === s ? null : s)}>
          <i class="sw s-{s}"></i>{l}
        </button>
      {/each}
    </div>

    <div class="map" bind:clientWidth={width} style:height="{HEIGHT}px">
      {#if !atLeaves || current.panel.kind === 'weighted'}
        {#each blocks as b (b.i)}
          {@const leaf = isLeaf(b.c)}
          <!-- svelte-ignore a11y_no_static_element_interactions -->
          <div
            class="block {leaf ? `s-${(b.c as Leaf).s}` : ''}"
            class:leaf
            class:dim={leaf && only && (b.c as Leaf).s !== only}
            style:left="{b.r.x}px"
            style:top="{b.r.y}px"
            style:width="{b.r.w}px"
            style:height="{b.r.h}px"
            role="button"
            tabindex="0"
            onclick={() => !leaf && zoom(b.i)}
            onkeydown={(e) => e.key === 'Enter' && !leaf && zoom(b.i)}
            onmousemove={(e) => leaf && show(e, b.c as Leaf)}
            onmouseleave={() => (hover = null)}
          >
            {#if leaf}
              {#if b.r.w > 40 && b.r.h > 16}<span class="name">{b.c.n}</span>{/if}
            {:else}
              {@const st = STATES.filter((s) => b.cnt[s])}
              {@const areas = squarify(st.map((s) => b.cnt[s]), 0, 0, Math.max(b.r.w - 4, 0), Math.max(b.r.h - 4, 0))}
              {#each st as s, j}
                <i
                  class="area s-{s}"
                  style:left="{areas[j].x + 2}px"
                  style:top="{areas[j].y + 2}px"
                  style:width="{Math.max(areas[j].w - 1, 0)}px"
                  style:height="{Math.max(areas[j].h - 1, 0)}px"
                ></i>
              {/each}
              {#if b.r.w > 50 && b.r.h > 30}
                <span class="label">
                  <span class="name">{b.c.n}</span>
                  <span class="pct">{pct(b.cnt).toFixed(0)}% done · {total(b.cnt).toLocaleString()}</span>
                </span>
              {/if}
            {/if}
          </div>
        {/each}
      {:else}
        <div class="cells" style:grid-template-columns="repeat(auto-fill, {cell}px)">
          {#each leaves as l}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <i
              class="cell s-{l.s}"
              style:width="{cell}px"
              style:height="{cell}px"
              onmousemove={(e) => show(e, l)}
              onmouseleave={() => (hover = null)}
            ></i>
          {/each}
        </div>
      {/if}
    </div>

    {#if atLeaves}
      <div class="listhead">
        <input placeholder="Search {current.node.n}…" bind:value={query} />
        <span class="muted">{leaves.length.toLocaleString()} shown</span>
      </div>
      <ul class="list">
        {#each leaves.slice(0, 600) as l}
          <li><i class="sw s-{l.s}"></i><span>{l.n}</span><span class="muted">{label(l.s)}{l.d ? ` — ${l.d}` : ''}</span></li>
        {/each}
        {#if leaves.length > 600}<li class="muted">… and {(leaves.length - 600).toLocaleString()} more (search to narrow)</li>{/if}
      </ul>
    {/if}

    {#if panel === 2 && path.length === 0}
      <h2>Next to build</h2>
      <p class="muted note">Open gaps that are the only certain gap of the most cards.</p>
      <ul class="list">
        {#each data.next as g}
          <li><i class="sw s-warning"></i><span>{g.n}</span><span class="muted">{g.w.toLocaleString()} cards — {g.d}</span></li>
        {/each}
      </ul>
    {/if}
  {/if}

  {#if hover}
    <div class="tip" style:left="{Math.min(hover.x + 14, innerWidth - 330)}px" style:top="{hover.y + 14}px">
      <strong>{hover.leaf.n}</strong>
      <span><i class="sw s-{hover.leaf.s}"></i>{label(hover.leaf.s)}</span>
      {#if hover.leaf.d}<span class="muted">{hover.leaf.d}</span>{/if}
    </div>
  {/if}
</div>

<style>
  .page {
    max-width: 1200px;
    margin: 0 auto;
    padding: 16px;
    min-height: 100vh;
    box-sizing: border-box;
    overflow-y: auto;
    height: 100vh;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
  }
  h1 {
    margin: 0 0 4px;
    font-size: 22px;
  }
  h2 {
    font-size: 16px;
    margin: 24px 0 4px;
  }
  .muted {
    color: var(--muted);
  }
  .error {
    color: #ff8a7a;
  }
  .back {
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 6px 12px;
    text-decoration: none;
    white-space: nowrap;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 8px;
    margin: 16px 0;
  }
  .tile {
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 2px;
    font-size: 12px;
  }
  .tile strong {
    font-size: 14px;
    color: var(--text);
  }
  .tabs {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-bottom: 8px;
  }
  .tabs button,
  .crumb,
  .key {
    background: var(--panel);
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 5px 10px;
    cursor: pointer;
    font: inherit;
  }
  .tabs button.on {
    border-color: var(--act);
  }
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    font-size: 14px;
  }
  .crumb {
    padding: 3px 8px;
  }
  .crumb:disabled {
    cursor: default;
    border-color: transparent;
    font-weight: 600;
  }
  .note {
    margin: 6px 0;
    font-size: 13px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-bottom: 8px;
    font-size: 12px;
  }
  .key {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
  }
  .key:disabled {
    cursor: default;
  }
  .key.dim {
    opacity: 0.4;
  }
  .sw {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 2px;
    flex: none;
  }
  .map {
    position: relative;
    width: 100%;
  }
  .block {
    position: absolute;
    box-sizing: border-box;
    border: 2px solid var(--bg);
    border-radius: 4px;
    background: var(--panel);
    overflow: hidden;
    cursor: pointer;
    display: flex;
    flex-direction: column;
    padding: 4px 6px 12px;
    font-size: 12px;
    color: var(--text);
  }
  .block:not(.leaf):hover {
    outline: 2px solid var(--act);
    outline-offset: -2px;
  }
  .block.leaf {
    cursor: default;
    color: #0b0b0b;
  }
  .block.dim {
    opacity: 0.25;
  }
  .block .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .block .pct {
    color: var(--muted);
  }
  .area {
    position: absolute;
    display: block;
    border-radius: 2px;
    opacity: 0.55;
  }
  .block:not(.leaf):hover .area {
    opacity: 0.75;
  }
  .label {
    position: relative;
    align-self: flex-start;
    display: flex;
    flex-direction: column;
    max-width: 100%;
    background: rgba(11, 15, 14, 0.82);
    border-radius: 4px;
    padding: 2px 6px;
  }
  .label .pct {
    color: var(--text);
    opacity: 0.85;
  }
  .cells {
    display: grid;
    gap: 2px;
  }
  .cell {
    display: block;
    border-radius: 2px;
  }
  .listhead {
    display: flex;
    gap: 12px;
    align-items: center;
    margin: 12px 0 6px;
  }
  .listhead input {
    background: var(--panel);
    color: var(--text);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 6px 10px;
    font: inherit;
    width: min(360px, 100%);
  }
  .list {
    list-style: none;
    padding: 0;
    margin: 0;
    font-size: 13px;
  }
  .list li {
    display: flex;
    gap: 8px;
    align-items: baseline;
    padding: 3px 0;
    border-bottom: 1px solid var(--line);
  }
  .list li > span:first-of-type {
    min-width: 220px;
  }
  .tip {
    position: fixed;
    z-index: 50;
    max-width: 310px;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 8px 10px;
    box-shadow: var(--shadow);
    display: flex;
    flex-direction: column;
    gap: 4px;
    font-size: 12px;
    pointer-events: none;
  }
  .tip span {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .s-good,
  .s-good-untested {
    background: #0ca30c;
  }
  .s-good-untested {
    background-image: repeating-linear-gradient(45deg, transparent 0 3px, rgba(0, 0, 0, 0.35) 3px 4px);
  }
  .s-warning {
    background: #fab219;
  }
  .s-critical {
    background: #d03b3b;
  }
  .s-none {
    background: #4a4945;
  }
  @media (max-width: 640px) {
    .list li {
      flex-direction: column;
      gap: 2px;
    }
  }
</style>
