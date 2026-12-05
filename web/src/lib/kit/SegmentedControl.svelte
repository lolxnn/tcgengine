<script lang="ts" generics="T extends string">
  // One of a few values, all in view, as joined buttons (a radio group). `bind:value`; the options as
  // [value, label] pairs.
  //
  //   <SegmentedControl label="Add to" bind:value={to} options={[['main', 'Main'], ['side', 'Sideboard']]} />
  let {
    value = $bindable(),
    options,
    label,
    size = 'm',
  }: {
    value: T;
    options: [value: T, label: string][];
    /** Its accessible name. */
    label: string;
    size?: 's' | 'm';
  } = $props();

  // Arrow keys move the choice, as in a radio group.
  function key(e: KeyboardEvent, i: number) {
    const d = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const next = (i + d + options.length) % options.length;
    value = options[next][0];
    ((e.currentTarget as HTMLElement).parentElement?.children[next] as HTMLElement | undefined)?.focus();
  }
</script>

<div class="seg {size}" role="radiogroup" aria-label={label}>
  {#each options as [v, text], i (v)}
    <button
      type="button"
      role="radio"
      aria-checked={value === v}
      tabindex={value === v ? 0 : -1}
      class:on={value === v}
      onclick={() => (value = v)}
      onkeydown={(e) => key(e, i)}>{text}</button
    >
  {/each}
</div>

<style>
  .seg {
    display: inline-flex;
    flex: none;
    padding: 2px;
    gap: 2px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--surface-sunken);
  }
  button {
    min-block-size: calc(var(--control-h) - 6px);
    padding: 0 var(--sp-3);
    border: 0;
    border-radius: calc(var(--radius-s) - 2px);
    background: none;
    color: var(--text-muted);
    font: inherit;
    font-size: var(--fs-m);
    white-space: nowrap;
    cursor: pointer;
  }
  .s button {
    min-block-size: calc(var(--control-h-s) - 6px);
    padding: 0 var(--sp-2);
    font-size: var(--fs-s);
  }
  button:hover {
    color: var(--text);
  }
  button.on {
    background: var(--control-hover);
    color: var(--text);
    font-weight: 700;
  }
  button:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
</style>
