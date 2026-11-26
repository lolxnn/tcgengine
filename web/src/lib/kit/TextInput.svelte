<script lang="ts">
  // A one-line text field. `bind:value`. A `search` one has the search look and clears on Escape.
  //
  //   <TextInput bind:value={query} search placeholder={m.decks_search()} />
  import type { HTMLInputAttributes } from 'svelte/elements';

  let {
    value = $bindable(''),
    search = false,
    wide = true,
    ...rest
  }: Omit<HTMLInputAttributes, 'value'> & { value?: string; search?: boolean; wide?: boolean } = $props();

  function key(e: KeyboardEvent) {
    if (search && e.key === 'Escape' && value) {
      value = '';
      e.stopPropagation();
      e.preventDefault();
    }
  }
</script>

<input {...rest} type={search ? 'search' : (rest.type ?? 'text')} class="input" class:wide bind:value onkeydown={key} />

<style>
  .input {
    min-height: var(--control-h);
    padding: 0 var(--sp-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--surface-sunken);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-m);
  }
  .wide {
    width: 100%;
  }
  .input:focus-visible {
    outline: none;
    border-color: var(--accent);
  }
  .input::placeholder {
    color: var(--text-muted);
  }
  .input:read-only {
    color: var(--text-muted);
  }
  /* Under a finger, 16px text: a phone zooms the page into a field with smaller text. */
  @media (pointer: coarse) {
    .input {
      font-size: var(--fs-l);
    }
  }
</style>
