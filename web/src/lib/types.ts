// The JSON the session (crates/tcg-play) answers with. Every rule is the engine's; the page
// only draws this and sends back the index of the chosen option.

/** A seat, 0-based, in turn order from the first player (two to eight: the engine is n-player). */
export type Seat = number;

export interface Obj {
  id: string;
  /** The card's identity across zones (an object changes with each zone change, 400.7). */
  key: string | number;
  name: string | null;
  img: string;
  text: string;
  types: string;
  tapped: boolean;
  damage: number;
  power: number | null;
  toughness: number | null;
  controller: Seat;
  counters: [string, number][];
  /** An object id, or "p0"/"p1" for an Aura on a player. */
  attached: string | null;
  token: boolean;
  ability: boolean;
  attacking: boolean;
  /** 508.1b: what it attacks: a player ("pN") or a planeswalker's id; null when not attacking. */
  attacks: string | null;
  blocking: string[];
  targets: string[];
}

export interface Player {
  life: number;
  library: number;
  lost: boolean;
  /** W U B R G C */
  pool: number[];
  /** Restricted mana (106.6), W U B R G C: not in `pool`; it pays only what its source says. */
  restricted: number[];
  counters: [string, number][];
  hand: Obj[];
  graveyard: Obj[];
  /** The top card of the library, while an effect shows it (401.5): none or one. */
  top: Obj[];
  /** The city's blessing (702.131c). */
  blessed: boolean;
  /** The command zone: commanders and emblems. */
  command: Obj[];
  /** This player's commanders, wherever they are: the card's key, its name, the tax its next cast from
   * the command zone adds (903.8), and the combat damage it has dealt to each player (903.10a). */
  commanders: [number, string, number, [Seat, number][]][];
}

export type OptionCat = 'play' | 'cast' | 'activate' | 'mana' | 'pick' | 'attack' | 'block' | 'pay' | 'pass' | 'done' | 'cancel' | 'other';

export interface Option {
  i: number;
  label: string;
  cat: OptionCat | string;
  obj: string | null;
  /** A number answer's value (modes, trigger order), else null. */
  num: number | null;
  /** An attack's or a block's aim (508.1b, 509.1a): the player ("pN") or planeswalker attacked, the attacker blocked. */
  to: string | null;
  /** Whether auto-pay does it (crates/tcg-play auto.rs): a cast or an activation it can pay for all of,
   * at priority; a source it would use, while a cost is paid (false: a source with a price, the
   * player's to use). Null for other options. */
  auto?: boolean | null;
}

/** A decision the page shows as a dialog (crates/tcg-play `frame_json`): what it's part of
 * ("Resolving", "Casting", …) and its source's name, then what the kind needs. */
export type Frame = { context: string; source: string } & (
  | {
      /** 401.4: cards chosen one by one because their order matters; `place`: they then go on top
       * of / to the bottom of a library ('' unknown); `upto`: any number of them (scry). */
      kind: 'order';
      place: 'top' | 'bottom' | '';
      count: number;
      upto: boolean;
    }
  | { kind: 'modes'; any: boolean; name: string; img: string; modes: string[] }
  | { kind: 'triggers'; items: { num: number; source: string; text: string; card: PickCard }[] }
  /** Objects to choose: `count` of them (`upto`: or fewer). */
  | { kind: 'pick'; count: number; upto: boolean; prompt: string; cards: PickCard[] }
  /** Yes or no, a number, a player, a color, a name: the options, about these cards. */
  | { kind: 'options'; prompt: string; cards: PickCard[] }
  /** 118.3: `count` counters to remove for a cost, one at a time underneath, from among these permanents' (by
   * kind; `one`: all from the same permanent). */
  | { kind: 'counters'; count: number; one: boolean; items: { card: PickCard; kinds: [string, number][] }[] }
  /** How many of each kind of a permanent's counters (asked a kind at a time; `current` is the one asked now). */
  | { kind: 'amounts'; current: string; card: PickCard; kinds: [string, number][] }
);

export type DecisionType = 'priority' | 'attackers' | 'blockers' | 'mana' | 'pay' | 'target' | 'choose' | string;

/** A card an option refers to that the board doesn't show (in a library, a graveyard, exile, a
 * hidden hand): the decision offers it in a picker. */
