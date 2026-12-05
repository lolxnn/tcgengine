<script lang="ts" generics="T">
  // A search field whose matches open under it as one types, and only then (a combobox): ↑ ↓ move
  // among them, Enter picks the one marked (the first by default), Escape closes them, then clears
  // the field. The screen finds the matches (`items`, from `value`) and draws each (`row`); a pick
  // calls `onpick` and keeps the field focused, for the next.
  //
  //   <SearchBox bind:value={q} items={found} key={(c) => c.name} onpick={add} label="Add a card">
  //     {#snippet row(c)}{c.name}{/snippet}
  //   </SearchBox>
  import type { Snippet } from 'svelte';

  let {
    value = $bindable(''),
    items,
    key,
    onpick,
    row,
    label,
    placeholder = '',
    empty = '',
  }: {
    value?: string;
    items: T[];
    key: (item: T) => string;
    onpick: (item: T) => void;
    row: Snippet<[T, boolean]>;
    label: string;
    placeholder?: string;
    /** What to say when nothing matches. */
    empty?: string;
  } = $props();

  const id = $props.id();
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLElement>();
  let focused = $state(false);
  let active = $state(0);
  const open = $derived(focused && value.trim() !== '' && (items.length > 0 || empty !== ''));

  $effect(() => {
    void items;
    active = 0;
  });
  $effect(() => {
    if (!list) return;
    try {
      if (open && !list.matches(':popover-open')) list.showPopover();
      else if (!open && list.matches(':popover-open')) list.hidePopover();
    } catch {
      // No popover support: shown in place.
    }
  });
  // The marked one stays in view.
  $effect(() => {
    list?.querySelector(`[data-i="${active}"]`)?.scrollIntoView({ block: 'nearest' });
  });

  function pick(i: number) {
    const item = items[i];
    if (item !== undefined) onpick(item);
    input?.focus();
  }
  function keydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      if (!items.length) return;
      e.preventDefault();
      active = (active + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
    } else if (e.key === 'Enter') {
      if (!open || !items.length) return;
      e.preventDefault();
      pick(active);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      if (open) focused = false;
      else value = '';
    }
  }
</script>

<div class="box" style:anchor-name="--search-{id}">
  <svg class="glass" viewBox="0 0 24 24" aria-hidden="true"><path d="M10.5 4a6.5 6.5 0 1 1 0 13 6.5 6.5 0 0 1 0-13zM15.5 15.5 20 20" /></svg>
  <input
    bind:this={input}
    bind:value
    type="search"
    role="combobox"
    aria-label={label}
    aria-expanded={open}
    aria-controls="search-{id}"
    aria-activedescendant={open && items.length ? `search-${id}-${active}` : undefined}
    autocomplete="off"
    spellcheck="false"
    {placeholder}
    onfocus={() => (focused = true)}
    onblur={() => (focused = false)}
    oninput={() => (focused = true)}
    onkeydown={keydown}
  />
</div>
<div bind:this={list} id="search-{id}" popover="manual" role="listbox" class="results" style:position-anchor="--search-{id}">
  {#each items as item, i (key(item))}
    <!-- svelte-ignore a11y_click_events_have_key_events (the field's keys drive it) -->
    <div
      id="search-{id}-{i}"
      data-i={i}
      role="option"
      tabindex="-1"
      aria-selected={i === active}
      class:active={i === active}
      onpointerdown={(e) => e.preventDefault()}
      onpointermove={() => (active = i)}
      onclick={() => pick(i)}
    >
      {@render row(item, i === active)}
    </div>
  {:else}
    <p class="none">{empty}</p>
  {/each}
</div>

<style>
  .box {
    position: relative;
    display: flex;
    align-items: center;
    min-inline-size: 0;
  }
  .glass {
    position: absolute;
    inset-inline-start: var(--sp-2);
    inline-size: 1rem;
    block-size: 1rem;
    fill: none;
    stroke: var(--text-muted);
    stroke-width: 2;
    stroke-linecap: round;
    pointer-events: none;
  }
  input {
    inline-size: 100%;
    min-block-size: var(--control-h);
    padding: 0 var(--sp-2) 0 calc(var(--sp-2) * 2 + 1rem);
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--surface-sunken);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-m);
  }
  input:focus-visible {
    outline: none;
    border-color: var(--accent);
  }
  input::placeholder {
    color: var(--text-muted);
  }
  @media (pointer: coarse) {
    input {
      font-size: var(--fs-l);
    }
  }
  /* Under the field, as wide (a little wider where it's narrow), as tall as fits below it. */
  .results {
    position: fixed;
    inset: auto;
    inset-block-start: anchor(bottom);
    inset-inline-start: anchor(start);
    inline-size: max(anchor-size(width), min(22rem, calc(100vw - 2 * var(--sp-2))));
    max-block-size: min(28rem, 60dvh);
    margin: 4px 0 0;
    padding: var(--sp-1);
    border: 1px solid var(--line-strong);
    border-radius: var(--radius-m);
    background: var(--surface-2);
    color: var(--text);
    overflow: auto;
    position-try-fallbacks: flip-inline;
  }
  .results:popover-open {
    display: grid;
    align-content: start;
  }
  [role='option'] {
    border-radius: var(--radius-s);
    cursor: pointer;
  }
  .active {
    background: var(--control-hover);
  }
  .none {
    margin: 0;
    padding: var(--sp-2);
    color: var(--text-muted);
  }
</style>
