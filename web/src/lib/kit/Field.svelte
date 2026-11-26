<script lang="ts">
  // A label, a hint and an error around one control. The control is the child; `id` ties the label
  // to it (give the control the same id).
  //
  //   <Field label={m.online_name()} id="online-name"><TextInput id="online-name" bind:value={name} /></Field>
  import type { Snippet } from 'svelte';

  let {
    label,
    id = '',
    hint = '',
    error = '',
    inline = false,
    children,
  }: {
    label: string;
    id?: string;
    hint?: string;
    error?: string;
    /** The label beside the control, not above it. */
    inline?: boolean;
    children: Snippet;
  } = $props();
</script>

<div class="field" class:inline>
  <label for={id || undefined}>{label}</label>
  <div class="control">{@render children()}</div>
  {#if error}<p class="error" role="alert">{error}</p>{:else if hint}<p class="hint">{hint}</p>{/if}
</div>

<style>
  .field {
    display: grid;
    gap: var(--sp-1);
    min-width: 0;
  }
  .inline {
    grid-template-columns: auto 1fr;
    align-items: center;
    column-gap: var(--sp-2);
  }
  .inline .hint,
  .inline .error {
    grid-column: 1 / -1;
  }
  label {
    color: var(--text-muted);
    font-size: var(--fs-s);
  }
  .control {
    min-width: 0;
  }
  p {
    margin: 0;
    font-size: var(--fs-s);
  }
  .hint {
    color: var(--text-muted);
  }
  .error {
    color: var(--danger);
  }
</style>
