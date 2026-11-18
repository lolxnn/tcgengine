// Page-level UI state that isn't the game: popovers, the hovered card, panels and dialogs.
import { PRESETS } from './presets';
import type { Obj, Option } from './types';

export interface MenuState {
  x: number;
  y: number;
  title?: string;
  options?: Option[];
  cards?: Obj[];
}

class Ui {
  menu = $state<MenuState | null>(null);
  /** The card under the pointer (for the preview). */
  zoom = $state<{ id: string; name: string; img: string; text: string; left: boolean; top: number } | null>(null);
  /** The candidate target under the pointer (a dashed arrow to it). */
  hoverTarget = $state<string | null>(null);
  /** The objects of the log line under the pointer (lit on the board). */
  logHover = $state<string[]>([]);
  /** The side panels on a narrow screen (they become drawers). */
  rightOpen = $state(false);
  engineOpen = $state(false);
  inspecting = $state<string | null>(null);
  newGame = $state(false);
  deckBuilder = $state<null | { seat: 0 | 1 }>(null);
  /** The two deck lists of the next game (shared by the new-game dialog and the deck builder). */
  decks = $state<[string, string]>([PRESETS['ISD: Red-Green Werewolves'], PRESETS['ISD: Blue-Black self-mill Zombies']]);
  help = $state(false);
  summary = $state(false);
  /** Bumped when an animation should play the phase sweep. */
  speed = $state(1);

  closeMenu(): void {
    this.menu = null;
  }
}

export const ui = new Ui();
