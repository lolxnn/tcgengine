//! The decision protocol (arch: engine.api.protocol): one pending decision at a time, a small closed set of
//! kinds, atomic choices (combinatorial choices are sequences of small ones).

use alloc::vec::Vec;

use crate::ids::{DecisionId, ObjectId, PlayerId};
use crate::setup::Limit;

/// Why a decision is asked; lets hosts present it without engine knowledge.
/// What a triggered ability that isn't one of its card's own abilities comes from: the ability
/// that created a delayed trigger (603.7: "at the beginning of the next end step, …"), or a
/// keyword defined as a triggered ability (702.91a battle cry).
#[derive(Clone, PartialEq, Eq, Hash, Debug, tcg_derive::Canon)]
pub enum TriggerOrigin {
    Ability(u16),
    Keyword(alloc::string::String),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Reason {
    /// 103.1: the chosen player decides who takes the first turn.
    StartingPlayer,
    /// 103.5: take a mulligan (`Bool(true)`) or keep.
    Mulligan,
    /// 103.5: put cards from the new hand on the bottom of the library, one at a time.
    MulliganBottom,
    /// 103.6b: reveal this card from the opening hand?
    OpeningHand(ObjectId),
    /// 510.1: assign this blocked creature's combat damage as though it weren't blocked?
    AsThoughUnblocked(ObjectId),
    /// 508.1g, 701.43d: exert this attacker as it attacks?
    Exert(ObjectId),
    /// 514.1: discard down to maximum hand size, one card at a time.
    DiscardToHandSize,
    /// 510.1c: damage the attacker assigns to this blocker.
    CombatDamageTo(ObjectId),
    /// A choice an effect asks for (`choose`, `search`; arch: language.ir.families).
    Effect,
    /// The same, of objects the effect then does this with ("discard two cards", "sacrifice a
    /// creature"): for the question's words.
    For(tcg_ir::Purpose),
    /// 401.4: objects chosen one by one because their order matters ("in any order"); `onto`:
    /// they're then put onto the top (`Some(false)`) or bottom (`Some(true)`) of a library, each
    /// after the previous one, so the last chosen ends outermost.
    Order { bottom: Option<bool> },
    /// A cost component that needs objects chosen (sacrifice, discard, exile-from).
    Cost,
    /// "You may …" (608.2d), or whether to pay an optional cost.
    May,
    /// "Add one mana of any of these colors": answered with the index into `colors`.
    ManaColor { colors: Vec<u8> },
    /// 616.1: which replacement or prevention effect to apply first, answered with the index into
    /// `sources` (the object each effect comes from).
    Replacement { sources: Vec<ObjectId> },
    /// 601.2b: the value of X.
    ChooseX,
    /// 601.2d: how much of the divided amount this target gets.
    Divide(TargetChoice),
    /// 205.3m: a creature type, the index into the database's creature types.
    CreatureType,
    /// 110.4: a permanent type: artifact, battle, creature, enchantment, land, planeswalker
    /// (0..5).
    PermanentType,
    /// 700.2: the mode, 1-based.
    Mode,
    /// 601.2b, 118.9: how the spell is cast: 0 = paying its mana cost (when that's possible),
    /// then each alternative cost, in the order the rules offer them.
    CastingCost,
    /// 702.33a, 601.2b: pay the kicker cost (1) or not (0)?
    Kicker,
    /// 601.2b: pay this named optional additional cost (1) or not (0)? (buyback, 702.27a)
    OptionalCost(alloc::string::String),
    /// 115.7b: which target to change, answered with the index into `targets` (the current ones).
    ChangeTarget { targets: Vec<TargetChoice> },
    /// 704.5j: the legendary permanent to keep.
    LegendRule,
    /// 903.9: whether to put this commander into the command zone.
    CommandZone(ObjectId),
    /// 601.2b: which of these costs is paid ("pay {3} or remove a counter"), the index into `costs`.
    CostChoice { costs: Vec<tcg_ir::Cost> },
    /// How many of this object's counters of this kind (122.1).
    CounterAmount { object: ObjectId, kind: alloc::string::String },
    /// A choice among options an effect names in words ("a +1/+1 counter or two charge counters"),
    /// answered with the index into `labels` (`choose-number :options`; arch: language.ir.families).
    Options { labels: alloc::vec::Vec<alloc::string::String> },
    /// 118.3: an object to remove one of the counters a cost needs from (`one`: all from the same one).
    CounterCost { one: bool },
    /// A kind of counter, the index into `kinds` (122.1).
    CounterKind { kinds: Vec<alloc::string::String> },
    /// Choose a color: W U B R G = 0..5 (105.1).
    ChooseColor,
    /// Choose a card name (201.4): the answer is an index into `cards`.
    CardName { cards: Vec<crate::db::CardId> },
    /// 603.7b: which of simultaneous events a delayed triggered ability triggered for, answered with
    /// the index into `objects` (the object each event is about).
    TriggerEvent { objects: Vec<ObjectId> },
    /// 615.7: how much of this damage (from `source` to `to`) a shield prevents, when it could
    /// prevent other damage dealt at the same time instead.
    Prevent { source: ObjectId, to: TargetChoice },
    /// 603.3b: which of your triggered abilities to put on the stack next, answered with the
    /// index into `sources` (the object each ability comes from).
    TriggerOrder { sources: Vec<ObjectId>, abilities: Vec<(crate::db::CardId, u16, Option<TriggerOrigin>)> },
}

/// A target (115): an object or a player.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum TargetChoice {
    Object(ObjectId),
    Player(PlayerId),
}

