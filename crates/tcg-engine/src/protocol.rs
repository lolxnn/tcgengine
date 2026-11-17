//! The decision protocol: the embedding surface (§7).

use alloc::vec::Vec;
use tcg_ir::{CardId, ManaType};

use crate::event::LossReason;
use crate::ids::{DecisionId, ObjectId, PlayerId, TargetRef};

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Pending {
    pub id: DecisionId,
    pub player: PlayerId,
    pub kind: DecisionKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum ChoiceReason {
    /// 514.1: discard down to maximum hand size.
    DiscardToHandSize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum DecisionKind {
    /// 103.1: the randomly chosen player picks who takes the first turn. Response: `Player`.
    ChooseStartingPlayer,
    /// 103.5. Responses: `Keep` | `Mulligan`.
    Mulligan,
    /// 103.5 (London mulligan): put `n` more cards on the bottom, one `Object` at a time.
    PutOnBottom {
        n: u32,
    },
    /// 117: `Pass` | `PlayLand` | `Cast` | `ActivateMana`.
    Priority,
    ChooseMode {
        of: ObjectId,
    },
    /// 601.2c. `Target` | `Cancel`.
    ChooseTarget {
        of: ObjectId,
        slot: u16,
    },
    /// 601.2g–h. `ActivateMana` | `Spend` | `Cancel`. Finishes automatically once paid.
    /// `remaining` is what is still unpaid.
    PayCost {
        of: ObjectId,
        remaining: tcg_ir::ManaCost,
    },
    /// 508.1. `Attack` | `Done`.
    DeclareAttacker,
    /// 509.1. `Block` | `Done`.
    DeclareBlocker,
    /// 510.1c / 702.19b: how much of `attacker`'s remaining damage goes to `blocker`:
    /// `Number(n)` with `min <= n <= max`.
    AssignCombatDamage {
        attacker: ObjectId,
        blocker: ObjectId,
        min: u32,
        max: u32,
    },
    OrderTriggers {
        ids: Vec<ObjectId>,
    },
    ChooseReplacement {
        event: u32,
    },
    /// One `Object` at a time; `n` still to choose.
    ChooseObjects {
        reason: ChoiceReason,
        min: u32,
        max: u32,
    },
    ChooseNumber {
        reason: ChoiceReason,
        min: u32,
        max: u32,
    },
}

/// Which part of a cost a mana unit pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Pip {
    Typed(ManaType),
    Generic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum Response {
    Player(PlayerId),
    Keep,
    Mulligan,
    Object(ObjectId),
    Pass,
    PlayLand(ObjectId),
    Cast(ObjectId),
    /// 602: activate non-mana activated ability `ability` of `source`.
    Activate {
        source: ObjectId,
        ability: u16,
    },
    ActivateMana {
        source: ObjectId,
        mana: ManaType,
    },
    Target(TargetRef),
    /// Spend pool unit `unit` (index into the pool) on `pip`.
    Spend {
        unit: u32,
        pip: Pip,
    },
    Attack {
        attacker: ObjectId,
        defender: PlayerId,
    },
    Block {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    Number(u32),
    Done,
    Cancel,
    /// Only appears in replays: records a call to `Game::concede`.
    Concede(PlayerId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Outcome {
    /// Empty means the game is a draw (104.4a).
    pub winners: Vec<PlayerId>,
    pub losers: Vec<(PlayerId, LossReason)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status<'a> {
    Pending(&'a Pending),
    Over(&'a Outcome),
    Faulted(&'a EngineFault),
}

/// The host's input was invalid; the state is unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RulesError {
    StaleDecision { expected: DecisionId, got: DecisionId },
    IllegalResponse,
    NoPendingDecision,
    UnknownPlayer,
    AlreadyLost,
}

/// An internal invariant was violated. The game is poisoned.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EngineFault {
    pub what: alloc::borrow::Cow<'static, str>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct FormatConfig {
    pub starting_life: i32,
    pub opening_hand: u32,
    pub max_hand_size: u32,
}

impl Default for FormatConfig {
    fn default() -> Self {
        FormatConfig { starting_life: 20, opening_hand: 7, max_hand_size: 7 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct PlayerSetup {
    pub deck: Vec<CardId>,
}

impl PlayerSetup {
    pub fn new(deck: Vec<CardId>) -> PlayerSetup {
        PlayerSetup { deck }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub struct GameSetup {
    pub format: FormatConfig,
    pub players: Vec<PlayerSetup>,
    pub seed: u64,
    /// §8: shuffles consume host entropy. Not yet supported.
    pub external_entropy: bool,
}

impl GameSetup {
    pub fn new(players: Vec<PlayerSetup>, seed: u64) -> GameSetup {
        GameSetup { format: FormatConfig::default(), players, seed, external_entropy: false }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SetupError {
    /// Multiplayer needs 800.4 (leaving the game), which is not implemented yet.
    UnsupportedPlayerCount(u32),
    UnknownCard(CardId),
    UnplayableCard(CardId),
    ExternalEntropyUnsupported,
    TooManyObjects,
}