export interface PickCard {
  id: string;
  name: string;
  img: string;
  text: string;
  types: string;
  power: number | null;
  toughness: number | null;
  /** Who controls it (or owns it, out of play). */
  controller: Seat | null;
}

export interface Pending {
  decider: Seat;
  for: Seat;
  kind: string;
  type: DecisionType;
  /** Cards behind options that aren't on the board (shown in the picker instead). */
  cards: PickCard[];
  /** Cards the decider may cast or play from outside their hand, by id: the zone each is in
   * ("exile", "library", "graveyard", "command"), the names of what lets them (601.3; empty when
   * the card's own rule does: flashback, foretell), and the card's name (also for one exiled face
   * down, which the decider sees). The hand shows them as ghosts (lib/ghosts). */
  from: Record<string, [string, string[], string]>;
  options: Option[];
  frame: Frame | null;
  /** A choice of objects all on the table, made there (arch: web.decisions): how many, whether fewer may
   * be chosen, the order's place (401.4; `null`: the order doesn't matter), the prompt. */
  select: { count: number; upto: boolean; place: 'top' | 'bottom' | '' | null; prompt: string } | null;
  /** A yes or no about these objects on the table (keep this hand): outlined there. */
  about: string[];
}

export type Chance =
  | { kind: 'chooser' | 'first'; player: Seat }
  | { kind: 'die'; player: Seat; sides: number; result: number }
  | { kind: 'coin'; player: Seat; won: boolean };

export interface Recent {
  text: string;
  /** The objects involved: for a cast or an activation, the spell or ability first, then its targets
   * ("pN": a player); for a trigger, its source. */
  ids: string[];
  /** A cast, an activation or a trigger (shown after it has left the stack: components/table/Played.svelte). */
  kind?: 'cast' | 'activate' | 'trigger';
  /** Its card's name. */
  name?: string;
  /** Its controller's seat (-1: none). */
  who?: number;
  /** A cast's or an activation's targets by name, in the order of `ids` after the first. */
  targets?: string[];
}

export interface LogLine {
  /** turn, step, head (an action), detail (what it did), quiet (bookkeeping, folded away) */
  k: 'turn' | 'step' | 'head' | 'detail' | 'quiet';
  t: string;
  /** The rule it follows ("" if none). */
  r: string;
  ids: string[];
}

export interface State {
  turn: number;
  active: Seat;
  step: string | null;
  outcome: string | null;
  /** 732.1: the game's day/night designation (null: neither). */
  daynight: 'day' | 'night' | null;
  players: Player[];
  battlefield: Obj[];
  stack: Obj[];
  exile: Obj[];
  pending: Pending | null;
  log: LogLine[];
  /** Why each known card in a hand can't be played by its owner now: [text, rule]. */
  why: Record<string, [string, string]>;
  /** The mana still owed for the cost being paid ("" when none). */
  owed: string;
  /** What chance decided since the page's last answer (103.1, 705, 706): shown on the table. */
  chance: Chance[];
  recent: Recent[];
  steps: string[];
  /** The combat damage since the last answer (510.2): [source, target ("pN": a player), amount]. */
  hits?: [string, string, number][];
  answers: number;
  paying: boolean;
}

export interface PoolCard {
  name: string;
  img: string;
  text: string;
  land: boolean;
  cost: string;
  mv: number;
  /** A subset of "WUBRG". */
  colors: string;
  types: string;
  subtypes: string;
  pt: string | null;
  /** It can be a commander by itself (903.3). */
  commander: boolean;
  /** Its color identity (903.4), a subset of "WUBRG". */
  identity: string;
}

export interface Debug {
  frames: { name: string; detail: string }[];
  batches: { batch: string; events: { id: number; lineage: number; text: string; cause: string; private: boolean; raw: string }[] }[];
  hash: string;
  events: number;
  answers: number;
  nodes: number;
  snapshots: number;
}

/** [id, parent, turn, decider, onPath, label] */
export type TreeNode = [number, number, number, Seat, boolean, string];
/** [node, turn, decider, human, label] */
export type PathNode = [number, number, Seat, boolean, string];

export interface Inspect {
  name: string;
  printed: string;
  projected: string;
  view: string;
}

export interface EngineError {
  error: string;
}
