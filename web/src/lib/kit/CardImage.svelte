<script lang="ts">
  // A card, as wide as its container (the card's proportions): its image, or, with none (a token
  // Scryfall has no single picture of) or one that fails to load, its face drawn: the name where the
  // art would be, the type line, the rules text with its symbols, all sized by the card, so it reads
  // at any size. It shows its large preview by itself (kit/preview: under the mouse, or held under a
  // finger); `preview={false}` where something else does. What a screen lays over it (counters, P/T,
  // a count) are its children; other props go on its element (a click). Every card the app draws is
  // one: the board's (components/Card.svelte), the deck screens', the choices'.
  //
  //   <CardImage img={c.img} name={c.name} types={c.types} text={c.text}>
  //     <span class="count">2</span>
  //   </CardImage>
  import type { Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';
  import { preview as previewOf } from './preview.ts';
  import SymbolText from './SymbolText.svelte';

  let {
    img = '',
    name,
    id = '',
    types = '',
    text = '',
    token = false,
    preview = true,
    imgEl = $bindable(),
    children,
    ...rest
  }: HTMLAttributes<HTMLDivElement> & {
    img?: string;
    name: string;
    /** What the preview knows it by: the object's id on the board (the game's facts about it are
     * shown); by default its name. */
    id?: string;
    types?: string;
    text?: string;
    /** Its type line says so on a drawn face. */
    token?: boolean;
    preview?: boolean;
    /** The image element, for a screen that animates it (a transform turning the card over). */
    imgEl?: HTMLImageElement;
    children?: Snippet;
  } = $props();

  let failed = $state(false);
  // Another card in the same place gets its own chance to load.
  $effect.pre(() => {
    void img;
    failed = false;
  });
</script>

<div {...rest} class="cardimg {rest.class ?? ''}" {@attach preview && previewOf({ id: id || name, name, img, text })}>
  {#if img && !failed}
    <img bind:this={imgEl} src={img} alt={name} loading="lazy" decoding="async" draggable="false" onerror={() => (failed = true)} />
  {:else}
    <div class="face" role="img" aria-label={name}>
      <span class="art"><b class="fn">{name}</b></span>
      <span class="ft">{token ? 'Token' : ''} {types}</span>
      {#if text}<span class="fx"><SymbolText {text} /></span>{/if}
    </div>
  {/if}
  {@render children?.()}
</div>

<style>
  .cardimg {
    position: relative;
    inline-size: 100%;
    aspect-ratio: var(--card-ratio);
    border-radius: 4.8% / 3.45%;
    user-select: none;
  }
  img {
    display: block;
    inline-size: 100%;
    block-size: 100%;
    border-radius: inherit;
  }
  /* A container: its text is sized by the card's width (cqi), whatever the card's size; too small to
     read, the type line and rules text go and the name stays. */
  .face {
    container-type: inline-size;
    inline-size: 100%;
    block-size: 100%;
    display: flex;
    flex-direction: column;
    gap: 4%;
    padding: 6%;
    border-radius: inherit;
    border: 1px solid var(--line-strong);
    background: var(--surface-2);
    color: var(--text);
    overflow: hidden;
  }
  .art {
    flex: 1;
    min-block-size: 0;
    display: grid;
    place-items: center;
    padding: 4%;
    border-radius: 3px;
    background: var(--surface-0);
    text-align: center;
  }
  .fn {
    font-size: max(9px, 15cqi);
    font-weight: 700;
    line-height: 1.1;
    overflow-wrap: anywhere;
  }
  .ft,
  .fx {
    font-size: max(8px, 8.5cqi);
  }
  @container (inline-size < 5rem) {
    .ft,
    .fx {
      display: none;
    }
  }
  .ft {
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .fx {
    line-height: 1.25;
    max-block-size: 30%;
    overflow: hidden;
  }
</style>
