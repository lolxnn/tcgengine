<script lang="ts" generics="Id extends string">
  // Regions side by side (or one under another), a handle between each two: how every region of the
  // game screen is laid out and resized (docs/architectures/web.md §6.4, "The table's regions").
  //
  // - Each region is a grid track `minmax(FLOOR, SHARE fr)`. The FLOOR is CSS: `--floor-<id>` (else
  //   `--floor`, else 0), set by the parent from what the region's content needs at least. The SHARE is
  //   the caller's (kept wherever it likes); regions above their floors share the room by it.
  // - A handle moves shares only: dragged, the boundary is put where the pointer is, as shares of the two
  //   regions' laid-out sizes; CSS holds it at a floor while the pointer is past it, and it follows the
  //   pointer again from where the pointer comes back. No limit is a number in script.
  // - The axis is `axis`, unless CSS says otherwise: a parent sets `--split-axis: x | y` (a container
  //   query: the stack under the players on a narrow board), read through `cssValue`. Each region
  //   resets it, so a Split inside a region keeps its own.
  // - Turned by CSS (the axis other than `axis`), it uses `turned`'s shares if given: a split's shares
  //   for columns aren't right for rows (the stack's column is a fifth of the board; its band a line).
  // - A region not in `regions` takes no room.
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
    turned,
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
    /** The shares, and how they change, while CSS turns it to the other axis. */
    turned?: { shares: Partial<Record<Id, number>>; onchange: (shares: Record<string, number>) => void; ondone?: () => void };
    class?: string;
  } = $props();

  let box = $state<HTMLDivElement>();
  const css = cssValue(() => box, '--split-axis', '');
  const dir = $derived<'x' | 'y'>(css.value === 'x' || css.value === 'y' ? css.value : axis);
  // The shares in use: this axis's, or the turned form's.
  const use = $derived(dir !== axis && turned ? turned : { shares, onchange, ondone });
  const share = (id: Id) => use.shares[id] ?? 1;
  // Over the regions shown, scaled to a thousand: flex factors that add up to less than 1 take only
  // that fraction of the room (`0.74fr` alone takes 74%; with the stack held at its floor, the players'
  // `0.99fr` left a gap that moved with the pointer).
  const total = $derived(regions.reduce((n, id) => n + share(id), 0) || 1);
  const template = $derived(
    regions.map((id) => `minmax(var(--floor-${id}, var(--floor, 0px)), ${(1000 * share(id)) / total}fr)`).join(' var(--handle) '),
  );
  const els: Partial<Record<Id, HTMLElement>> = $state({});

  /** The handle after region `i`: dragged, under the pointer (`at`); by the keyboard, `d` px further.
   * Placed where the pointer is (not moved by its steps), a boundary held at a floor waits there while
   * the pointer is past it, and follows again from where the pointer comes back: no jump. */
  function move(i: number, d: number, at?: number) {
    const [a, b] = [regions[i], regions[i + 1]];
    const [ea, eb] = [els[a], els[b]];
    if (!ea || !eb) return;
    const [ra, rb] = [ea.getBoundingClientRect(), eb.getBoundingClientRect()];
    const [sa, sb] = dir === 'x' ? [ra.width, rb.width] : [ra.height, rb.height];
    if (sa + sb <= 0) return;
    // The handle's middle at the pointer: region a ends half a handle before it.
    const half = ((dir === 'x' ? rb.left - ra.right : rb.top - ra.bottom) || 0) / 2;
    const want = at === undefined ? sa + d : at - (dir === 'x' ? ra.left : ra.top) - half;
    const now = Math.max(0, Math.min(sa + sb, want));
    const pair = share(a) + share(b);
    const next: Record<string, number> = {};
    for (const id of regions) next[id] = share(id);
    next[a] = (pair * now) / (sa + sb);
    next[b] = pair - next[a];
    use.onchange({ ...(use.shares as Record<string, number>), ...next });
  }
</script>

<div bind:this={box} class="split {dir} {cls}" style:--template={template}>
  {#each regions as id, i (id)}
    {#if i}<Splitter axis={dir} {label} onmove={(d, at) => move(i - 1, d, at)} ondone={use.ondone} />{/if}
    <div class="region" data-region={id} bind:this={els[id]}>{@render region(id)}</div>
  {/each}
</div>

<style>
  .split {
    display: grid;
    min-inline-size: 0;
    min-block-size: 0;
  }
  /* Both axes declared: the regions along one, a single track across. An implicit (`auto`) cross track
     sizes itself by measuring the regions' content, then stretches them: two layouts of every card on
     the table, each time. */
  .x {
    grid-template-columns: var(--template);
    grid-template-rows: minmax(0, 1fr);
  }
  .y {
    grid-template-rows: var(--template);
    grid-template-columns: minmax(0, 1fr);
  }
  /* A region fills its track; what is in it sizes from it: a block (its width without measuring its
     content), its content the region's whole height (a percentage of the track's definite height).
     Not a grid: a grid's `auto` tracks measure their content, and with Splits inside regions every
     forced layout measured the whole table again (watch mode: 13.5s of style and 3.4s of layout in 30s,
     against 0.3s and 0.14s as blocks). A Split inside keeps its own axis. */
  .region {
    --split-axis: initial;
    display: block;
    min-inline-size: 0;
    min-block-size: 0;
  }
  .region > :global(*) {
    block-size: 100%;
  }
</style>
