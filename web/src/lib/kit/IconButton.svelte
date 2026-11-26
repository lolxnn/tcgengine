<script lang="ts">
  // A button that is an icon alone. `label` is required: it is its accessible name and its tooltip.
  //
  //   <IconButton label={m.history_play()} onclick={play}><Icon name="play" /></IconButton>
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  let {
    label,
    pressed,
    type = 'button',
    children,
    ...rest
  }: HTMLButtonAttributes & {
    label: string;
    /** A toggle's state (aria-pressed); undefined for a plain button. */
    pressed?: boolean;
    children: Snippet;
  } = $props();
</script>

<button {...rest} {type} class="ibtn" class:on={pressed} aria-label={label} title={label} aria-pressed={pressed}>
  {@render children()}
</button>

<style>
  .ibtn {
    display: inline-grid;
    place-items: center;
    flex: none;
    width: 34px;
    height: 34px;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--control);
    color: var(--text);
    cursor: pointer;
    transition: background var(--dur-fast) var(--ease);
  }
  .ibtn:hover:not(:disabled) {
    background: var(--control-hover);
  }
  .ibtn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .ibtn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .on {
    border-color: var(--accent);
    color: var(--accent-text);
  }
  @media (max-width: 760px), (max-height: 520px) {
    .ibtn {
      width: 44px;
      height: 44px;
    }
  }
</style>
