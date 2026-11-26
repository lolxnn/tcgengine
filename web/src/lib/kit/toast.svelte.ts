// Short notices at the bottom of the window (kit/Toaster.svelte shows them, over any dialog):
// `toast.show(m.deck_saved())`, `toast.error(text)`. A notice goes after a while; an error stays
// until it is dismissed, unless `ms` says otherwise.

export interface Toast {
  id: number;
  text: string;
  kind: 'info' | 'error';
}

class Toasts {
  list = $state<Toast[]>([]);
  #next = 1;

  show(text: string, opts: { kind?: Toast['kind']; ms?: number } = {}): number {
    const kind = opts.kind ?? 'info';
    const id = this.#next++;
    this.list = [...this.list, { id, text, kind }];
    const ms = opts.ms ?? (kind === 'error' ? 0 : 3500);
    if (ms > 0) setTimeout(() => this.dismiss(id), ms);
    return id;
  }

  error(text: string, ms = 0): number {
    return this.show(text, { kind: 'error', ms });
  }

  dismiss(id: number): void {
    this.list = this.list.filter((t) => t.id !== id);
  }
}

export const toast = new Toasts();
