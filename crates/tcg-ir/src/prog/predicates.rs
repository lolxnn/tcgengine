//! Predicates (arch: language.ir.families): conditions on objects and players.

use super::*;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Cmp {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}
/// A predicate over one object, with an implicit subject (arch: language.ir.families).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Pred {
    Any,
    Type(CardType),
    Supertype(Supertype),
    Subtype(alloc::string::String),
    /// 702.30a: came under the player's control since the beginning of their last upkeep (echo).
    ControlSinceLastUpkeep(Box<Expr>),
    ControlledBy(Box<Expr>),
    /// 301.5a, 303.4: attached to the object (an Aura, Equipment or Fortification).
    AttachedTo(Box<Expr>),
    OwnedBy(Box<Expr>),
    /// 111.1: a token (`(not token)`: nontoken).
    Token,
    /// 701.27h: a double-faced permanent with its back face up.
    Transformed,
    /// 723.3a: a permanent with the prepared designation.
    Prepared,
    /// 601.2a: a spell cast from this zone ("if you cast it from your hand"); a copy wasn't cast.
    CastFrom(ZoneName),
    /// 702.95b: a creature paired with another (soulbond).
    Paired,
    /// 702.171b: a saddled permanent (until end of turn).
    Saddled,
    /// 702.170a: a plotted card (in exile).
    Plotted,
    /// 702.185b: a warped card (in exile).
    Warped,
    /// A permanent with the named designation (701.37b monstrous, 701.54b Ring-bearer).
    Designated(alloc::string::String),
    /// 702.143c: a foretold card in exile, or a spell that was a foretold card.
    Foretold,
    /// 118.9: a spell (or the permanent it became) cast with the alternative cost of this name.
    CastVia(alloc::string::String),
    Tapped,
    Untapped,
    /// 708.2: a face-down permanent or spell (as it last existed, for one that left).
    FaceDown,
    /// 107.4f: a Phyrexian mana symbol in its mana cost ("a spell with {P} in its mana cost").
    PhyrexianMana,
    /// Not `this`.
    Other,
    Is(Box<Expr>),
    /// Same name as the object (arch: language.ir.families `same-name-as`).
    SameNameAs(Box<Expr>),
    Power(Cmp, Box<Expr>),
    Toughness(Cmp, Box<Expr>),
    ManaValue(Cmp, Box<Expr>),
    /// 202.1: its mana cost is exactly this one (an object with no mana cost has none).
    ManaCostIs(Box<ManaCost>),
    /// Has a keyword ability (arch: language.ir.families `has`), by keyword identity.
    Has(alloc::string::String),
    /// A color (105).
    Color(ColorIndex),
    /// 105.2: its number of colors is within [lo, hi]: colorless (0, 0, 105.2c), monocolored
    /// (1, 1, 105.2a), multicolored (2, 5, 105.2b).
    ColorCount(u8, u8),
    /// A card drawn this turn (turn history, arch: language.ir.families; Sylvan Library, S8).
    DrawnThisTurn,
    /// Has the color given by a value (W U B R G = 0..5), e.g. a chosen color.
    ColorIs(Box<Expr>),
    /// Has the name of the card with this id (a chosen card name, 201.4).
    Named(Box<Expr>),
    /// Has this name (201.2a).
    NameIs(alloc::string::String),
    /// Has the creature type given as a value (a chosen type).
    SubtypeValue(Box<Expr>),
    /// The permanent type a choice stored (an index into `PERMANENT_TYPES`, 110.4).
    TypeValue(Box<Expr>),
    /// Was dealt damage this turn by the object (turn history).
    DealtDamageBy(Box<Expr>),
    /// 120.3: an object dealt damage this turn, by any source ("each creature that was dealt
    /// damage this turn").
    DamagedThisTurn,
    /// Is in this zone.
    InZone(ZoneName),
    /// Is a spell (a card or copy on the stack, not an ability, 112.1).
    Spell,
    /// Shares a color with the object (intimidate, 702.13b).
    SharesColorWith(Box<Expr>),
    /// Shares a card type with the object (205.2a).
    SharesTypeWith(Box<Expr>),
    /// "Shares a creature type with": a creature type both have (205.3m).
    SharesCreatureTypeWith(Box<Expr>),
    /// 115.9b: a spell or ability with a chosen target matching the predicate.
    Targets(Box<Pred>),
    /// A spell or ability with exactly one target, an object matching (Precursor Golem).
    TargetsOnly(Box<Pred>),
    /// An object the spell could target (a legal candidate for one of its targets, 115.1).
    CouldTarget(Box<Expr>),
    /// An Aura or Equipment is attached to it.
    Enchanted,
    /// 509.1h: an attacking creature that is unblocked (blockers have been declared and it
    /// wasn't blocked, or it entered attacking afterwards).
    Unblocked,
    /// 700.9: it has a counter, is equipped, or is enchanted by an Aura its controller controls.
    Modified,
    /// 508.1k, 509.1g: attacking / blocking.
    Attacking,
    Blocking,
    /// 508.1b, 506.4: an attacking creature whose attack target is one of these players (not a
    /// planeswalker or battle).
    AttackingPlayers(Box<Expr>),
    /// 509.1g: a creature blocking one of these objects.
    BlockingAny(Box<Expr>),
    /// 509.1g-h: a creature blocked by one of these objects.
    BlockedBy(Box<Expr>),
    /// 301.5a: an Equipment is attached to it.
    Equipped,
    /// 115.9b: a spell or ability with a chosen target that is one of these players, still in
    /// the game.
    TargetsPlayer(Box<Expr>),
    /// 202.3: an object whose mana value is even (`true`) or odd (zero is even).
    ManaValueEven(bool),
    /// 107.3, 202.1: an object with {X} in its mana cost.
    XInManaCost,
    /// Has a number of counters of a kind (122).
    Counters(alloc::string::String, Cmp, Box<Expr>),
    And(Vec<Pred>),
    Or(Vec<Pred>),
    Not(Box<Pred>),
    /// 903.3d: a commander (in any zone; the designation follows the card).
    Commander,
    /// 400.7: the object was put into the zone it is in this turn ("a card in your graveyard that
    /// was put there from the battlefield this turn"): from that zone, if given; discarded
    /// (701.9a), if asked.
    ArrivedThisTurn {
        from: Option<ZoneName>,
        discarded: bool,
    },
    /// 601.3e: a card that could be cast as a spell matching the predicate, as some face of it.
    AsSpell(Box<Pred>),
    /// A keyword's predicate parameter (`Expr::PredLit` bound as its argument): matches what
    /// that predicate matches, evaluated in the keyword instance's context ("affinity for
    /// [text]", "[type]cycling", 702.41a, 702.29e).
    Param(Box<Expr>),
}
