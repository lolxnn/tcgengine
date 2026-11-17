//! `tcg-engine`: an embeddable, deterministic Magic: The Gathering rules kernel.
//!
//! `no_std + alloc`, zero non-optional dependencies, no `unsafe`, single-threaded, sans-I/O.
//! Cards are data ([`tcg_ir`]); the host drives the game through the decision protocol:
//! read [`Game::status`], enumerate [`Game::legal`], submit with [`Game::respond`].
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod abilities;
mod chars;
mod combat;
mod db;
mod event;
mod game;
mod ids;
mod mana;
mod protocol;
mod sba;
mod select;
mod state;
pub mod util;
mod view;

pub use chars::{Chars, Layer};
pub use db::{Capabilities, CardDb, DbError, Unsupported, capabilities};
pub use event::{Audience, Event, EventCursor, Events, LossReason, MoveCause, Retention, Step, ZoneKind};
pub use game::{Game, REPLAY_FORMAT, RULES_VERSION, Replay, ReplayError, Snapshot};
pub use ids::{CardInstanceId, DecisionId, ObjectId, PlayerId, PlayerSet, TargetRef};
pub use protocol::*;
pub use view::{KnownObj, ObjView, PlayerView, View};
