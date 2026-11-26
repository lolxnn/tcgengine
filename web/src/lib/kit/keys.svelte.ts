// The keyboard (docs/architectures/web.md §6.2): one listener for the whole app, and a stack of
// layers. A page pushes its layer while it is shown; a dialog pushes a modal one, and the keys of
// every layer under it wait until it closes. A key goes to the topmost layer first; a layer that
// uses it (returns true) ends it there. Keys typed into a text field aren't offered to layers
// (Escape closes a dialog natively: kit/Dialog.svelte). Help lists what the layers declare.

export interface Shortcut {
  /** The keys, as shown ("Space", "Ctrl+Z"). */
  keys: string;
  /** What they do, a message. */
  label: string;
}

export interface KeyLayer {
  /** Blocks every layer under it: their keys wait (a dialog). */
  modal?: boolean;
  /** Offered keys typed into a text field too. */
  typing?: boolean;
  /** A key pressed: true if this layer used it (it is then prevented and goes no further). */
  down?: (e: KeyboardEvent) => boolean | void;
  up?: (e: KeyboardEvent) => boolean | void;
  /** The shortcuts it answers, for Help. */
  help?: () => Shortcut[];
}

const typingIn = (e: KeyboardEvent) => {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  if (t.isContentEditable || t.tagName === 'TEXTAREA' || t.tagName === 'SELECT') return true;
  return t.tagName === 'INPUT' && !['checkbox', 'radio', 'button', 'range'].includes((t as HTMLInputElement).type);
};

class Keys {
  // A plain array, not state: layers are pushed from effects, which must not come to depend on the
  // list they change. What the page may show (`blocked`) is state of its own, only written here.
  #layers: KeyLayer[] = [];
  #listening = false;
  /** A modal layer is open (a dialog): the page's own keys wait. */
  blocked = $state(false);

  /** Push a layer; the function returned removes it. */
  push(layer: KeyLayer): () => void {
    this.#listen();
    this.#layers = [...this.#layers, layer];
    this.blocked = this.#layers.some((l) => l.modal);
    return () => {
      this.#layers = this.#layers.filter((l) => l !== layer);
      this.blocked = this.#layers.some((l) => l.modal);
    };
  }

  /** Every shortcut the layers in force declare, the topmost first. */
  shortcuts(): Shortcut[] {
    const out: Shortcut[] = [];
    for (const l of [...this.#layers].reverse()) out.push(...(l.help?.() ?? []));
    return out;
  }

  #dispatch(e: KeyboardEvent, which: 'down' | 'up'): void {
    const typing = typingIn(e);
    for (let i = this.#layers.length - 1; i >= 0; i--) {
      const l = this.#layers[i];
      const f = l[which];
      if (f && (!typing || l.typing) && f(e)) {
        e.preventDefault();
        return;
      }
      if (l.modal) return;
    }
  }

  #listen(): void {
    if (this.#listening || typeof window === 'undefined') return;
    this.#listening = true;
    window.addEventListener('keydown', (e) => this.#dispatch(e, 'down'));
    window.addEventListener('keyup', (e) => this.#dispatch(e, 'up'));
  }
}

export const keys = new Keys();

/** In a component's setup: its layer is in force while the component is mounted. */
export function useKeys(layer: KeyLayer): void {
  $effect(() => keys.push(layer));
}
