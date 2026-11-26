// `use:topLayer` raises an element into the browser's top layer (as a manual popover) when it
// appears, so it shows over an open dialog, which is itself in the top layer (kit/Dialog.svelte):
// the card zoom, the card preview, toasts. The last one raised is on top; when the parameter
// changes it is raised again (a new toast over a dialog opened since). Its own position and look
// apply (tokens.css resets the browser's popover styles for `.toplayer`).
function raise(el: HTMLElement): void {
  try {
    if (el.matches(':popover-open')) el.hidePopover();
    el.showPopover();
  } catch {
    // No popover support: it stays where it is, under any dialog.
  }
}

export function topLayer(el: HTMLElement, _key?: unknown): { update(key?: unknown): void; destroy(): void } {
  el.classList.add('toplayer');
  el.setAttribute('popover', 'manual');
  raise(el);
  return {
    update: () => raise(el),
    destroy() {
      try {
        el.hidePopover();
      } catch {
        // Already gone.
      }
    },
  };
}
