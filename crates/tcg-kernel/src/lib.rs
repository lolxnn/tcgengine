//! The rules kernel (`docs/architectures/v0.5.md` §5).
//!
//! K1 scope (§9.5): game start with the London mulligan (103), turn structure (500–514), priority
//! (117), playing lands (305, 116.2a), combat with creatures placed by the setup (506–511), the
//! K1 state-based actions (704.5a, b, f, g), game end (104), limits (§5.12), one continuation
//! stack (§5.2) with every change proposed as an event batch (§5.3), decisions (§5.10), views
//! (§6), replays and snapshots.
//!
//! Not in K1, and therefore absent (P1), never approximated: casting and the stack's contents,
//! mana and mana abilities, abilities of any kind (the capability gate rejects every card that has
//! one), replacement and prevention, triggers, continuous effects. They arrive in K2–K5.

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
