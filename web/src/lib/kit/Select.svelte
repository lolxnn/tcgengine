<script lang="ts">
  // A choice among a few named values. `bind:value`; the options as [value, label] pairs, and an
  // optional `placeholder` shown while nothing is chosen (it has the value '').
  //
  //   <Select bind:value={who} options={[['human', m.seat_human()], ['ai', m.seat_computer()]]} />
  import type { HTMLSelectAttributes } from 'svelte/elements';

  let {
    value = $bindable(''),
    options,
    placeholder = '',
    ...rest
  }: Omit<HTMLSelectAttributes, 'value'> & { value?: string; options: [value: string, label: string][]; placeholder?: string } = $props();
</script>

<select {...rest} class="select" bind:value>
  {#if placeholder}<option value="">{placeholder}</option>{/if}
  {#each options as [v, label] (v)}<option value={v}>{label}</option>{/each}
</select>

<style>
  .select {
    min-height: 34px;
    max-width: 100%;
    padding: 0 var(--sp-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--surface-sunken);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-m);
    cursor: pointer;
  }
  .select:focus-visible {
    outline: none;
    border-color: var(--accent);
  }
  @media (max-width: 760px), (max-height: 520px) {
    .select {
      min-height: 44px;
    }
  }
</style>
