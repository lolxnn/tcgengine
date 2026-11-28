<script lang="ts">
  // A region that scrolls: the one way anything on the game screen scrolls (docs/architectures/web.md
  // §6.4, "The table's regions"). A thin scrollbar outside the content, never hidden; the edge fades
  // where more content continues: a scroll-driven animation of its own scroll moves two fade lengths
  // (none at the start, none at the end, both between). Content that fits has no active timeline, so no
  // fade; a browser without scroll-driven animations shows the bar alone. It fills what its parent
  // gives it (a grid track, a flex item) and takes the parent's classes for its own layout through
  // `class` (a grid of panes, a row of buttons).
  //
  //   <Scroller axis="x" snap class="opps">…</Scroller>
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  let {
    axis = 'y',
    snap = false,
    el = $bindable(),
    class: cls = '',
    children,
    ...rest
  }: HTMLAttributes<HTMLDivElement> & {
    /** y: down; x: sideways. */
    axis?: 'x' | 'y';
    /** Snaps to its children's starts (`scroll-snap-align: start` on them), one per view. */
    snap?: boolean;
    el?: HTMLDivElement;
    class?: string;
    children: Snippet;
  } = $props();
</script>

<div bind:this={el} {...rest} class="scroller {axis} {cls}" class:snap>
  {@render children()}
</div>

<style>
  @property --fade-s {
    syntax: '<length>';
    inherits: false;
    initial-value: 0px;
  }
  @property --fade-e {
    syntax: '<length>';
    inherits: false;
    initial-value: 0px;
  }
  @keyframes fade {
    0% {
      --fade-s: 0px;
      --fade-e: var(--fade);
    }
    8%,
    92% {
      --fade-s: var(--fade);
      --fade-e: var(--fade);
    }
    100% {
      --fade-s: var(--fade);
      --fade-e: 0px;
    }
  }
  .scroller {
    --fade: 1.25rem;
    min-inline-size: 0;
    min-block-size: 0;
    scrollbar-width: thin;
    scrollbar-color: var(--line-strong) transparent;
    overscroll-behavior: contain;
    animation: fade linear both;
  }
  .y {
    overflow: hidden auto;
    mask-image: linear-gradient(to bottom, transparent, #000 var(--fade-s), #000 calc(100% - var(--fade-e)), transparent);
    animation-timeline: scroll(self block);
  }
  .x {
    overflow: auto hidden;
    mask-image: linear-gradient(to right, transparent, #000 var(--fade-s), #000 calc(100% - var(--fade-e)), transparent);
    animation-timeline: scroll(self inline);
  }
  .snap.x {
    scroll-snap-type: x mandatory;
  }
  .snap.y {
    scroll-snap-type: y mandatory;
  }
</style>
