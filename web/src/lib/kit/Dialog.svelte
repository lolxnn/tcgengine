<script lang="ts">
  // A modal dialog (arch: web.kit): the browser's own <dialog>, opened as modal when
  // this mounts, so the page behind is inert, focus stays inside, and dialogs stack in the top layer.
  // Escape, the backdrop and the close button call `onclose`; the owner unmounts it. While it is
  // open the page's keys wait (kit/keys.svelte.ts); `onkey` gets the keys first.
  // On a phone it is a bottom sheet (`tall`: most of the screen) or, `full`, the whole screen.
  //
  //   <Dialog title={m.help_title()} onclose={() => (ui.help = false)} size="m">…</Dialog>
  import type { Snippet } from 'svelte';
  import { fly } from 'svelte/transition';
  import { m } from '#lib/paraglide/messages.js';
  import { keys } from './keys.svelte';
  import { duration } from './motion';

  let {
    title = '',
    label = '',
    onclose,
    size = 'm',
    align = 'top',
    tall = false,
    full = false,
    fill = false,
    dismiss = true,
    onkey,
    header,
    footer,
    children,
  }: {
    /** The heading; also its accessible name. */
    title?: string;
    /** The accessible name when there's no title. */
    label?: string;
    onclose: () => void;
    /** Its width on a large screen: s 26, m 38, l 56, xl 66, wide 88 rem (less the window's margins). */
    size?: 's' | 'm' | 'l' | 'xl' | 'wide';
    /** Near the top (forms), or in the middle (a question). */
    align?: 'top' | 'center';
    /** On a phone: a sheet of most of the screen's height (a log), not only its content's. */
    tall?: boolean;
    /** On a phone: the whole screen (a large form, a card choice). */
    full?: boolean;
    /** Everywhere: as tall as the window allows, its body a definite height that what it holds can
     * fill (`block-size: 100%`: a builder, an editor). */
    fill?: boolean;
    /** Closed by the backdrop and a close button; Escape always calls `onclose`. */
    dismiss?: boolean;
    /** Keys while it's open, before anything else: true if used. */
    onkey?: (e: KeyboardEvent) => boolean | void;
    /** Replaces the title in the header row (the close button stays). */
    header?: Snippet;
    footer?: Snippet;
    children: Snippet;
  } = $props();

  let el = $state<HTMLDialogElement>();
  let pressedOutside = false;

  $effect(() => {
    if (!el) return;
    const before = document.activeElement as HTMLElement | null;
    el.showModal();
    const pop = keys.push({ modal: true, typing: true, down: (e) => onkey?.(e) });
    return () => {
      pop();
      if (before?.isConnected) before.focus({ preventScroll: true });
    };
  });

  function cancel(e: Event) {
    e.preventDefault();
    onclose();
  }
  // Closed by the browser anyway (a second Escape may force it): the owner hears of it.
  function closed() {
    if (el?.isConnected) onclose();
  }
  // A click on the backdrop lands on the <dialog> itself; only one that also started there counts
  // (a text selection dragged out of the dialog doesn't close it).
  function down(e: PointerEvent) {
    pressedOutside = e.target === el;
  }
  function click(e: MouseEvent) {
    if (dismiss && pressedOutside && e.target === el) onclose();
    pressedOutside = false;
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog
  bind:this={el}
  class="dialog {size}"
  class:center={align === 'center'}
  class:tall
  class:full
  class:fill
  aria-label={title || label || undefined}
  oncancel={cancel}
  onclose={closed}
  onpointerdown={down}
  onclick={click}
  transition:fly|global={{ y: 12, duration: duration('--dur-fast') }}
>
  <div class="frame">
    {#if dismiss && !full}
      <!-- For touch; the close button is the keyboard's way (so this doesn't take the first focus). -->
      <button class="handle" tabindex="-1" onclick={onclose} aria-label={m.kit_close()}><span></span></button>
    {/if}
    {#if title || header || dismiss}
      <header>
        <div class="heading">
          {#if header}{@render header()}{:else if title}<h2>{title}</h2>{/if}
        </div>
        {#if dismiss}
          <button class="close" onclick={onclose} aria-label={m.kit_close()} title={m.kit_close()}>
            <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
              <path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
            </svg>
          </button>
        {/if}
      </header>
    {/if}
    <div class="body">{@render children()}</div>
    {#if footer}<footer>{@render footer()}</footer>{/if}
  </div>
</dialog>

<style>
  .dialog {
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--surface-1);
    color: var(--text);
    box-shadow: var(--shadow-float);
    width: min(var(--w), calc(100vw - 2 * var(--sp-4)));
    max-width: none;
    max-height: calc(100dvh - 2 * var(--sp-5));
    margin: clamp(var(--sp-4), 5dvh, var(--sp-6)) auto auto;
    overflow: hidden;
  }
  .dialog.center {
    margin: auto;
  }
  /* The dialog itself may take focus when it opens: no ring around the whole of it (its
     controls keep theirs). */
  .dialog:focus {
    outline: none;
  }
  .dialog::backdrop {
    background: var(--backdrop);
  }
  .s {
    --w: 26rem;
  }
  .m {
    --w: 38rem;
  }
  .l {
    --w: 56rem;
  }
  .xl {
    --w: 66rem;
  }
  .wide {
    --w: 88rem;
  }
  .frame {
    display: flex;
    flex-direction: column;
    max-height: inherit;
  }
  /* As tall as it may be: its frame and body definite, for content that fills them. */
  .dialog.fill {
    height: calc(100dvh - 2 * var(--sp-5));
  }
  .dialog.fill .frame {
    height: 100%;
  }
  header {
    display: flex;
    align-items: flex-start;
    gap: var(--sp-3);
    padding: var(--sp-4) var(--sp-4) 0;
  }
  .heading {
    flex: 1;
    min-width: 0;
  }
  h2 {
    margin: 0;
    font-size: var(--fs-xl);
    font-weight: 700;
  }
  .close {
    display: grid;
    place-items: center;
    flex: none;
    block-size: var(--control-h);
    aspect-ratio: 1;
    padding: 0;
    border: 1px solid transparent;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .close:hover {
    color: var(--text);
    border-color: var(--line);
  }
  /* The body is a container (`dialog`): what a dialog holds lays itself out by the dialog's width
     (arch: web.table.layout), never by the window's. */
  .body {
    container: dialog / inline-size;
    flex: 1;
    min-height: 0;
    overflow: auto;
    overscroll-behavior: contain;
    padding: var(--sp-4);
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4) var(--sp-4);
    border-top: 1px solid var(--line);
  }
  .handle {
    display: none;
  }

  /* A dialog is placed against the window (the top layer), so the window is what it asks: one
     narrower than a phone held sideways, or shorter than a small laptop's, gets a bottom sheet (or
     the whole screen) instead of a box. The only width query of the kit (arch: web.table.layout). */
  @media (width < 47.5rem), (height < 32.5rem) {
    .dialog,
    .dialog.center {
      width: 100vw;
      max-height: 92dvh;
      margin: auto 0 0;
      border-width: 1px 0 0;
      border-radius: var(--radius-l) var(--radius-l) 0 0;
      padding-bottom: env(safe-area-inset-bottom);
    }
    .dialog.tall {
      height: 92dvh;
    }
    .dialog.full {
      height: 100dvh;
      max-height: 100dvh;
      border: 0;
      border-radius: 0;
    }
    .frame {
      height: 100%;
    }
    .handle {
      display: grid;
      place-items: center;
      padding: var(--sp-2) 0 var(--sp-1);
      border: 0;
      background: none;
      cursor: pointer;
    }
    .handle span {
      width: 40px;
      height: 5px;
      border-radius: 3px;
      background: var(--line-strong);
    }
    header {
      padding: var(--sp-2) var(--sp-3) 0;
    }
    .body {
      padding: var(--sp-3);
    }
    footer {
      padding: var(--sp-2) var(--sp-3) var(--sp-3);
    }
  }
</style>
