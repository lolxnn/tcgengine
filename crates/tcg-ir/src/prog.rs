//! IR v2 programs (`ir-v2.md` §5–§7, §10): the K2 subset.
//!
//! Bindings are positional ([`Bind`]): the compiler alpha-normalizes names (R6). A binding's
//! kind (Live, Moved, Result, ir-v2 §6.2) follows from what produced it and is recorded in
//! [`Program::binds`].

use alloc::boxed::Box;
use alloc::vec::Vec;

use crate::{CardType, ManaCost, Supertype};

/// A binding slot in a program's environment.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Bind(pub u16);

/// ir-v2 §6.2
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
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
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ZoneName {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cmp {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}

/// A predicate over one object, with an implicit subject (ir-v2 §7.4).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Pred {
    Any,
    Type(CardType),
    Supertype(Supertype),
    Subtype(alloc::string::String),
    ControlledBy(Box<Expr>),
    OwnedBy(Box<Expr>),
    Tapped,
    Untapped,
    /// Not `this`.
    Other,
    Is(Box<Expr>),
    /// Same name as the object (ir-v2 §7.4 `same-name-as`).
    SameNameAs(Box<Expr>),
    Power(Cmp, Box<Expr>),
    Toughness(Cmp, Box<Expr>),
    ManaValue(Cmp, Box<Expr>),
    And(Vec<Pred>),
    Or(Vec<Pred>),
    Not(Box<Pred>),
}

/// An expression (ir-v2 §7). Typing is checked by the compiler.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Expr {
    Int(i64),
    Bool(bool),
    /// The object the ability belongs to (ir-v2 §7.1).
    This,
    /// The ability's controller.
    You,
    Var(Bind),
    /// All players still in the game, APNAP order.
    Players,
    Opponents(Box<Expr>),
    ControllerOf(Box<Expr>),
    OwnerOf(Box<Expr>),
    /// Objects in the zones matching the predicate. Hand, library and graveyard are per player:
    /// `owner` restricts them (None: every player's).
    Objects {
        zones: Vec<ZoneName>,
        owner: Option<Box<Expr>>,
        pred: Pred,
    },
    /// Players or objects matching: used for "any target" (115.4).
    PlayersOrObjects {
        players: bool,
        objects: Box<Expr>,
    },
    /// The top `n` cards of a player's library, top first.
    TopOfLibrary(Box<Expr>, Box<Expr>),
    Count(Box<Expr>),
    Power(Box<Expr>),
    Toughness(Box<Expr>),
    ManaValue(Box<Expr>),
    Life(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Compare(Cmp, Box<Expr>, Box<Expr>),
    Exists(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Not(Box<Expr>),
    /// Union of object sets (ir-v2 §6.1 `collect`).
    Union(Vec<Expr>),
}

/// Where a moved object goes in its new zone.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Place {
    Top,
    Bottom,
}

/// Why a move happens, when the CR distinguishes it (v0.5 §5.3.1: keyword actions are lowered to
/// moves with their cause).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum MoveCause {
    Effect,
    /// 701.13
    Exile,
    /// 701.17
    Mill,
}

/// Mana an effect adds (106).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ManaSpec {
    Exactly(ManaCost),
    /// One mana of any one of these colors (W U B R G as indices 0..5); chosen on resolution.
    OneOf(Vec<u8>),
}

/// ir-v2 §6.3: core verbs, one event kind each.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Verb {
    Move { objs: Expr, to: ZoneName, place: Place, tapped: bool, under: Option<Expr>, cause: MoveCause },
    Destroy(Expr),
    Sacrifice(Expr),
    Discard(Expr),
    Counter(Expr),
    Draw { who: Expr, n: Expr },
    Damage { source: Expr, amount: Expr, to: Expr },
    GainLife { who: Expr, n: Expr },
    LoseLife { who: Expr, n: Expr },
    Shuffle(Expr),
    AddMana { who: Expr, mana: ManaSpec },
    Tap(Expr),
    Untap(Expr),
}

/// How many objects a choice takes.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Count {
    /// Exactly n, or all of them if fewer exist (609.3).
    Exactly(Expr),
    /// Up to n.
    UpTo(Expr),
}

/// ir-v2 §6.1
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Stmt {
    Let {
        bind: Bind,
        expr: Expr,
    },
    /// Bind the result of a verb or block.
    As {
        bind: Bind,
        stmt: Box<Stmt>,
    },
    Choose {
        bind: Bind,
        from: Expr,
        by: Expr,
        count: Count,
        hidden: bool,
    },
    /// P chooses yes or no; the body runs on yes. Result: whether it ran.
    May {
        by: Expr,
        body: Vec<Stmt>,
    },
    If {
        cond: Expr,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
    ForEach {
        bind: Bind,
        over: Expr,
        body: Vec<Stmt>,
    },
    /// Inside `ForEach`: add objects to the collected set bound by the enclosing `As`.
    Yield(Expr),
    /// 101.4: decisions in order, events in one batch at the end.
    Together(Vec<Stmt>),
    /// Pay a cost during resolution; result: whether it was paid.
    Pay {
        cost: Cost,
        by: Expr,
        optional: bool,
    },
    Verb(Verb),
}

/// One component of a cost (ir-v2 §10).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum CostPart {
    /// {T} (107.5)
    Tap,
    Sacrifice {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    Discard {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    ExileFrom {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    PayLife(u32),
}

#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Cost {
    pub mana: Option<ManaCost>,
    pub parts: Vec<CostPart>,
}

/// A target (115): one object or player from `from`.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Target {
    pub bind: Bind,
    pub from: Expr,
}

/// What is chosen as the ability is put on the stack (ir-v2 §5.1).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Header {
    pub targets: Vec<Target>,
    pub additional_cost: Option<Cost>,
}

/// A compiled program: the header, the body, and the kind of each binding slot.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Program {
    pub header: Header,
    pub body: Vec<Stmt>,
    pub binds: Vec<BindKind>,
}

/// Activation options (ir-v2 §5.2).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct ActivationOpts {
    /// Activate only as a sorcery (602.5d).
    pub sorcery: bool,
}

/// ir-v2 §5: K2 kinds.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Ability {
    Spell(Program),
    Activated { cost: Cost, opts: ActivationOpts, program: Program },
}
