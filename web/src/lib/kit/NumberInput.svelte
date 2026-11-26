<script lang="ts">
  // A number field. `bind:value` (a number; empty is null).
  //
  //   <NumberInput bind:value={seed} min={1} />
  import type { HTMLInputAttributes } from 'svelte/elements';

  let { value = $bindable<number | null>(null), ...rest }: Omit<HTMLInputAttributes, 'value' | 'type'> & { value?: number | null } = $props();
</script>

<input {...rest} type="number" class="input" bind:value />

<style>
  .input {
    width: 9em;
    min-height: var(--control-h);
    padding: 0 var(--sp-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--surface-sunken);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-m);
    font-variant-numeric: tabular-nums;
  }
  .input:focus-visible {
    outline: none;
    border-color: var(--accent);
  }
  /* Under a finger, 16px text: a phone zooms the page into a field with smaller text. */
  @media (pointer: coarse) {
    .input {
      font-size: var(--fs-l);
    }
  }
</style>
