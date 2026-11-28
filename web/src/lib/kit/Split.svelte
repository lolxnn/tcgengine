<script lang="ts" generics="Id extends string">
  // Regions side by side (or one under another), a handle between each two: how every region of the
  // game screen is laid out and resized (docs/architectures/web.md §6.4, "The table's regions").
  //
  // - Each region is a grid track `minmax(FLOOR, SHARE fr)`. The FLOOR is CSS: `--floor-<id>` (else
  //   `--floor`, else 0), set by the parent from what the region's content needs at least. The SHARE is
  //   the caller's (kept wherever it likes); regions above their floors share the room by it.
  // - A handle moves shares only, and reads them back from the two regions' laid-out sizes: dragged
  //   past a floor it stops there, and answers at once when dragged back. No limit is a number in script.
  // - The axis is `axis`, unless CSS says otherwise: a parent sets `--split-axis: x | y` (a container
  //   query: the stack under the players on a narrow board), read through `cssValue`. Each region
  //   resets it, so a Split inside a region keeps its own.
  // - A region not in `regions` takes no room (the stack while empty).
  //
  //   <Split regions={['players', 'stack']} shares={table.split('board')} axis="x" label={…}
  //          onchange={(s) => table.set('board', s)} ondone={() => table.save()}>
  //     {#snippet region(id)}{#if id === 'players'}…{:else}…{/if}{/snippet}
  //   </Split>
  import type { Snippet } from 'svelte';
  import { cssValue } from './cssValue.svelte';
  import Splitter from './Splitter.svelte';

  let {
    regions,
    shares,
    axis = 'x',
    label,
    onchange,
    ondone,
    region,
    class: cls = '',
  }: {
    regions: Id[];
    /** Each region's share (1 when missing). */
    shares: Partial<Record<Id, number>>;
    axis?: 'x' | 'y';
    /** The handles' name, for assistive technology and the tooltip. */
    label: string;
    onchange: (shares: Record<string, number>) => void;
    ondone?: () => void;
    region: Snippet<[Id]>;
    class?: string;
  } = $props();

  let box = $state<HTMLDivElement>();
  const css = cssValue(() => box, '--split-axis', '');
  const dir = $derived<'x' | 'y'>(css.value === 'x' || css.value === 'y' ? css.value : axis);
  const share = (id: Id) => shares[id] ?? 1;
  // Over the regions shown (one alone takes it all: `0.74fr` alone would take 74% of the room).
  const total = $derived(regions.reduce((n, id) => n + share(id), 0) || 1);
  const template = $derived(
    regions.map((id) => `minmax(var(--floor-${id}, var(--floor, 0px)), ${share(id) / total}fr)`).join(' var(--handle) '),
  );
  const els: Partial<Record<Id, HTMLElement>> = $state({});

  /** The handle after region `i` moved by `d` px. */
  function move(i: number, d: number) {
    const [a, b] = [regions[i], regions[i + 1]];
    const [ea, eb] = [els[a], els[b]];
    if (!ea || !eb) return;
    const size = (e: HTMLElement) => (dir === 'x' ? e.getBoundingClientRect().width : e.getBoundingClientRect().height);
    const [sa, sb] = [size(ea), size(eb)];
    if (sa + sb <= 0) return;
    const now = Math.max(0, Math.min(sa + sb, sa + d));
    const pair = share(a) + share(b);
    const next: Record<string, number> = {};
    for (const id of regions) next[id] = share(id);
    next[a] = (pair * now) / (sa + sb);
    next[b] = pair - next[a];
    onchange({ ...(shares as Record<string, number>), ...next });
  }
</script>

<div bind:this={box} class="split {dir} {cls}" style:--template={template}>
  {#each regions as id, i (id)}
    {#if i}<Splitter axis={dir} {label} onmove={(d) => move(i - 1, d)} {ondone} />{/if}
    <div class="region" data-region={id} bind:this={els[id]}>{@render region(id)}</div>
  {/each}
</div>

<style>
  .split {
    display: grid;
    min-inline-size: 0;
    min-block-size: 0;
  }
  .x {
    grid-template-columns: var(--template);
  }
  .y {
    grid-template-rows: var(--template);
  }
  /* A region fills its track; what is in it sizes from it. A Split inside keeps its own axis. */
  .region {
    --split-axis: initial;
    display: grid;
    min-inline-size: 0;
    min-block-size: 0;
  }
</style>
