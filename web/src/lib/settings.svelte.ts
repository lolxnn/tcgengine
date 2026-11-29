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
  /** The steps auto-pass goes through even when the player could act (they clicked them off). */
  skips: string[];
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
  skips: [],
  opponent: 'human',
  aiDelay: 450,
  sound: false,
};

const KEY = 'tcg-settings-v2';

/** The steps with priority but the main phases (Untap and Cleanup have none: 502.4, 514.3). Auto-pass
 * stops in each, on any player's turn, when the player can do something there (an instant, an
 * ability: the session's `auto`, crates/tcg-play auto.rs), unless the player clicked it off. Until
 * 2026-11-29 it stopped only in the steps the player had clicked on, and none were by default: no
 * priority in an upkeep or in combat unless something was on the stack (no combat tricks). */
export const PRIORITY_STEPS = ['Upkeep', 'Draw', 'BeginningOfCombat', 'DeclareAttackers', 'DeclareBlockers', 'CombatDamage', 'EndOfCombat', 'End'];

function load(): Saved {
  try {
    const raw = localStorage.getItem(KEY);
    if (raw) {
      // (The old `stops`, the steps clicked on, isn't read: every step is a stop now.)
      const { stops: _old, ...saved } = JSON.parse(raw) as Partial<Saved> & { stops?: unknown };
      return { ...DEFAULTS, ...saved };
    }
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
  skips = $state<string[]>(DEFAULTS.skips);
  /** Where auto-pass stops when the player can act: every step with priority but the skipped ones,
   * and the main phases (the active player always stops there; another player stops there on the
   * active player's turn when they can act: a flash creature, an instant, 117.3d). */
  get stops(): string[] {
    return ['PrecombatMain', 'PostcombatMain', ...PRIORITY_STEPS.filter((s) => !this.skips.includes(s))];
  }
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
      skips: this.skips,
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

  /** A step clicked on the phase bar: skipped if it was a stop, a stop again if it was skipped. */
  toggleStop(step: string): void {
    this.skips = this.skips.includes(step) ? this.skips.filter((x) => x !== step) : [...this.skips, step];
    this.save();
  }

  /** The `auto PAY PASS STOPS [SEAT]` command for the session (a seat: online, only that player's). */
  autoCommand(seat?: number): string {
    return `auto ${this.autoPay ? 1 : 0} ${this.autoPass ? 1 : 0} ${this.stops.join(',') || '-'}${seat === undefined ? '' : ` ${seat}`}`;
  }
}

export const settings = new Settings();

export const reducedMotion = typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
