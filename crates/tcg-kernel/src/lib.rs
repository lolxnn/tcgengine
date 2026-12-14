//! The rules kernel (`docs/architecture/engine/`).
//!
//! It covers game start with the London mulligan (103), turn structure (500–514), priority (117),
//! casting and the stack, combat (506–511), state-based actions, game end (104), limits (arch:
//! engine.api.limits), one continuation stack (arch: engine.turn.frames) with every change proposed
//! as an event batch (arch: engine.events), decisions (arch: engine.api.protocol), views (arch:
//! engine.api.views), replays and snapshots. Whatever the capability gate (arch: engine.db.gate)
//! does not accept is rejected, never approximated (arch: principles.never-approximate).

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod cast;
mod chars;
mod combat;
mod daynight;
mod db;
mod events;
mod frames;
mod game;
mod ids;
mod interp;
mod invariants;
mod patterns;
mod protocol;
mod setup;
mod state;
pub mod stats;
pub mod subtypes;
mod triggers;
mod value;
mod view;

pub use cast::{CastFace, Unplayable};
pub use chars::{AbilityRef, Chars};
pub use db::{CardDb, CardId, DbError};
pub use events::{Cause, DamageTarget, Event, EventEnv, LogEntry, LossReason, Position, Visibility};
pub use game::{Command, CommanderInfo, DecisionContext, Game, Replay, ReplayError};
pub use ids::{BatchId, DecisionId, EventId, ObjectId, PlayerId, PlayerSet};
pub use invariants::Violation;
pub use protocol::{
    Audience, DecisionKind, DeclareKind, ManaAbility, Outcome, Pending, Reason, Response, RulesError, TargetChoice,
    TriggerOrigin,
};
pub use setup::{AttackOption, CommanderOptions, Limit, Limits, Options, PlayerSetup, Setup, SetupError};
pub use state::{DayNight, Step, Zone};
pub use value::Value;
pub use view::{ObjectView, PlayerView, View};
