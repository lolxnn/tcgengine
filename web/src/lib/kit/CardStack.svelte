<script lang="ts">
  // Cards in a column, each over the one before so only its title bar shows (as cards are laid on a
  // table); the one under the pointer, or focused, shows whole: the cards after it move down. Its
  // children are the cards, one element each, as wide as the stack.
  //
  //   <CardStack>{#each cards as c (c.name)}<CardImage img={c.img} name={c.name} />{/each}</CardStack>
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  let {
    peek = 0.135,
    children,
    ...rest
  }: HTMLAttributes<HTMLDivElement> & {
    /** How much of each card shows under the next, as a share of the card's width (its title bar). */
    peek?: number;
    children: Snippet;
  } = $props();
</script>

<div {...rest} class="stack {rest.class ?? ''}" style:--peek={peek}>
  {@render children()}
</div>

<style>
  /* A card's height is its width × 88/63 (--card-ratio); each card after the first starts `peek`
     card-widths below the one before. */
  .stack {
    container-type: inline-size;
    display: flex;
    flex-direction: column;
  }
  .stack > :global(*) {
    position: relative;
    flex: none;
    transition: margin-block-start var(--dur) var(--ease);
  }
  .stack > :global(* + *) {
    margin-block-start: calc(100cqi * (var(--peek) - 88 / 63));
  }
  /* The card after the one shown whole starts below it. */
  .stack > :global(:is(:hover, :focus-within) + *) {
    margin-block-start: calc(100cqi * 0.03);
  }
</style>
