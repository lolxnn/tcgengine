<script lang="ts">
  // A button. `primary` is the one main action of a screen or dialog (the accent); `secondary` the
  // others; `quiet` a minor one (no fill until hovered); `danger` one that loses something.
  // `kbd` shows its key ("Space"); `busy` disables it while its work runs.
  //
  //   <Button variant="primary" kbd="Space" onclick={start}>{m.newgame_start()}</Button>
  import type { Snippet } from 'svelte';
  import type { HTMLButtonAttributes } from 'svelte/elements';

  let {
    variant = 'secondary',
    size = 'm',
    kbd = '',
    busy = false,
    wide = false,
    disabled = false,
    type = 'button',
    children,
    ...rest
  }: HTMLButtonAttributes & {
    variant?: 'primary' | 'secondary' | 'quiet' | 'danger';
    /** `s`: in a dense row; `l`: the main action of a page. */
    size?: 's' | 'm' | 'l';
    kbd?: string;
    busy?: boolean;
    /** Takes the width of its container. */
    wide?: boolean;
    children: Snippet;
  } = $props();
</script>

<button {...rest} {type} class="btn {variant} {size}" class:wide disabled={disabled || busy} aria-busy={busy || undefined}>
  {@render children()}
  {#if kbd}<span class="kbd">{kbd}</span>{/if}
</button>

<style>
  .btn {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--sp-2);
    min-height: var(--control-h);
    padding: 0 var(--sp-3);
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--control);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-m);
    cursor: pointer;
    white-space: nowrap;
    transition:
      background var(--dur-fast) var(--ease),
      border-color var(--dur-fast) var(--ease);
  }
  .btn:hover:not(:disabled) {
    background: var(--control-hover);
  }
  .btn:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
  }
  .btn:disabled {
    opacity: 0.45;
    cursor: default;
  }
  .s {
    min-height: var(--control-h-s);
    padding: 0 var(--sp-2);
    font-size: var(--fs-s);
  }
  .l {
    min-height: var(--control-h-l);
    padding: 0 var(--sp-5);
    font-size: var(--fs-l);
  }
  .wide {
    width: 100%;
  }
  .primary {
    background: var(--accent-surface);
    border-color: var(--accent);
    color: var(--accent-text);
    font-weight: 700;
  }
  .primary:hover:not(:disabled) {
    background: var(--accent-surface);
    border-color: var(--accent-text);
  }
  .quiet {
    background: transparent;
    border-color: transparent;
    color: var(--text-muted);
  }
  .quiet:hover:not(:disabled) {
    color: var(--text);
    background: var(--control);
  }
  .danger {
    background: var(--danger-surface);
    border-color: var(--danger);
  }
  .danger:hover:not(:disabled) {
    background: var(--danger-surface);
    border-color: var(--text);
  }
  .kbd {
    font-size: var(--fs-xs);
    font-weight: 400;
    border: 1px solid currentColor;
    border-radius: 4px;
    padding: 0 5px;
    opacity: 0.75;
  }
  /* Key hints only where there is a keyboard to speak of: a fine pointer that hovers. */
  @media not ((hover: hover) and (pointer: fine)) {
    .kbd {
      display: none;
    }
  }
</style>
