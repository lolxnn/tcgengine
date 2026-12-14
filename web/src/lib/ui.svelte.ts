// Page-level UI state that isn't the game: popovers, the hovered card, panels and dialogs.
import type { Obj, Option } from './types';

export interface MenuState {
  /** The point it opens at (its anchor), px from the window's top left. */
  x: number;
  y: number;
  /** It opens upward from the point (a zone of yours, at the bottom), unless there is no room. */
  above?: boolean;
  title?: string;
  options?: Option[];
  cards?: Obj[];
}

/** A finger, not a mouse: a tap opens the card's sheet instead of a menu, hints say "tap". What
 * the device is, not how big its window is: the layout adapts by itself (arch: web.table.layout). */
const COMPACT = '(pointer: coarse)';

export type Sheet = 'menu' | 'log' | 'card' | null;

class Ui {
  compact = $state(typeof matchMedia !== 'undefined' && matchMedia(COMPACT).matches);
  /** Touch screens have no hover: a tap shows a card instead. */
  touch = $state(typeof matchMedia !== 'undefined' && matchMedia('(hover: none)').matches);
  /** The bottom sheet open on a compact screen (one at a time), and the card it shows. */
  sheet = $state<Sheet>(null);
  sheetCard = $state<string | null>(null);
  /** Or a list of cards (a graveyard, exile) in the card sheet. */
  sheetCards = $state<{ title: string; cards: Obj[] } | null>(null);

  constructor() {
    if (typeof matchMedia === 'undefined') return;
    matchMedia(COMPACT).addEventListener('change', (e) => (this.compact = e.matches));
    matchMedia('(hover: none)').addEventListener('change', (e) => (this.touch = e.matches));
  }

  openSheet(s: Sheet, card: string | null = null): void {
    this.sheet = s;
    this.sheetCard = card;
    this.sheetCards = null;
    this.zoom = null;
  }

  /** A card is being dragged (no hover previews meanwhile). */
  dragging = $state(false);

  menu = $state<MenuState | null>(null);
  /** A menu of answers is open: the card zoom would cover them. (A zone's cards, a graveyard or
   * exile, are what the zoom is for.) */
  get menuAsks(): boolean {
    return !!this.menu?.options?.length;
  }
  /** Declaring an attack or a block, Arena-style (lib/declare.svelte.ts): the creature chosen,
   * waiting for what it attacks or blocks to be clicked. */
  declaring = $state<{ source: string; kind: 'attack' | 'block' } | null>(null);
  /** The card under the pointer (for the preview). */
  /** The card preview: beside the left or right column, or at `x` (px from the left: in a
   * dialog, next to the hovered card). `el`: a card on the board, which CardZoom can enlarge. */
  /** The card shown large (CardZoom.svelte): under the cursor, or `held` by a finger (a long press,
   * lib/zoom.ts) until it lifts. */
  zoom = $state<{ id: string; name: string; img: string; text: string; left: boolean; top: number; x?: number; el?: HTMLElement; held?: boolean } | null>(null);
  /** The candidate target under the pointer (a dashed arrow to it). */
  hoverTarget = $state<string | null>(null);
  /** The objects of the log line under the pointer (lit on the board). */
  logHover = $state<string[]>([]);
  /** The side panels on a narrow screen (they become drawers). */
  rightOpen = $state(false);
  engineOpen = $state(false);
  inspecting = $state<string | null>(null);
  newGame = $state(false);
  help = $state(false);
  /** The online lobby. */
  online = $state(false);
  /** The choice dialog put aside (to look at the board) for the decision after this many answers. */
  dialogHidden = $state<number | null>(null);
  /** A new game's opening (who chance picked to choose who goes first) is playing on the table: the
   * choice dialog waits for it, as it would cover it. */
  opening = $state(false);
  /** The bug report dialog. */
  report = $state(false);
  summary = $state(false);
  /** Bumped when an animation should play the phase sweep. */
  speed = $state(1);

  /** Closes the menu, and puts down a creature chosen to attack or block (a click elsewhere,
   * Escape). */
  closeMenu(): void {
    this.menu = null;
    this.declaring = null;
  }
}

export const ui = new Ui();
