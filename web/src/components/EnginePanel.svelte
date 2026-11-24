<script lang="ts">
  // The engine panel (a debugger): the timeline of decisions (click to rewind), the continuation
  // stack, the events of the last action with their envelopes, and the inspector.
  import { game } from '../lib/game.svelte';
  import { ui } from '../lib/ui.svelte';
  import type { Debug, Inspect, TreeNode } from '../lib/types';

  let debug = $state.raw<Debug | null>(null);
  let tree = $state.raw<{ nodes: TreeNode[]; current: number } | null>(null);
  let inspected = $state.raw<Inspect | null>(null);
  let open = $state<Set<string>>(new Set());

  $effect(() => {
    void game.tick;
    if (!game.state || game.history) return;
    debug = game.debug();
    tree = game.tree();
  });
  $effect(() => {
    inspected = ui.inspecting ? game.inspect(ui.inspecting) : null;
  });

  // Depth-first, the current path straight down, other branches indented once.
  const lines = $derived.by(() => {
    if (!tree) return [];
    const kids: Record<number, TreeNode[]> = {};
    for (const n of tree.nodes) (kids[n[1]] ||= []).push(n);
    const out: { n: TreeNode; indent: number; branch: boolean }[] = [];
    const walk = (parent: number, indent: number) => {
      const list = (kids[parent] ?? []).sort((a, b) => Number(b[4]) - Number(a[4]) || a[0] - b[0]);
      list.forEach((n, k) => {
        const ind = indent + (k > 0 ? 1 : 0);
        out.push({ n, indent: ind, branch: k > 0 });
        walk(n[0], ind);
      });
    };
    walk(0, 0);
    return out;
  });
  // The timeline follows the last decision ("now"; other branches are listed below it), unless
  // scrolled away from it to read.
  let timeline: HTMLDivElement | undefined = $state();
  let pinned = true;
  function nowTop(box: HTMLDivElement): number {
    const now = box.querySelector<HTMLElement>('.now');
    if (!now) return box.scrollHeight;
    const bottom = now.getBoundingClientRect().bottom - box.getBoundingClientRect().top + box.scrollTop;
    return Math.max(0, bottom + 8 - box.clientHeight);
  }
  function onTimelineScroll() {
    if (timeline) pinned = Math.abs(timeline.scrollTop - Math.min(nowTop(timeline), timeline.scrollHeight - timeline.clientHeight)) < 30;
  }
  $effect(() => {
    void lines;
    if (timeline && pinned) timeline.scrollTop = nowTop(timeline);
  });
  const toggle = (k: string) => {
    const s = new Set(open);
    s.has(k) ? s.delete(k) : s.add(k);
    open = s;
  };
</script>

