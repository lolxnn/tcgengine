<script lang="ts">
  // A text area. `bind:value`; `mono` for text that is data (a deck list), in the monospace face.
  //
  //   <TextArea bind:value={text} rows={6} />
  import type { HTMLTextareaAttributes } from 'svelte/elements';

  let {
    value = $bindable(''),
    mono = false,
    element = $bindable<HTMLTextAreaElement>(),
    ...rest
  }: Omit<HTMLTextareaAttributes, 'value'> & { value?: string; mono?: boolean; element?: HTMLTextAreaElement } = $props();
</script>

<textarea {...rest} class="area" class:mono bind:value bind:this={element}></textarea>

<style>
  .area {
    display: block;
    width: 100%;
    min-height: 6em;
    padding: var(--sp-2);
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--surface-sunken);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-m);
    resize: vertical;
  }
  .mono {
    font-family: var(--font-mono);
    font-size: var(--fs-s);
    line-height: 1.45;
  }
  .area:focus-visible {
    outline: none;
    border-color: var(--accent);
  }
  .area::placeholder {
    color: var(--text-muted);
  }
</style>
