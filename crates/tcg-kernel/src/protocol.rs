//! The decision protocol (v0.5 §5.10): one pending decision at a time, a small closed set of
//! kinds, atomic choices (combinatorial choices are sequences of small ones).

use alloc::vec::Vec;

use crate::ids::{DecisionId, ObjectId, PlayerId};
use crate::setup::Limit;

/// Why a decision is asked; lets hosts present it without engine knowledge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    /// 103.1: the chosen player decides who takes the first turn.
    StartingPlayer,
    /// 103.5: take a mulligan (`Bool(true)`) or keep.
    Mulligan,
    /// 103.5: put cards from the new hand on the bottom of the library, one at a time.
    MulliganBottom,
    /// 514.1: discard down to maximum hand size, one card at a time.
    DiscardToHandSize,
    /// 510.1c: damage the attacker assigns to this blocker.
    CombatDamageTo(ObjectId),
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
    ChooseObject {
        reason: Reason,
        from: Vec<ObjectId>,
        remaining: u32,
    },
    ChooseNumber {
        reason: Reason,
        min: u32,
        max: u32,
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
    Attack {
        attacker: ObjectId,
        defender: PlayerId,
    },
    Block {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outcome {
    /// 104.2a
    Win(PlayerId),
    /// 104.4a
    Draw,
    /// A declared limit was reached (v0.5 §5.12): the game is a draw.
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