<div class="engine" class:watching={!!game.watch}>
  <div class="bar">
    <b>ENGINE</b>
    {#if debug}
      <span>hash <code>{debug.hash}</code> · {debug.events} events · {debug.answers} answers · {debug.nodes} nodes · {debug.snapshots} snapshots · last action <code>{game.engineMs.toFixed(1)} ms</code></span>
    {/if}
    <span class="grow"></span>
    <span>right-click a card to inspect · click the timeline to rewind</span>
    <button onclick={() => (ui.engineOpen = false)}>Close</button>
  </div>
  <div class="cols">
    <div class="col" bind:this={timeline} onscroll={onTimelineScroll}>
      <h4>Timeline (your decisions)</h4>
      {#if tree?.current === 0}<div class="now">▶ now (start)</div>{/if}
      {#each lines as { n, indent, branch } (n[0])}
        <button class="tl" class:off={!n[4]} class:cur={n[0] === tree?.current} style:padding-left="{4 + indent * 14}px" onclick={() => game.rewindTo(n[0])} title="Rewind to just before this decision">
          <span class="tn">T{n[2]}</span><span class="c{n[3]}">P{n[3] + 1}</span><span>{branch ? '⎇ ' : ''}{n[5]}</span>
        </button>
        {#if n[0] === tree?.current}<div class="now" style:padding-left="{4 + indent * 14}px">▶ now</div>{/if}
      {:else}
        <div class="hint">No decisions yet.</div>
      {/each}
    </div>
    <div class="col">
      <h4>Continuation stack (top first)</h4>
      {#each debug?.frames ?? [] as f, i (i)}
        <button class="frame" class:x={open.has('f' + i)} onclick={() => toggle('f' + i)}><b>{f.name}</b><pre>{f.detail}</pre></button>
      {:else}
        <div class="hint">empty (game over)</div>
      {/each}
    </div>
    <div class="col">
      <h4>Trace: events of the last action</h4>
      {#each debug?.batches ?? [] as b, i (i)}
        <div class="batch">
          <div class="bh">BATCH {b.batch}</div>
          {#each b.events as e (e.id)}
            <button class="ev" class:x={open.has('e' + e.id)} onclick={() => toggle('e' + e.id)}>
              <span class="id">#{e.id}</span> {e.private ? '🔒 ' : ''}{e.text}<span class="cause">{e.cause}</span>
              {#if e.lineage !== e.id}<div class="rep">↳ replaces #{e.lineage} (614)</div>{/if}
              <pre>{e.raw}</pre>
            </button>
          {/each}
        </div>
      {:else}
        <div class="hint">No events since the last action.</div>
      {/each}
    </div>
    <div class="col">
      {#if inspected}
        <h4>Inspector · {inspected.name}</h4>
        <div class="two">
          <div><div class="hint">Printed (card definition)</div><pre>{inspected.printed}</pre></div>
          <div><div class="hint">Projected (613 layers applied)</div><pre>{inspected.projected}</pre></div>
        </div>
        <div class="hint">View</div>
        <pre>{inspected.view}</pre>
      {:else}
        <h4>Inspector</h4>
        <div class="hint">Right-click a card.</div>
      {/if}
    </div>
  </div>
</div>

<style>
  .engine {
    position: fixed;
    left: var(--left-w);
    right: var(--right-w);
    bottom: 0;
    height: 44vh;
    z-index: 28;
    display: flex;
    flex-direction: column;
    background: #0a0d0c;
    border-top: 2px solid #6b4ea0;
    box-shadow: 0 -10px 30px rgba(0, 0, 0, 0.6);
    font-size: 12px;
  }
  /* Above the watch bar. */
  .engine.watching {
    bottom: 60px;
  }
  /* Phones: the whole screen, one column. */
  @media (max-width: 760px), (max-height: 520px) {
    .engine {
      top: 0;
      height: auto;
      z-index: 60;
    }
    .cols {
      grid-template-columns: 1fr;
      overflow-y: auto;
    }
    .col {
      max-height: none;
      overflow: visible;
      border-right: none;
      border-bottom: 1px solid #1f2622;
    }
    .bar button {
      min-height: 40px;
    }
  }
  .bar {
    display: flex;
    gap: 14px;
    align-items: center;
    padding: 5px 10px;
    background: #14121c;
    border-bottom: 1px solid #2c2540;
    color: var(--muted);
    flex-wrap: wrap;
  }
  .bar b {
    color: #c9b6ff;
    letter-spacing: 0.08em;
  }
  .bar code {
    color: var(--text);
  }
  .grow {
    flex: 1;
  }
  .cols {
    flex: 1;
    display: grid;
    grid-template-columns: 1.2fr 1fr 1.5fr 1.2fr;
    min-height: 0;
  }
  .col {
    overflow: auto;
    border-right: 1px solid #1f2622;
    padding: 6px 8px;
    min-height: 0;
  }
  h4 {
    margin: 0 0 5px;
    font-size: 10px;
    letter-spacing: 0.14em;
    text-transform: uppercase;
    color: #9d8ad8;
    position: sticky;
    top: -6px;
    background: #0a0d0c;
    padding: 3px 0;
  }
  .tl,
  .frame,
  .ev {
    display: flex;
    gap: 6px;
    width: 100%;
    text-align: left;
    background: none;
    border: none;
    border-radius: 4px;
    padding: 1px 4px;
    white-space: nowrap;
    font-size: 12px;
  }
  .tl:hover,
  .ev:hover {
    background: #1d2421;
  }
  .tl.off {
    opacity: 0.55;
  }
  .tl.cur {
    background: #2a2440;
    outline: 1px solid #6b4ea0;
  }
  .tn {
    color: var(--muted);
    min-width: 28px;
  }
  .now {
    color: #c9b6ff;
    font-weight: 700;
    padding: 1px 4px;
  }
  .frame {
    display: block;
    padding: 3px 5px;
    border-left: 3px solid #6b4ea0;
    margin-bottom: 3px;
    background: #121816;
    border-radius: 0;
  }
  .frame:first-of-type {
    border-left-color: var(--pick);
  }
  pre {
    margin: 3px 0 0;
    white-space: pre-wrap;
    word-break: break-all;
    color: var(--muted);
    font: 11px/1.35 ui-monospace, monospace;
  }
  .frame pre,
  .ev pre {
    display: none;
  }
  .frame.x pre,
  .ev.x pre {
    display: block;
  }
  .batch {
    margin-bottom: 6px;
    border: 1px solid #1f2622;
    border-radius: 5px;
  }
  .bh {
    padding: 1px 6px;
    background: #121816;
    color: var(--muted);
    font-size: 10px;
    letter-spacing: 0.1em;
  }
  .ev {
    display: block;
    white-space: normal;
  }
  .cause {
    color: #9d8ad8;
    font-size: 10px;
    margin-left: 4px;
  }
  .id {
    color: #56615c;
    font-size: 10px;
  }
  .rep {
    color: var(--pick);
    font-size: 11px;
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
  .col pre {
    color: #cfd5d0;
  }
</style>
