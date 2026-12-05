// The large preview of a card (under the mouse after a short rest; under a finger, held down): the
// kit's cards show it by themselves (CardImage), but what it shows and where is the app's (lib/zoom.ts
// draws it with what the game knows of the card). The app provides it once, at its root
// (`providePreview(zoomable)`); until then, and in a page without it, cards have none.
import type { ActionReturn } from 'svelte/action';
import type { Attachment } from 'svelte/attachments';

/** The card to preview: its id on the board (or any name for it), its name, image and text. */
export interface PreviewCard {
  id: string;
  name: string | null;
  img: string;
  text: string;
}

type PreviewAction = (el: HTMLElement, card: PreviewCard | null) => ActionReturn<PreviewCard | null> | void;

let provided: PreviewAction | null = null;

export function providePreview(action: PreviewAction): void {
  provided = action;
}

/** The preview as an attachment, for any element that shows a card: `{@attach preview(card)}`.
 * Reactive: a card that changes in place is previewed as the new one. */
export function preview(card: PreviewCard | null): Attachment<HTMLElement> {
  return (el) => {
    if (!provided || !card) return;
    const handle = provided(el, card);
    return () => handle?.destroy?.();
  };
}
