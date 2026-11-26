<script lang="ts">
  // A zone of cards as a button: its icon, its top card when that is public (an empty slot when the
  // zone is empty), and its count (or what stands for it: a commander's tax). Its name is the
  // tooltip. In a narrow container the thumbnail goes (icon and count stay).
  //
  //   <ZoneButton icon="grave" label={m.zone_graveyard()} thumb={top?.img} count={9} onclick={open} />
  import type { HTMLButtonAttributes } from 'svelte/elements';
  import Icon, { type IconName } from './Icon.svelte';

  let {
    icon,
    label,
    count,
    thumb,
    active = false,
    zone,
    ...rest
  }: HTMLButtonAttributes & {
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

<button type="button" {...rest} class="zb" class:active data-zone={zone} title={label} aria-label="{label}: {count}">
  <Icon name={icon} size={16} />
  {#if thumb !== undefined}
    {#if thumb}<img class="thumb" src={thumb} alt="" loading="lazy" />{:else}<span class="thumb none"></span>{/if}
  {/if}
  <b>{count}</b>
</button>

<style>
  .zb {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    flex: none;
    height: 36px;
    padding: 0 9px 0 7px;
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
  .thumb {
    width: 22px;
    height: 30px;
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
  /* A narrow container (a pane): no thumbnails. */
  @container (max-width: 480px) {
    .thumb {
      display: none;
    }
  }
</style>
