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
    min-height: 34px;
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
  @media (max-width: 760px), (max-height: 520px) {
    .input {
      min-height: 44px;
      font-size: var(--fs-l);
    }
  }
</style>
