//! IR v2 programs (arch: language.ir.families).
//!
//! Bindings are positional ([`Bind`]): the compiler alpha-normalizes names (R6). A binding's
//! kind (Live, Moved, Result, arch: language.ir.bindings) follows from what produced it and is recorded in
//! [`Program::binds`].

use alloc::boxed::Box;
use alloc::vec::Vec;

use tcg_derive::Canon;

use crate::{CardDef, CardType, ManaCost, Supertype};

mod abilities;
mod costs;
mod expressions;
mod modifications;
mod patterns;
mod predicates;
mod rules;
mod statements;
mod verbs;

// One file per family of the card language (the families of `docs/language-reference.md`).
pub use {
    abilities::*, costs::*, expressions::*, modifications::*, patterns::*, predicates::*, rules::*, statements::*,
    verbs::*,
};

/// A binding slot in a program's environment.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub struct Bind(pub u16);

impl Bind {
    /// A cost part's binding that belongs to no program: a part of an alternative or optional
    /// cost given by another rule, paid as part of a spell's cost. Paying it binds nothing (its
    /// slot number is another program's; it used to overwrite the spell's own: Abolish's
    /// discarded Plains became its target, found by XMage).
    pub const NONE: Bind = Bind(u16::MAX);
    /// A part of the alternative cost a spell is cast with (118.9): what it is paid with is recorded on
    /// the spell, and on the permanent it becomes (`Expr::PaidWith`), not bound in a program.
    pub const ALT: Bind = Bind(u16::MAX - 1);
}

/// arch: language.ir.bindings
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum BindKind {
    /// Targets, choices, selections: object references subject to 400.7, read through LKI after
    /// they leave (608.2h).
    Live,
    /// The objects a verb moved, in their new zone (400.7j).
    Moved,
    /// A value: a number, a yes/no, a player.
    Result,
}

/// Zones a selector can range over (400.1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum ZoneName {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    /// 408: the command zone (emblems, commanders).
    Command,
}

/// 110.4: the six permanent types, in the order a permanent-type choice offers them.
pub const PERMANENT_TYPES: [CardType; 6] = [
    CardType::Artifact,
    CardType::Battle,
    CardType::Creature,
    CardType::Enchantment,
    CardType::Land,
    CardType::Planeswalker,
];

/// Colors (105.1), W U B R G as indices 0..5.
pub type ColorIndex = u8;