/// Which mana ability: one of the card's abilities, or a basic land type's intrinsic one (305.6).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ManaAbility {
    /// An activated ability: the card it's from (the source's own, a copied or a granting
    /// card's, as in `Response::Activate`) and its index among that card's abilities.
    Printed { card: crate::db::CardId, ability: u16 },
    /// Color index W U B R G = 0..4.
    Intrinsic(u8),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeclareKind {
    /// 508.1: answered with `Attack` pairs, then `Done`.
    Attackers,
    /// 509.1: answered with `Block` pairs, then `Done`.
    Blockers,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DecisionKind {
    /// Choose one player from `among`.
    ChoosePlayer {
        reason: Reason,
        among: Vec<PlayerId>,
    },
    YesNo {
        reason: Reason,
    },
    /// Choose one object from `from`; `remaining` choices of this kind follow, this one included.
    /// With `can_stop`, `Done` ends the choice early ("up to").
    ChooseObject {
        reason: Reason,
        from: Vec<ObjectId>,
        remaining: u32,
        can_stop: bool,
    },
    ChooseNumber {
        reason: Reason,
        min: u32,
        max: u32,
    },
    /// 508.4: what a creature put onto the battlefield attacking attacks: a defending player or
    /// a planeswalker one controls. `remaining` such creatures are waiting, this one included.
    Attacking {
        among: Vec<TargetChoice>,
        remaining: u32,
    },
    /// 601.2c: the target for slot `slot`.
    ChooseTarget {
        slot: u16,
        among: Vec<TargetChoice>,
        /// A slot taking a variable number of targets: `Done` ends it (601.2c).
        can_stop: bool,
    },
    /// 601.2g: activate mana abilities before paying, then `Done`.
    ManaAbilities,
    /// 601.2h: pay part of the cost: spend mana, or pay non-mana component `i` (`PayPart`).
    Pay {
        generic: u32,
        colored: [u32; 5],
        parts: u32,
    },
    /// 117: take an action or pass.
    Priority,
    Declare(DeclareKind),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Pending {
    pub id: DecisionId,
    /// Who answers.
    pub decider: PlayerId,
    /// Whose decision it is under the rules (differs from `decider` only when a player controls
    /// another, 724).
    pub for_player: PlayerId,
    pub kind: DecisionKind,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Response {
    Player(PlayerId),
    Bool(bool),
    Object(ObjectId),
    Number(u32),
    Pass,
    /// 116.2a, 305.1
    PlayLand(ObjectId),
    /// 712.3, 305.1: play a modal double-faced card's land back face.
    PlayLandBack(ObjectId),
    /// 116.2b, 702.37e: turn this face-down permanent face up (a special action), paying its
    /// morph cost.
    TurnFaceUp(ObjectId),
    /// 709.5e, 116.2m: pay the mana cost of this locked half (0 left, 1 right) of a Room to unlock
    /// it (a special action).
    UnlockDoor {
        object: ObjectId,
        half: u8,
    },
    /// 601: cast this card.
    Cast(ObjectId),
    /// 602: activate a non-mana activated ability (index among the card's abilities).
    Activate {
        source: ObjectId,
        /// The card whose ability it is (the source's own, a copied one, or a granting Aura's).
        card: crate::db::CardId,
        ability: u16,
        /// Which instance, when the source has this ability more than once (two Equipment
        /// granting the same ability with different referents): 0, 1, …
        nth: u16,
    },
    /// 116.2d: pay to ignore the effect of this static ability (index among the source's card
    /// abilities) until end of turn.
    Ignore {
        source: ObjectId,
        ability: u16,
    },
    /// 605: activate a mana ability.
    ActivateMana {
        source: ObjectId,
        ability: ManaAbility,
    },
    Target(TargetChoice),
    /// Spend one mana of this color (W U B R G C = 0..5) from the pool.
    Spend(u8),
    /// 702.51a Convoke: tap this untapped creature instead of paying one mana: of `color` (one of
    /// the creature's colors), or generic (`None`).
    Convoke {
        creature: ObjectId,
        color: Option<u8>,
    },
    /// 702.66a Delve: exile this card from the payer's graveyard instead of paying one generic.
    Delve(ObjectId),
    /// Pay the non-mana cost component with this index.
    PayPart(u32),
    Attack {
        attacker: ObjectId,
        defender: PlayerId,
    },
    /// 508.1b: attack a planeswalker.
    AttackPlaneswalker {
        attacker: ObjectId,
        planeswalker: ObjectId,
    },
    Block {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    Done,
    /// Abandon the spell or ability being cast or activated (734), or decline a payment.
    Cancel,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// 104.2a
    Win(PlayerId),
    /// 104.4a
    Draw,
    /// A declared limit was reached (arch: engine.api.limits): the game is a draw.
    LimitDraw { limit: Limit, turn: u32 },
}

/// The host's input was invalid; the game is unchanged.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum RulesError {
    GameOver,
    WrongDecision { expected: DecisionId },
    IllegalResponse,
    NotAPlayer,
}

/// Who a view or event stream is for (P8).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Audience {
    Player(PlayerId),
    Spectator,
    Omniscient,
}
