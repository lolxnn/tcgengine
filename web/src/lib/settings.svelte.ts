// Per-browser preferences (localStorage). Read and written through `settings`, a runes object:
// components read `settings.autoPay`, write `settings.autoPay = false`, and it's saved.

/** Every hand, the deciding player's view, or one player's (`p1` … `p8`). */
export type ViewMode = 'all' | '' | `p${number}`;
export type Opponent = 'human' | 'ai' | 'random';

interface Saved {
  autoPay: boolean;
  autoPass: boolean;
  flip: boolean;
  rewinds: boolean;
  animations: boolean;
  /** How fast animations play: 1 normal, 0.5 half speed, 0.25 a quarter (to look at them). */
  animSpeed: number;
  /** Hovering a card enlarges it in place (off: the preview at the side). */
  zoomCards: boolean;
  view: ViewMode;
  stops: string[];
  opponent: Opponent;
  aiDelay: number;
  sound: boolean;
}

const DEFAULTS: Saved = {
  autoPay: true,
  autoPass: true,
  flip: false,
  rewinds: false,
  animations: true,
  animSpeed: 1,
  zoomCards: true,
  view: 'all',
  stops: [],
  opponent: 'human',
  aiDelay: 450,
  sound: false,
};

const KEY = 'tcg-settings-v2';

function load(): Saved {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) return { ...DEFAULTS, ...(JSON.parse(raw) as Partial<Saved>) };
  } catch {
    // Storage blocked (private mode): defaults.
  }
  return { ...DEFAULTS };
}

class Settings {
  autoPay = $state(DEFAULTS.autoPay);
  autoPass = $state(DEFAULTS.autoPass);
  flip = $state(DEFAULTS.flip);
  rewinds = $state(DEFAULTS.rewinds);
  animations = $state(DEFAULTS.animations);
  animSpeed = $state(DEFAULTS.animSpeed);
  zoomCards = $state(DEFAULTS.zoomCards);
  view = $state<ViewMode>(DEFAULTS.view);
  stops = $state<string[]>(DEFAULTS.stops);
  /** Who plays Player 2: you (hot seat), the computer, or random moves. */
  opponent = $state<Opponent>(DEFAULTS.opponent);
  /** The computer's thinking time per decision, in ms. */
  aiDelay = $state(DEFAULTS.aiDelay);
  sound = $state(DEFAULTS.sound);

  constructor() {
    Object.assign(this, load());
  }

  save(): void {
    const s: Saved = {
      autoPay: this.autoPay,
      autoPass: this.autoPass,
      flip: this.flip,
      rewinds: this.rewinds,
      animations: this.animations,
      animSpeed: this.animSpeed,
      zoomCards: this.zoomCards,
      view: this.view,
      stops: this.stops,
      opponent: this.opponent,
      aiDelay: this.aiDelay,
      sound: this.sound,
    };
    try {
      localStorage.setItem(KEY, JSON.stringify(s));
    } catch {
      // Not saved; fine.
    }
  }

  toggleStop(step: string): void {
    this.stops = this.stops.includes(step) ? this.stops.filter((x) => x !== step) : [...this.stops, step];
    this.save();
  }

  /** The `auto PAY PASS STOPS [SEAT]` command for the session (a seat: online, only that player's). */
  autoCommand(seat?: number): string {
    return `auto ${this.autoPay ? 1 : 0} ${this.autoPass ? 1 : 0} ${this.stops.join(',') || '-'}${seat === undefined ? '' : ` ${seat}`}`;
  }
}

export const settings = new Settings();

export const reducedMotion = typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
