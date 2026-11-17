//! Events: the only way the game changes (v0.5 §5.3). Each kind has a CR-defined unit
//! (§5.3.1). Proposed events are wrapped in an [`EventEnv`] and applied in batches by the
//! `Propose` frame.

use alloc::vec::Vec;

use tcg_base::{Canon, Sink};

use crate::db::CardId;
use crate::ids::{BatchId, EventId, ObjectId, PlayerId, PlayerSet};
use crate::protocol::Outcome;
use crate::state::{Step, Zone};

/// Where a moved object goes within its new zone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Position {
    Top,
    Bottom,
}

/// Why an event happens (v0.5 §5.3.3; S10). K1 causes only.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    /// A turn-based action or rules procedure.
    Procedure,
    /// A state-based action (704).
    Sba,
    /// Playing a land (116.2a).
    PlayLand,
    /// 103.5
    Mulligan,
    /// 514.1
    Cleanup,
}

/// Why a player lost (104.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LossReason {
    /// 104.3a
    Concession,
    /// 704.5a
    Life,
    /// 704.5b
    EmptyLibrary,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DamageTarget {
    Player(PlayerId),
    Object(ObjectId),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// 103.1: the player who will choose who plays first was determined (randomly).
    ChooserDetermined {
        player: PlayerId,
    },
    /// 103.1: who takes the first turn.
    StartingPlayer {
        player: PlayerId,
    },
    /// 701.24
    Shuffle {
        player: PlayerId,
    },
    /// 121.2: one card. `card` is the card drawn (its new object); `None` when the library was
    /// empty (704.5b).
    Draw {
        player: PlayerId,
        card: Option<ObjectId>,
    },
    /// 400.7: `object` leaves its zone; once applied, `new` is the object it became.
    /// `card` is `None` in the redacted form of a move between hidden zones.
    Move {
        object: ObjectId,
        card: Option<CardId>,
        from: Zone,
        to: Zone,
        position: Position,
        tapped: bool,
        new: Option<ObjectId>,
    },
    /// 103.5
    Mulligan {
        player: PlayerId,
        count: u32,
    },
    /// 701.26
    Tap {
        object: ObjectId,
    },
    Untap {
        object: ObjectId,
    },
    /// 120: one (source, recipient, amount).
    Damage {
        source: ObjectId,
        to: DamageTarget,
        amount: u32,
        combat: bool,
    },
    /// 119.3, 120.3a
    LifeLoss {
        player: PlayerId,
        amount: u32,
    },
    /// 514.2
    DamageRemoved {
        object: ObjectId,
    },
    TurnBegan {
        player: PlayerId,
        number: u32,
    },
    StepBegan {
        step: Step,
    },
    /// 508.1
    AttackerDeclared {
        attacker: ObjectId,
        defender: PlayerId,
    },
    /// 509.1
    BlockerDeclared {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    /// 511.3
    CombatEnded,
    /// 104.3
    LoseGame {
        player: PlayerId,
        reason: LossReason,
    },
    /// 104
    GameOver {
        outcome: Outcome,
    },
}

/// The envelope of every proposed and applied event (v0.5 §5.3.3).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EventEnv {
    pub id: EventId,
    /// Simultaneity (v0.5 §5.3.1).
    pub batch: BatchId,
    /// The originally proposed event this one descends from (614.5); itself in K1, where nothing
    /// is replaced.
    pub lineage: EventId,
    pub cause: Cause,
    pub event: Event,
}

/// Who may see an event (P8). A private event has a redacted form for everyone else.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Visibility {
    Public,
    Private { to: PlayerSet, redacted: Event },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LogEntry {
    pub env: EventEnv,
    pub visibility: Visibility,
}

impl Canon for Position {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(*self as u8);
    }
}

impl Canon for DamageTarget {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            DamageTarget::Player(p) => {
                s.u8(0);
                p.canon(s);
            }
            DamageTarget::Object(o) => {
                s.u8(1);
                o.canon(s);
            }
        }
    }
}

/// The events a list of log entries shows to `viewer` (`None`: omniscient).
pub(crate) fn visible_to(entries: &[LogEntry], viewer: Option<PlayerSet>) -> Vec<Event> {
    entries
        .iter()
        .map(|e| match (&e.visibility, viewer) {
            (Visibility::Private { to, redacted }, Some(v)) if to.0 & v.0 == 0 => redacted.clone(),
            _ => e.env.event.clone(),
        })
        .collect()
}
