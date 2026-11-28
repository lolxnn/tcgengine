<script lang="ts">
  // A zone of cards as a button: its icon, its top card when that is public (an empty slot when the
  // zone is empty), and its count (or what stands for it: a commander's tax). Its name is the
  // tooltip. `variant`: `box`, a control with the top card's thumbnail; `bare`, the icon and the count
  // only, its box showing on hover and focus (a player's header, where every pixel is the board's).
  //
  //   <ZoneButton icon="grave" label={m.zone_graveyard()} thumb={top?.img} count={9} onclick={open} />
  //   <ZoneButton variant="bare" icon="hand" label={m.zone_hand()} count={7} />
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon, { type IconName } from './Icon.svelte';

  let {
    icon,
    label,
    count,
    thumb,
    active = false,
    zone,
    variant = 'box',
    ...rest
  }: HTMLButtonAttributes & {
    variant?: 'box' | 'bare';
    icon: IconName;
    label: string;
    count: number | string;
    /** The top card's image; '' for an empty slot; undefined for a zone that shows none (a library). */
    thumb?: string;
    /** You can act from it now (a commander to cast): outlined in the accent. */
    active?: boolean;
    /** Where cards fly to and from it (`data-zone`, for the animations). */
    zone?: string;
  } = $props();
</script>

<button type="button" {...rest} class="zb {variant}" class:active data-zone={zone} title={label} aria-label="{label}: {count}">
  <Icon name={icon} size={16} />
  {#if thumb !== undefined && variant === 'box'}
    {#if thumb}<img class="thumb" src={thumb} alt="" loading="lazy" />{:else}<span class="thumb none"></span>{/if}
  {/if}
  <b>{count}</b>
</button>

<style>
  .zb {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    flex: none;
    block-size: var(--control-h);
    padding: 0 var(--sp-2) 0 var(--sp-1);
    border: 1px solid var(--line);
    border-radius: 7px;
    background: var(--surface-2);
    color: var(--text-muted);
    font: inherit;
    white-space: nowrap;
    cursor: pointer;
  }
  .zb:hover {
    border-color: var(--line-strong);
    color: var(--text);
  }
  .active {
    border-color: var(--accent);
    color: var(--text);
  }
  .zb:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: 1px;
  }
  /* A small card: the button's height less a margin, the card's shape. */
  .thumb {
    block-size: calc(100% - var(--sp-1));
    aspect-ratio: var(--card-ratio);
    border-radius: 3px;
    object-fit: cover;
    object-position: top;
    flex: none;
  }
  .none {
    border: 1px dashed var(--line-strong);
  }
  b {
    color: var(--text);
    font-size: var(--fs-m);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    min-width: 1ch;
  }
  /* Bare: the icon and the count, a line of text's height; the box on hover and focus. */
  .bare {
    block-size: 1.5rem;
    padding: 0 3px;
    gap: 2px;
    border-color: transparent;
    background: none;
  }
  .bare b {
    font-size: var(--fs-s);
  }
</style>
