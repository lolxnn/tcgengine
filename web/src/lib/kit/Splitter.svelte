<script lang="ts">
  // A handle between two panes: dragging it (or arrow keys while it has focus) reports how far it
  // moved; the owner resizes the panes. `axis` is the direction it moves along: "y" for a handle
  // between a pane above and one below, "x" for side by side.
  //
  //   <Splitter axis="y" label={m.panes_resize()} onmove={(d) => (top += d)} ondone={save} />
  let {
    axis,
    label,
    onmove,
    ondone,
  }: {
    axis: 'x' | 'y';
    label: string;
    /** How far it moved; dragged, also where the pointer is (`at`: clientX or clientY). An owner that
     * places the boundary at `at` keeps it under the pointer (kit/Split does). */
    onmove: (delta: number, at?: number) => void;
    ondone?: () => void;
  } = $props();

  let last = 0;
  let dragging = $state(false);

  function down(e: PointerEvent) {
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    last = axis === 'x' ? e.clientX : e.clientY;
    dragging = true;
  }
  function move(e: PointerEvent) {
    if (!dragging) return;
    const at = axis === 'x' ? e.clientX : e.clientY;
    onmove(at - last, at);
    last = at;
  }
  function up() {
    if (!dragging) return;
    dragging = false;
    ondone?.();
  }
  function key(e: KeyboardEvent) {
    const step = e.shiftKey ? 40 : 10;
    const d = { ArrowUp: -step, ArrowLeft: -step, ArrowDown: step, ArrowRight: step }[e.key];
    if (d === undefined || (axis === 'x') !== (e.key === 'ArrowLeft' || e.key === 'ArrowRight')) return;
    e.preventDefault();
    onmove(d);
    ondone?.();
  }
</script>

<!-- A focusable separator is the WAI-ARIA window splitter pattern (a widget, moved with the arrow
     keys); the lint takes `separator` as non-interactive. -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<div
  class="split {axis}"
  class:dragging
  role="separator"
  aria-orientation={axis === 'x' ? 'vertical' : 'horizontal'}
  aria-label={label}
  title={label}
  tabindex="0"
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  onkeydown={key}
>
  <span class="grip"></span>
</div>

<style>
  /* No surface of its own: the regions' surface shows through, and the handle is a line in the middle
     of its hit area (`--handle` wide), so a board is one surface with lines between its regions. */
  .split {
    position: relative;
    flex: none;
    background: transparent;
    touch-action: none;
  }
  .split::after {
    content: '';
    position: absolute;
    background: var(--line);
  }
  .y {
    height: var(--handle);
    cursor: row-resize;
  }
  .y::after {
    left: 0;
    right: 0;
    top: calc(50% - 0.5px);
    height: 1px;
  }
  .x {
    width: var(--handle);
    cursor: col-resize;
  }
  .x::after {
    top: 0;
    bottom: 0;
    left: calc(50% - 0.5px);
    width: 1px;
  }
  .grip {
    position: absolute;
    z-index: 1;
    left: 50%;
    top: 50%;
    translate: -50% -50%;
    width: 36px;
    height: 4px;
    border-radius: 2px;
    background: var(--line-strong);
  }
  .x .grip {
    width: 4px;
    height: 36px;
  }
  .split:hover::after,
  .dragging::after,
  .split:focus-visible::after {
    background: var(--accent);
  }
  .split:focus-visible {
    outline: none;
  }
</style>
