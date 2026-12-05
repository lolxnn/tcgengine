<script lang="ts" module>
  /** One entry of a menu: an action, or a line between groups. */
  export type MenuItem = { label: string; onselect: () => void; danger?: boolean; disabled?: boolean } | 'separator';
</script>

<script lang="ts">
  // A button that opens a short list of actions under it (the browser's popover, placed by CSS
  // anchor positioning; it flips above when there's no room below). It closes on a choice, on
  // Escape, or on a click elsewhere. The trigger is a `label` (a word and a chevron) or, with
  // `icon`, the three dots alone, `label` then being its accessible name.
  //
  //   <Menu label="Import / Export" items={[{ label: 'Copy list', onselect: copy }, 'separator', …]} />
  let {
    label,
    items,
    icon = false,
    align = 'end',
  }: {
    label: string;
    items: MenuItem[];
    /** The three dots alone (a row's actions). */
    icon?: boolean;
    /** Which edge of the trigger the list lines up with. */
    align?: 'start' | 'end';
  } = $props();

  const id = $props.id();
  let list = $state<HTMLElement>();

  function pick(item: Exclude<MenuItem, 'separator'>) {
    list?.hidePopover();
    item.onselect();
  }
  // Arrow keys move among the entries; the first is focused when it opens.
  function key(e: KeyboardEvent) {
    const all = [...(list?.querySelectorAll<HTMLButtonElement>('button:not(:disabled)') ?? [])];
    const i = all.indexOf(document.activeElement as HTMLButtonElement);
    const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
    if (!d || !all.length) return;
    e.preventDefault();
    all[(i + d + all.length) % all.length].focus();
  }
  function toggled(e: ToggleEvent) {
    if (e.newState === 'open') list?.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus();
  }
</script>

<button
  type="button"
  class="trigger"
  class:icon
  popovertarget="menu-{id}"
  style:anchor-name="--menu-{id}"
  aria-label={icon ? label : undefined}
  title={icon ? label : undefined}
  aria-haspopup="menu"
>
  {#if icon}<span aria-hidden="true">⋯</span>{:else}{label}<span class="chev" aria-hidden="true">⌄</span>{/if}
</button>
<div
  bind:this={list}
  id="menu-{id}"
  popover="auto"
  role="menu"
  tabindex="-1"
  class="list {align}"
  style:position-anchor="--menu-{id}"
  onkeydown={key}
  ontoggle={toggled}
>
  {#each items as item, i (i)}
    {#if item === 'separator'}
      <hr />
    {:else}
      <button type="button" role="menuitem" class:danger={item.danger} disabled={item.disabled} onclick={() => pick(item)}>{item.label}</button>
    {/if}
  {/each}
</div>

<style>
  .trigger {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    flex: none;
    min-block-size: var(--control-h);
    padding: 0 var(--sp-2);
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    background: none;
    color: var(--text);
    font: inherit;
    font-size: var(--fs-m);
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
  }
  .trigger:hover {
    background: var(--control);
  }
  .trigger:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .icon {
    justify-content: center;
    aspect-ratio: 1;
    padding: 0;
    color: var(--text-muted);
    font-size: var(--fs-l);
  }
  .chev {
    color: var(--text-muted);
    translate: 0 -0.2em;
  }
  .list {
    position: fixed;
    inset: auto;
    margin: 4px 0;
    min-inline-size: max(11rem, anchor-size(width));
    max-inline-size: calc(100vw - 2 * var(--sp-2));
    padding: var(--sp-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    color: var(--text);
    position-try-fallbacks: flip-block, flip-inline;
  }
  .list.end {
    inset-block-start: anchor(bottom);
    inset-inline-end: anchor(end);
  }
  .list.start {
    inset-block-start: anchor(bottom);
    inset-inline-start: anchor(start);
  }
  .list:popover-open {
    display: grid;
  }
  .list button {
    min-block-size: var(--control-h);
    padding: 0 var(--sp-3);
    border: 0;
    border-radius: var(--radius-s);
    background: none;
    color: inherit;
    font: inherit;
    font-size: var(--fs-m);
    text-align: start;
    white-space: nowrap;
    cursor: pointer;
  }
  .list button:is(:hover, :focus-visible) {
    outline: none;
    background: var(--control-hover);
  }
  .list button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .list .danger {
    color: var(--danger);
  }
  hr {
    margin: var(--sp-1) 0;
    border: 0;
    border-block-start: 1px solid var(--line);
  }
</style>
