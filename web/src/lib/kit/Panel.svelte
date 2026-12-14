<script lang="ts">
  // A panel docked beside the page, not modal: the page stays live beside it (the log, the
  // settings, an inspector). Its parent places it (a column of a grid: it fills it); its
  // container, if too narrow to share, makes it a bottom sheet over it (arch: web.table.floats). Escape
  // closes it when no dialog is open.
  //
  //   <Panel title={m.engine_title()} side="right" onclose={() => (ui.engineOpen = false)}>…</Panel>
  import type { Snippet } from 'svelte';
  import { fly } from 'svelte/transition';
  import { m } from '#lib/paraglide/messages.js';
  import { useKeys } from './keys.svelte';
  import Scroller from './Scroller.svelte';
  import { duration } from './motion';

  let {
    title = '',
    side = 'right',
    width,
    onclose,
    footer,
    children,
  }: {
    title?: string;
    side?: 'left' | 'right';
    /** Its width when docked and nothing gives it one, a CSS length (else it fills its area). */
    width?: string;
    onclose?: () => void;
    footer?: Snippet;
    children: Snippet;
  } = $props();

  useKeys({
    down: (e) => {
      if (e.key !== 'Escape' || !onclose) return false;
      onclose();
      return true;
    },
  });
</script>

<aside
  class="panel {side}"
  style:--w={width}
  aria-label={title || undefined}
  transition:fly|global={{ x: side === 'right' ? 24 : -24, duration: duration('--dur-fast') }}
>
  {#if title || onclose}
    <header>
      <h2>{title}</h2>
      {#if onclose}
        <button class="close" onclick={onclose} aria-label={m.kit_close()} title={m.kit_close()}>
          <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
            <path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
          </svg>
        </button>
      {/if}
    </header>
  {/if}
  <Scroller class="body">{@render children()}</Scroller>
  {#if footer}<footer>{@render footer()}</footer>{/if}
</aside>

<style>
  /* Docked: it fills the area its parent gives it (arch: web.table.regions: a region of a Split, its width the
     player's), a line on the board's side; `width` only where nothing gives it one (/dev/kit). */
  .panel {
    inline-size: var(--w, 100%);
    block-size: 100%;
    min-block-size: 0;
    display: flex;
    flex-direction: column;
    background: var(--surface-1);
    color: var(--text);
  }
  .right {
    border-inline-start: 1px solid var(--line);
  }
  .left {
    border-inline-end: 1px solid var(--line);
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-3) 0 var(--sp-4);
  }
  h2 {
    flex: 1;
    margin: 0;
    font-size: var(--fs-l);
  }
  .close {
    display: grid;
    place-items: center;
    block-size: var(--control-h);
    aspect-ratio: 1;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .close:hover {
    color: var(--text);
    border-color: var(--line);
  }
  .panel > :global(.body) {
    flex: 1;
    padding: var(--sp-3) var(--sp-4);
  }
  footer {
    display: flex;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
    border-top: 1px solid var(--line);
  }
  /* A container too narrow to share (it couldn't keep three panels' width beside the panel): a
     bottom sheet over it instead, floating, the whole width. Its container decides, not the
     window: the same panel docks on a wide phone sideways and is a sheet in a narrow window. */
  @container (inline-size < 66rem) {
    .panel {
      position: fixed;
      inset: auto 0 0;
      z-index: var(--z-panel);
      inline-size: auto;
      block-size: auto;
      max-block-size: 60cqb;
      border: 1px solid var(--line);
      border-width: 1px 0 0;
      border-radius: var(--radius-l) var(--radius-l) 0 0;
      box-shadow: var(--shadow-float);
      padding-block-end: env(safe-area-inset-bottom);
    }
  }
</style>
