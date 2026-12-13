//! IR v2 programs (`ir-v2.md` §5–§7, §10): the K2 subset.
//!
//! Bindings are positional ([`Bind`]): the compiler alpha-normalizes names (R6). A binding's
//! kind (Live, Moved, Result, ir-v2 §6.2) follows from what produced it and is recorded in
//! [`Program::binds`].

use alloc::boxed::Box;
use alloc::vec::Vec;

use tcg_derive::Canon;

use crate::{CardDef, CardType, ManaCost, Supertype};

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

/// A cost's parts with their bindings set to `Bind::ALT` (see there).
pub fn alt_bound(parts: &[CostPart]) -> Vec<CostPart> {
    let mut out = unbound(parts);
    for p in &mut out {
        match p {
            CostPart::Sacrifice { bind, .. }
            | CostPart::Discard { bind, .. }
            | CostPart::ExileFrom { bind, .. }
            | CostPart::ReturnToHand { bind, .. }
            | CostPart::ExileX { bind, .. }
            | CostPart::TapUntapped { bind, .. }
            | CostPart::TapPower { bind, .. }
            | CostPart::Materials { bind, .. }
            | CostPart::Blight { bind, .. } => *bind = Bind::ALT,
            _ => {}
        }
    }
    out
}

/// A cost's parts with their bindings set to `Bind::NONE` (see there).
pub fn unbound(parts: &[CostPart]) -> Vec<CostPart> {
    parts
        .iter()
        .cloned()
        .map(|mut p| {
            match &mut p {
                CostPart::Sacrifice { bind, .. }
                | CostPart::Discard { bind, .. }
                | CostPart::ExileFrom { bind, .. }
                | CostPart::ReturnToHand { bind, .. }
                | CostPart::ExileX { bind, .. }
                | CostPart::TapUntapped { bind, .. }
                | CostPart::TapPower { bind, .. }
                | CostPart::Materials { bind, .. }
                | CostPart::Blight { bind, .. } => *bind = Bind::NONE,
                _ => {}
            }
            p
        })
        .collect()
}

/// What the parts of a cost bind.
pub fn binds_of(parts: &[CostPart]) -> impl Iterator<Item = Bind> + '_ {
    parts.iter().filter_map(|p| match p {
        CostPart::Sacrifice { bind, .. }
        | CostPart::Discard { bind, .. }
        | CostPart::ExileFrom { bind, .. }
        | CostPart::ReturnToHand { bind, .. }
        | CostPart::ExileX { bind, .. }
        | CostPart::TapUntapped { bind, .. }
        | CostPart::TapPower { bind, .. }
        | CostPart::Materials { bind, .. }
        | CostPart::Blight { bind, .. } => (*bind != Bind::NONE && *bind != Bind::ALT).then_some(*bind),
        _ => None,
    })
}

/// ir-v2 §6.2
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

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Cmp {
    Lt,
    Le,
    Eq,
    Ge,
    Gt,
}

/// A predicate over one object, with an implicit subject (ir-v2 §7.4).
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
    /// Same name as the object (ir-v2 §7.4 `same-name-as`).
    SameNameAs(Box<Expr>),
    Power(Cmp, Box<Expr>),
    Toughness(Cmp, Box<Expr>),
    ManaValue(Cmp, Box<Expr>),
    /// 202.1: its mana cost is exactly this one (an object with no mana cost has none).
    ManaCostIs(Box<ManaCost>),
    /// Has a keyword ability (ir-v2 §7.4 `has`), by keyword identity.
    Has(alloc::string::String),
    /// A color (105).
    Color(ColorIndex),
    /// 105.2: its number of colors is within [lo, hi]: colorless (0, 0, 105.2c), monocolored
    /// (1, 1, 105.2a), multicolored (2, 5, 105.2b).
    ColorCount(u8, u8),
    /// A card drawn this turn (turn history, ir-v2 §7.7; Sylvan Library, S8).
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

/// An expression (ir-v2 §7). Typing is checked by the compiler.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Expr {
    /// A predicate as a value: only as a keyword's argument (`Pred::Param` reads it).
    PredLit(Box<Pred>),
    /// 903.3e: these players' commanders, wherever they are.
    CommandersOf(Box<Expr>),
    /// 903.8: how many times these players have cast their commanders from the command zone,
    /// or (objects) these commanders have been (702.124d: each counted on its own).
    CommanderCasts(Box<Expr>),
    /// A cost as a value: only as a keyword's argument (`CostPart::Given` reads it).
    CostLit(Box<Cost>),
    Int(i64),
    Bool(bool),
    /// The object the ability belongs to (ir-v2 §7.1).
    This,
    /// The ability's controller.
    You,
    Var(Bind),
    /// All players still in the game, APNAP order.
    Players,
    /// 101.4: every player in turn order starting with this one ("starting with you, each player …").
    PlayersFrom(Box<Expr>),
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
    /// 115.1: one of these players or objects ("target opponent or planeswalker").
    PlayersAmongOr {
        players: Box<Expr>,
        objects: Box<Expr>,
    },
    PlayersOrObjects {
        players: bool,
        objects: Box<Expr>,
    },
    /// The top `n` cards of a player's library, top first.
    TopOfLibrary(Box<Expr>, Box<Expr>),
    /// 119.8: whether a player's life total can change (no "can't change" rule applies).
    LifeCanChange(Box<Expr>),
    /// 119.7, 119.8, 701.12c: whether a player's life total can become N: the gain or loss it
    /// takes isn't forbidden ("can't gain life", "your life total can't change").
    LifeCanBecome(Box<Expr>, Box<Expr>),
    /// The bottom N cards of a player's library.
    BottomOfLibrary(Box<Expr>, Box<Expr>),
    Count(Box<Expr>),
    Power(Box<Expr>),
    Toughness(Box<Expr>),
    ManaValue(Box<Expr>),
    Life(Box<Expr>),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    /// Integer division, rounded down.
    Div(Box<Expr>, Box<Expr>),
    /// 601.2d: the share of the divided amount announced for this target.
    Share {
        shares: Bind,
        target: Box<Expr>,
    },
    Compare(Cmp, Box<Expr>, Box<Expr>),
    Exists(Box<Expr>),
    And(Vec<Expr>),
    Or(Vec<Expr>),
    Not(Box<Expr>),
    /// Union of object sets (ir-v2 §6.1 `collect`).
    Union(Vec<Expr>),
    /// Inside a rule's `affect`: the object or player being affected (ir-v2 §7.1).
    It,
    /// 107.3: the value of X of `this` spell (0 elsewhere).
    X,
    /// 102.1: the player whose turn it is.
    ActivePlayer,
    /// It is `you`'s turn ("during your turn").
    YourTurn,
    /// 702.131c: the player has the city's blessing.
    HasCityBlessing(Box<Expr>),
    /// 702.33c-d: how many times `this` spell, or the spell `this` permanent was, was kicked.
    TimesKicked,
    /// 608.2: how many times the resolving ability has resolved this turn, this resolution
    /// included (the ability of this object: a new object's ability counts from none, 400.7).
    TimesResolvedThisTurn,
    /// 103.4: the player's starting life total.
    StartingLife(Box<Expr>),
    /// 122.1: how many counters of the object's kind number `.1` there are (the kinds in alphabetical order).
    CountersOfKind(Box<Expr>, Box<Expr>),
    /// 702.44a, 105.2: the number of colors of mana spent to cast the spell, or the spell the permanent was.
    ColorsSpent(Box<Expr>),
    /// 701.34a, 614.1a: how many times the player takes a keyword action they would take once
    /// (`Mod::RepeatAction`).
    ActionTimes(Box<Expr>, alloc::string::String),
    /// 508.1b: the players this player attacked with a creature this combat.
    AttackedThisCombat(Box<Expr>),
    /// 118.9, 601.2h: the objects the alternative cost the spell was cast with was paid with (the creature
    /// returned, the cards exiled), as they were then; for the permanent the spell became too.
    PaidWith(Box<Expr>),
    /// 701.38a, d: how many votes the player casts in a vote: one plus the additional votes they get
    /// (`Mod::ExtraVote`); with `true`, the additional votes they may cast.
    VotesCast(Box<Expr>, bool),
    /// 701.38: the number of votes (`Stmt::RecordVote`) for this choice (an option's number, an object or a
    /// player; any, if none), cast by this player (any, if none).
    VotesFor {
        votes: Box<Expr>,
        choice: Option<Box<Expr>>,
        by: Option<Box<Expr>>,
    },
    /// 701.38: the objects or players with the most votes, or tied for the most.
    MostVoted(Box<Expr>),
    /// 702.174a: the opponent chosen as this named optional cost was paid, for the spell or the permanent
    /// it became (no player if it wasn't).
    CostOpponent(Box<Expr>, alloc::string::String),
    /// 702.157a: how many times this named optional cost was paid for the spell, or the spell the
    /// permanent was.
    TimesPaid(Box<Expr>, alloc::string::String),
    /// 607.2: the objects this object remembers (`remember` of objects, as it entered), as they
    /// last existed: what it devoured (702.82b).
    RememberedObjects(Box<Expr>),
    /// 726: the player is the monarch.
    IsMonarch(Box<Expr>),
    /// 732.1: the game has the night designation (`true`) or the day designation (`false`).
    IsDayNight(bool),
    /// 702.33d: `this` spell was kicked, or `this` permanent was a kicked spell (702.33e: the
    /// abilities linked to its kicker read the spell it was).
    Kicked,
    /// A mana cost literal as a value.
    Mana(crate::ManaCost),
    /// 202.1: an object's mana cost (None if it has none).
    ManaCostOf(Box<Expr>),
    /// 701.23: the players among these who can search libraries (none can under `CantSearch`).
    CanSearch(Box<Expr>),
    /// The current step is STEP (500.1).
    During(StepName),
    /// How many events this turn matched the pattern (turn history: "creatures that died this
    /// turn", "cards drawn this turn", "another land entered this turn").
    ThisTurn(Box<EventPattern>),
    /// The sum of the expression over this turn's events that matched the pattern, with the
    /// pattern's bindings, each object read as the event found it (608.2i): "the total mana value
    /// of other spells you've cast this turn".
    ThisTurnTotal(Box<EventPattern>, Box<Expr>),
    /// How many events matching the pattern happened during the previous turn (Werewolves).
    LastTurn(Box<EventPattern>),
    /// How many events matching the pattern happened this game ("you've cast another spell named
    /// Approach of the Second Sun this game").
    ThisGame(Box<EventPattern>),
    /// 506.2: the defending player: the player an attacking `this` attacks (or whose planeswalker
    /// it attacks); otherwise the only defending player (two players, attack left or right).
    DefendingPlayer,
    /// 506.2, 802.2: every defending player this combat, in turn order. With several, a card
    /// whose "defending player" isn't fixed by an attacking creature has its controller choose
    /// one (802.2a): `(choose-player p (defending-players))`.
    DefendingPlayers,
    /// 506.2: the player an attacking creature attacks (or who controls what it attacks).
    DefendingPlayerOf(Box<Expr>),
    /// 508.1b: what an attacking creature attacks: a player or a planeswalker.
    AttackTarget(Box<Expr>),
    /// 701.20 ("reveal cards until …"): the cards of a player's library from the top down to and
    /// including the first one matching the predicate (all of them if none matches).
    LibraryUntil(Box<Expr>, Pred),
    /// The cards of a player's library from the top down to the one that brings their total
    /// mana value to the number or greater (all of them if it never does).
    LibraryUntilTotal(Box<Expr>, Box<Expr>),
    /// At least as much mana as the player could have now: the pool plus one activation of each
    /// mana ability they can activate (106.4, 605). A bound for "you may pay {X}" (107.3):
    /// an X they can't pay is simply not paid.
    ManaPotential(Box<Expr>),
    /// Turn history: whether any of these players was dealt damage this turn (bloodthirst, 702.54a).
    DealtDamageThisTurn(Box<Expr>),
    /// Turn history: the total life these players gained (`true`) or lost (`false`) this turn,
    /// the sum of the events' amounts (119.3; damage to a player is life loss, 120.3a).
    LifeThisTurn(Box<Expr>, bool),
    /// 113.1b-c: the abilities on the stack, topmost first: any (0), activated (1) or triggered (2),
    /// those matching the predicate.
    /// `(objects stack …)` holds spells only (they are cards or copies; 112.1).
    StackAbilities(u8, Box<Pred>),
    /// The first players without the second ("each other opponent", "each opponent other than
    /// that player"), in the first set's order.
    PlayersExcept(Box<Expr>, Box<Expr>),
    /// The set (objects or players) if the condition holds, else none.
    When(Box<Expr>, Box<Expr>),
    /// 700.8: the number of creatures in these players' party (each player's counted on its
    /// own, summed): up to one each of Cleric, Rogue, Warrior and Wizard, a creature of several
    /// of those types filling one place, the largest such party.
    PartySize(Box<Expr>),
    /// 700.5: a player's devotion to a color or pair of colors (bit i: color i, W U B R G): the
    /// mana symbols of those colors among the mana costs of permanents they control, a hybrid
    /// symbol counted once.
    Devotion(Box<Expr>, u8),
    /// 205.2a: the number of different card types among these objects (delirium, 702…).
    CardTypesAmong(Box<Expr>),
    /// 201.2b: the number of different names among these objects (a face-down or token object
    /// without a name doesn't count).
    NamesAmong(Box<Expr>),
    /// The number of kinds of counters on an object (122.1).
    CounterKinds(Box<Expr>),
    /// 114: the players' emblems with this name.
    Emblems(Box<Expr>, alloc::string::String),
    /// 701.37c: the value the object's named designation was given with (0: it hasn't it).
    DesignationValue(Box<Expr>, alloc::string::String),
    /// A mana cost N times over (cumulative upkeep: "[cost] for each age counter", 702.24a).
    ManaTimes(Box<Expr>, Box<Expr>),
    /// 105.1: the number of different colors among these objects ("for each color among
    /// permanents you control").
    ColorsAmong(Box<Expr>),
    /// The value `this` remembers from an as-enters choice (614.12a).
    Chosen,
    /// The number of counters of a kind on an object (122).
    Counters(Box<Expr>, alloc::string::String),
    /// The object `this` (an Aura or Equipment) is attached to (303.4, 301.5).
    Enchanted,
    /// 303.4: the player `this` (an Aura) is attached to.
    EnchantedPlayer,
    /// 702.95b: the creature an object is paired with (none if it's unpaired).
    PairedWith(Box<Expr>),
    /// 702.99b-c: the creature a card is encoded on (none once the card has left exile or the
    /// creature the battlefield).
    EncodedOn(Box<Expr>),
    /// 702.171c: the creatures that saddled this permanent this turn.
    Saddlers(Box<Expr>),
    /// 709.5c: the number of unlocked doors among these Rooms.
    UnlockedDoors(Box<Expr>),
    /// 702.40a: the number of other spells cast before this spell this turn (fixed by when it
    /// was cast, not by spells cast since).
    CastBefore(Box<Expr>),
    /// 120.10: the excess damage most recently dealt to this permanent.
    ExcessDamage(Box<Expr>),
    /// 601.2h: the mana of this color (W U B R G C = 0..5; `None`: any) spent to cast this spell,
    /// or the spell the permanent was.
    /// The third: only mana whose source matched this, as it was then (106.3).
    ManaSpent(Box<Expr>, Option<u8>, Option<Pred>),
    /// 607: the objects `this` exiled with a linked ability.
    Linked,
    /// Some player of the set satisfies the condition (`some-player`), binding the player.
    SomePlayer {
        bind: Bind,
        over: Box<Expr>,
        cond: Box<Expr>,
    },
    /// The greatest value of an expression over a set of players or objects (`max-over`).
    MaxOver {
        bind: Bind,
        over: Box<Expr>,
        value: Box<Expr>,
    },
    /// The sum of an expression over a set of players or objects (`sum-over`).
    SumOver {
        bind: Bind,
        over: Box<Expr>,
        value: Box<Expr>,
    },
    /// 400.7: the new object an object became by its most recent zone change, if it is still
    /// that object.
    NewObject(Box<Expr>),
    /// The object still exists (400.7) and matches the predicate (`holds`).
    Holds(Box<Expr>, Pred),
    /// 608.2h: the object matches the predicate as it is now, or as it last existed if it has
    /// left ("if the sacrificed creature was legendary"; `was`).
    Was(Box<Expr>, Pred),
    /// 702.167c: the exiled cards used to craft this permanent: the cards in exile that were exiled to pay
    /// the cost of the craft ability that put it onto the battlefield.
    UsedToCraft(Box<Expr>),
}

/// Where a moved object goes in its new zone.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Place {
    Top,
    Bottom,
    /// 401: Nth from the top of a library (N >= 2); on the bottom if it has fewer than N - 1 cards.
    FromTop(u8),
}

/// Why a move happens, when the CR distinguishes it (v0.5 §5.3.1: keyword actions are lowered to
/// moves with their cause).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum MoveCause {
    Effect,
    /// 701.13
    Exile,
}

/// Mana an effect adds (106).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum ManaSpec {
    Exactly(ManaCost),
    /// One mana of any one of these colors (W U B R G as indices 0..5); chosen on resolution.
    OneOf(Vec<u8>),
    /// 903.4: one mana of any color in these players' commanders' color identity (none if they
    /// have no commander, 903.4f).
    Identity(Expr),
    /// 106.7: one mana of a type that one of these permanents could produce (`colors`: of a color).
    CouldProduce {
        of: Expr,
        colors: bool,
    },
    /// "Add one mana of any type that land produced" (Mana Flare, Roxanne): a type the
    /// permanent's latest tap for mana produced (106.1b, 605.4a: the mana ability has resolved).
    TappedFor(Expr),
    /// One mana of a color among these (chosen if several): a printed symbol (`{U}`, part of the
    /// card's color identity, 903.4) or a color index computed (0..5 W U B R G C: "mana of the
    /// chosen color", "of that color": no symbol is printed).
    Colors(Vec<Expr>),
    /// "One mana of any color among [objects]" / "of any of the exiled card's colors": a color one
    /// of these objects has (202.2, 105.2); none when they have no color (no mana is added).
    ColorsOf(Expr),
}

/// ir-v2 §6.3: core verbs, one event kind each.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Verb {
    Move {
        objs: Expr,
        to: ZoneName,
        place: Place,
        tapped: bool,
        under: Option<Expr>,
        cause: MoveCause,
        /// 508.4: onto the battlefield attacking (`:attacking`, with `:tapped`).
        attacking: bool,
        /// 508.4: attacking this player or planeswalker (`:attacks X`; implies `:attacking`).
        attacks: Option<Expr>,
        /// 712.11a: onto the battlefield transformed, back face up (`:transformed`; a card without
        /// a back face enters front face up).
        transformed: bool,
        /// 303.4f: an Aura put onto the battlefield attached to this object or player
        /// (`:attached-to X`): the effect says what it enchants, so its player doesn't choose.
        attached_to: Option<Expr>,
        /// 122.6: onto the battlefield with counters (`:with-counters KIND N`: persist, undying).
        with_counters: Option<(alloc::string::String, Expr)>,
        /// 406.3: into exile face down, in the same event (known to those who knew the card:
        /// foretell, 702.143a); 708.3: onto the battlefield face down.
        face_down: bool,
        /// 401.4: onto the top or bottom of a library, in an order not chosen yet: the owner of
        /// two or more of these cards arranges them (each library's owner, theirs).
        #[canon(added)]
        order: bool,
        /// 611.2e: what the effect says the permanent "is" or "has" (`:is (MOD…)`), from the moment
        /// it enters: one `Affect` of `It`, or nothing.
        #[canon(added)]
        is: Vec<crate::Rule>,
        /// 708.2: the characteristics the effect lists for a card it puts onto the battlefield face
        /// down (`:face-down :is (MOD…)`), its copiable values; `None`: a 2/2 creature (708.2a).
        #[canon(added)]
        down_as: Option<Box<CardDef>>,
    },
    /// 701.8; `regenerate: false` is "can't be regenerated" (701.19c).
    Destroy {
        objs: Expr,
        regenerate: bool,
    },
    /// 701.19a: the parts of regeneration besides the replacement itself.
    RemoveDamage(Expr),
    RemoveFromCombat(Expr),
    /// 111.1: create `count` tokens of this definition under a player's control.
    CreateTokens {
        def: Box<CardDef>,
        count: Expr,
        under: Expr,
        /// 110.5b: they enter tapped.
        tapped: bool,
        /// 508.4: they enter attacking.
        attacking: bool,
        /// 508.4: attacking this player or planeswalker (`:attacks X`; implies `:attacking`).
        attacks: Option<Expr>,
        /// 111.3: power and toughness given by the effect ("an X/X token where X is …"),
        /// evaluated as it creates them.
        pt: Option<(Expr, Expr)>,
    },
    /// 122.6, 111.1: `create` (a `CreateTokens`) with tokens that enter with `amount` counters of `kind`
    /// ("create … with N +1/+1 counters on it"; incubate, 701.53a). A variant of its own, so that other
    /// token verbs hash as before.
    CreateTokensWithCounters {
        create: Box<Verb>,
        kind: alloc::string::String,
        amount: Expr,
    },
    /// 114.1: a player gets an emblem with these abilities.
    CreateEmblem {
        def: Box<CardDef>,
        under: Expr,
    },
    /// 707.2, 111.10: create tokens that are copies of an object.
    CreateTokenCopy {
        of: Expr,
        count: Expr,
        under: Expr,
        /// 707.9: "except it's a 4/4 black Zombie" (no exceptions: empty).
        except: Vec<Mod>,
        /// 110.5b: they enter tapped.
        tapped: bool,
        /// 508.4: they enter attacking.
        attacking: bool,
        /// 508.4: attacking this player or planeswalker (`:attacks X`).
        attacks: Option<Expr>,
    },
    /// 122.1: put counters on objects.
    PutCounters {
        objs: Expr,
        kind: alloc::string::String,
        n: Expr,
        /// 122.6: who puts them (the controller when none).
        by: Option<Expr>,
    },
    /// 122.5: move counters from one object to another: all of every kind (`n: None`), or `n` of
    /// a named kind, or of the kind at `kind_index` among the source's kinds (sorted by name;
    /// chosen on resolution).
    MoveCounters {
        from: Expr,
        to: Expr,
        n: Option<Expr>,
        kind: Option<alloc::string::String>,
        kind_index: Option<Expr>,
    },
    /// 701.10e: double the number of counters of a kind (put that many more).
    DoubleCounters {
        objs: Expr,
        kind: alloc::string::String,
    },
    /// 701.34a: one additional counter of each kind each permanent or player already has (the
    /// action proliferate performs on what was chosen).
    AddCounterOfEachKind(Expr, Option<Expr>),
    /// 122.8: put as many counters of each kind as the first object had (as it last existed if it left) onto
    /// the second.
    PutCountersOf {
        of: Expr,
        onto: Expr,
    },
    /// 725.1: end the turn.
    EndTurn,
    /// 724.1: you control the player during their next turn.
    ControlNextTurn(Expr),
    /// 705: flip a coin; the result is whether the player won the flip.
    FlipCoin(Expr),
    /// 706.1: the player rolls an N-sided die; the result is the number rolled.
    RollDie(Expr, Expr),
    /// 500.8: phases added to the turn after the current phase, in this order; the result
    /// identifies the first combat phase among them.
    AddPhases(Vec<PhaseName>),
    /// 500.11: the player skips their next combat phase.
    SkipNextCombat(Expr),
    /// 701.20a: reveal objects to every player.
    Reveal(Expr),
    /// 701.20e ("look at"): the player sees the objects.
    LookAt {
        who: Expr,
        objs: Expr,
    },
    /// Play a card without paying its mana cost (601.2b alternative cost; 305.1 for a land).
    /// 601.3e: only as a spell that matches the predicate, if there is one.
    PlayFree(Expr, Option<Pred>),
    /// 608.2g: cast it now, paying this cost rather than its mana cost (madness, 702.35a).
    CastPaying(Expr, Cost, Option<Pred>),
    /// 707.12: create a copy of a card in exile under your control, to be cast.
    CopyCard(Expr),
    /// 707.10: put a copy of a spell on the stack under your control (it isn't cast).
    /// 707.10: copy a spell; `by` controls the copy (default: you).
    CopySpell {
        spell: Expr,
        by: Option<Expr>,
    },
    /// 115.7b: one target of a spell or ability becomes this object; `all`: every target that can
    /// be it.
    Retarget {
        spell: Expr,
        to: Expr,
        all: bool,
    },
    /// 702.26a: phase out (phased-out permanents are treated as though they don't exist).
    PhaseOut(Expr),
    /// 610.3: exile until `this` leaves the battlefield (a link; nothing happens if it already
    /// has).
    ExileUntil(Expr),
    Sacrifice(Expr),
    Discard(Expr),
    /// 701.6a: counter; `to`: "exile it instead of putting it into its owner's graveyard".
    Counter(Expr, Option<ZoneName>),
    /// 104.2b: a player wins the game (each other player loses).
    WinGame(Expr),
    /// 104.3e: the players lose the game.
    LoseGame(Expr),
    /// 702.131a: the player gets the city's blessing, for the rest of the game.
    GetCityBlessing(Expr),
    /// 726.1, 726.3: the player becomes the monarch (the current one ceases to be).
    BecomeMonarch(Expr),
    /// 732.1: it becomes night (`true`) or day (`false`); nothing happens if it already is.
    BecomeDayNight(bool),
    /// 500.7: a player takes an extra turn after this one.
    ExtraTurn(Expr),
    /// 122.1: remove N counters of a kind from objects (as an effect).
    RemoveCounters {
        objs: Expr,
        kind: alloc::string::String,
        n: Expr,
    },
    Draw {
        who: Expr,
        n: Expr,
    },
    Damage {
        source: Expr,
        amount: Expr,
        to: Expr,
        /// 615.12: "the damage can't be prevented".
        unpreventable: bool,
    },
    /// 701.3d: unattach: they stay on the battlefield, attached to nothing.
    Unattach(Expr),
    /// 406.3, 708: turn cards face down (those who know them still do) or face up.
    /// 701.27: turn a double-faced permanent's other face up.
    Transform(Expr),
    /// 701.40a manifest, 701.58a cloak (`cloak`: with ward {2}): turn each card face down and put
    /// it onto the battlefield under your control, a 2/2 face-down creature.
    PutFaceDown {
        objs: Expr,
        cloak: bool,
    },
    TurnFace {
        objs: Expr,
        down: bool,
    },
    /// 701.3: attach this (an Equipment) to an object.
    Attach {
        what: Expr,
        to: Expr,
    },
    /// 702.99a-b: exile a card (a spell represented by one: not a copy) encoded on a creature on the
    /// battlefield.
    Encode {
        card: Expr,
        on: Expr,
    },
    /// 607: exile, linked to this object's other abilities (`(linked)`), with no automatic return.
    /// `face_down`: exiled face down (406.3), known only to those who knew the card.
    ExileLinked {
        objs: Expr,
        face_down: bool,
    },
    GainLife {
        who: Expr,
        n: Expr,
    },
    LoseLife {
        who: Expr,
        n: Expr,
    },
    Shuffle(Expr),
    AddMana {
        who: Expr,
        mana: ManaSpec,
        /// "Add {G} for each …": the mana is added this many times.
        times: Option<Expr>,
        /// 106.6: "Spend this mana only to cast [PRED] spells or activate abilities of [PRED]":
        /// tested on the spell, or on the source of the ability.
        only: Option<Pred>,
        /// 106.6: "… and that spell can't be countered", "if that mana is spent on [PRED], that
        /// spell can't be countered": a spell matching it this mana is spent on gets the
        /// modifications, for as long as it's that object.
        rider: Option<(Pred, Vec<Mod>)>,
        /// "Until end of turn, you don't lose this mana as steps and phases end" (an exception to
        /// 106.4, 500.5).
        #[canon(added)]
        until: Option<ManaLasts>,
        /// 106.6, 603.7a: "When that mana is spent to cast [PRED] spell, …": a triggered ability created with
        /// the mana, which triggers as it is spent on a spell matching the predicate; the program's bindings
        /// are this one's, with the spell in the bind.
        #[canon(added)]
        when_spent: Option<alloc::boxed::Box<WhenSpent>>,
    },
    Tap(Expr),
    Untap(Expr),
    /// 723.3a: the permanents become prepared (only one with a prepare spell, not already
    /// prepared).
    Prepare(Expr),
    /// 723.3b: they become unprepared.
    Unprepare(Expr),
    /// 702.171a: the permanents become saddled until end of turn; 702.171c: the creatures that
    /// saddled them (tapped to pay the cost), when given.
    BecomeSaddled(Expr, Option<Expr>),
    /// 614.1c, 614.12a: in an "as it enters" program, the permanent enters tapped.
    EnterTapped,
    /// 614.1c, 122.6: in an "as it enters" program, the permanent enters with this many more
    /// counters of the kind (devour, 702.82a).
    EnterWithCounters(alloc::string::String, Expr),
    /// 702.170a, 702.170c: the exiled cards become plotted (this turn).
    Plot(Expr),
    /// 702.185a: the exiled cards become warped (this turn): cast from exile after it.
    Warp(Expr),
    /// 701.37b, 701.54b: the permanents get the named designation, with a value, or lose it
    /// (`None`).
    Designate(Expr, alloc::string::String, Option<Expr>),
    /// 702.143a, 702.143d: the exiled cards become foretold (this turn).
    Foretell(Expr),
    /// 702.95a, 702.95c: pair two creatures (soulbond), if both are still unpaired creatures on
    /// the battlefield under the ability's controller's control.
    Pair(Expr, Expr),
    /// 709.5e: unlock this half (0 left, 1 right) of these Rooms (the unlock special action).
    UnlockDoor(Expr, u8),
    /// 701.22d, 701.25d: the player performed this keyword action (raised by the prelude's
    /// definitions of the action, for "whenever you scry"-style triggers).
    /// The player, the action, the object that performed it (connive), if any, and the other
    /// object the action involved (the creature an exploit sacrificed, 702.110b), if any.
    KeywordAction(Expr, alloc::string::String, Option<Expr>, #[canon(added)] Option<Expr>),
    /// 702.167a, c: a craft ability's effect: return the card (the permanent its cost exiled) to the
    /// battlefield transformed under its owner's control; the materials its cost exiled, those still in
    /// exile, become the exiled cards used to craft the permanent it becomes.
    CraftReturn(Expr, Vec<Expr>),
}

/// How many objects a choice takes.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Count {
    /// Exactly n, or all of them if fewer exist (609.3).
    Exactly(Expr),
    /// Up to n.
    UpTo(Expr),
}

/// ir-v2 §6.1
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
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
        /// The order of the choices matters ("in any order", 401.4): even when every object
        /// must be chosen, the player chooses them one by one.
        ordered: bool,
        /// Where the ordered objects go, when the next statement moves them onto a library (each
        /// placed after the previous one: the last chosen ends outermost). For presentation.
        onto: Option<Place>,
        /// "Any number of … with total mana value (power) N or less".
        total: Option<(TotalOf, Expr)>,
        /// What the next statement does with the chosen objects ("discard two cards"), for the
        /// question's words; `None`: something else.
        purpose: Option<Purpose>,
        /// 601.2c, 201.2b: relations every two of the chosen objects have ("with different names").
        #[canon(added)]
        among: Vec<Among>,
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
    /// 603.2h: the resolving triggered ability's "do this" was done (its `may` accepted): it won't
    /// trigger again this turn. Placed by the compiler for `:do-once-each-turn`.
    DidOnce,
    /// 101.4: decisions in order, events in one batch at the end.
    Together(Vec<Stmt>),
    /// Pay a cost during resolution; result: whether it was paid.
    Pay {
        cost: Cost,
        by: Expr,
        optional: bool,
    },
    /// A choice of a value from a domain (a color, a card name), bound as a number.
    ChooseValue {
        bind: Bind,
        domain: ValueDomain,
        by: Expr,
        /// For card names: only cards whose types match (201.4a, "a nonland card name").
        of: Option<Pred>,
    },
    /// `this` remembers a value (an as-enters choice, 614.12a).
    Remember(Expr),
    /// 603.7: create a delayed triggered ability (it uses this program's bindings).
    Delayed {
        pattern: EventPattern,
        once: bool,
        this_turn: bool,
        /// `:next-turn`: only during the next turn ("at the beginning of the next turn's upkeep",
        /// 603.7): it doesn't wait for a later one, and it ends with that turn.
        next_turn: bool,
        program: alloc::sync::Arc<Program>,
    },
    /// 603.12: a reflexive triggered ability ("when you do"): it triggers as it is created, with
    /// this program's bindings; its targets are chosen as it is put on the stack.
    Reflexive {
        program: alloc::sync::Arc<Program>,
    },
    /// A player chooses a number from 0 to `max`.
    ChooseNumber {
        bind: Bind,
        by: Expr,
        max: Expr,
        /// How many of an object's kind of counters number `.1` (as `counters-of-kind` counts them) the number
        /// is: shown with the choice.
        counters: Option<Box<(Expr, Expr)>>,
        /// What each number stands for, in order ("a +1/+1 counter", "two charge counters"): shown as
        /// the choice's options instead of numbers; `max` is one less than their count. Empty: a number.
        options: alloc::vec::Vec<alloc::string::String>,
    },
    /// 701.9b and "at random": `count` objects chosen at random among a set.
    ChooseRandom {
        bind: Bind,
        from: Expr,
        count: Expr,
    },
    /// 702.85b: the actions `player` may take "as you cascade" (`Rule::AsYouCascade` of the
    /// effects they control), each with the exiled cards, one after another.
    CascadeActions {
        player: Expr,
        exiled: Expr,
    },
    /// Choose a player at random.
    ChooseRandomPlayer {
        bind: Bind,
        from: Expr,
    },
    /// Choose one player from a set.
    ChoosePlayer {
        bind: Bind,
        from: Expr,
        by: Expr,
    },
    /// 701.38a: the voter's vote for `choice` (an option's number, an object or a player) is added to the
    /// votes bound at `into` (nothing when nothing was chosen), and made known unless the vote is `secret`.
    /// Placed by the compiler for `vote`.
    RecordVote {
        into: Bind,
        voter: Expr,
        choice: Expr,
        secret: bool,
    },
    /// 701.38a: the votes of a secret vote bound at this binding are revealed, all at once.
    RevealVotes(Bind),
    /// 115.7, 707.10c: a player may choose new targets for a spell (any legal target, the current
    /// one included), slot by slot: `by`, or the effect's controller ("you", 115.7d), whoever
    /// controls the spell (Deflecting Swat on an opponent's spell).
    ChooseNewTargets {
        spell: Expr,
        by: Option<Expr>,
    },
    /// Create a recorded continuous effect (611.2); sets fixed when it begins (611.2c).
    Effect {
        duration: Duration,
        rules: Vec<Rule>,
    },
    Verb(Verb),
}

/// One component of a cost (ir-v2 §10).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum CostPart {
    /// {T} (107.5)
    Tap,
    /// 701.43a: exert the source ("{T}, Exert this creature:"): it doesn't untap during its
    /// controller's next untap step.
    Exert,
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
    /// Return permanents to their owner's hand as a cost (ninjutsu: "return an unblocked attacker
    /// you control to hand", 702.49a).
    ReturnToHand {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    /// "Exile X cards from your graveyard" (Harvest Pyre): X is announced as the spell is
    /// cast (601.2b); the part becomes `ExileFrom` with that count when the cost is fixed.
    ExileX {
        bind: Bind,
        from: Expr,
    },
    PayLife(u32),
    /// 107.14: pay N {E}: remove that many energy counters from the paying player; payable only
    /// if they have that many (118.3).
    PayEnergy(Expr),
    /// 119.4: pay an amount of life given by an expression ("pay X life", "life equal to its
    /// mana value"), read as the cost is paid. A literal amount is `PayLife`.
    PayLifeExpr(Expr),
    /// 107.4f: one Phyrexian mana symbol of a color (0..5) still owed: one mana of that color
    /// or 2 life. Not written by cards: a payment makes one per symbol of its mana cost.
    Phyrexian(u8),
    /// 606.4: put (+) or remove (−) loyalty counters on this permanent.
    Loyalty(i32),
    /// 118.3: remove counters of a kind from this permanent.
    RemoveCounters {
        kind: alloc::string::String,
        n: u32,
    },
    /// 118.3: remove N counters, each of the payer's choice, from among permanents of the set (all from the
    /// same one with `one`).
    RemoveFrom {
        from: alloc::boxed::Box<Expr>,
        n: alloc::boxed::Box<Expr>,
        one: bool,
    },
    /// 601.2b: one of these costs, the payer's choice, announced (activation costs only).
    OneOf(Vec<Cost>),
    /// 701.17a: mill N cards (as a cost).
    Mill(u32),
    /// Tap untapped permanents (not {T}: summoning sickness doesn't matter, 302.6).
    TapUntapped {
        bind: Bind,
        from: Expr,
        count: u32,
    },
    /// 702.122a: tap any number of untapped permanents from the set with total power at least
    /// `power` (crew). Not {T}: summoning sickness doesn't matter (302.6).
    TapPower {
        bind: Bind,
        from: Expr,
        power: Expr,
    },
    /// Generic mana chosen during resolution ({X} paid by a resolving ability).
    GenericMana(Expr),
    /// A mana cost given by an expression ("its mana cost", a keyword's cost parameter),
    /// fixed when the total cost is (601.2f).
    Mana(Expr),
    /// A whole cost given by an expression (`Expr::CostLit`, a keyword's cost parameter: "ward—pay
    /// 3 life", 702.21a). The only part of its cost; written from its payer's point of view
    /// (`you` is the player paying). Paid during resolution only (the capability gate refuses it
    /// elsewhere).
    Given(Expr),
    /// 606.4, 107.3: remove X loyalty counters from this permanent ("−X"), X announced as the ability is
    /// activated (602.2b).
    LoyaltyMinusX,
    /// 701.67a, b: "waterbend {N}": its N generic mana is in the cost's mana; this part says how many of
    /// them the payer may pay by tapping an untapped artifact or creature they control instead (`Int`,
    /// or `X` until the announced X is known). Paying a cost with it is waterbending (701.67c).
    Waterbend(Expr),
    /// 701.68a: "blight N" as a cost: put N -1/-1 counters on a creature of `from` (the payer's creatures),
    /// chosen as it's paid (`bind`: the blighted creature, 701.68c); none to choose, it can't be paid
    /// (701.68b). Paying it is blighting (701.68d).
    Blight {
        bind: Bind,
        from: Expr,
        n: u32,
    },
    /// 701.59a: "collect evidence N": exile any number of cards from the payer's graveyard with total mana
    /// value N or greater, chosen as it's paid; unable to, the payer can't choose to (701.59b). Paying it is
    /// collecting evidence (the keyword action `collect-evidence`).
    CollectEvidence(Expr),
    /// 701.4a: "behold a [quality]": reveal a card of `from` from the payer's hand or choose a permanent of
    /// `from` they control (`from` is both), judged as it's chosen (701.4b); `exile`: "and exile it".
    Behold {
        from: Expr,
        exile: bool,
    },
    /// 702.167a: the materials of a craft ability: exile from `from` (permanents the payer controls and/or
    /// cards in their graveyard) at least `min` and at most `max` objects, chosen as it's paid.
    Materials {
        bind: Bind,
        from: Expr,
        min: u32,
        max: u32,
    },
}

#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Canon)]
pub struct Cost {
    pub mana: Option<ManaCost>,
    pub parts: Vec<CostPart>,
}

/// A target (115): one object or player from `from`.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Canon)]
pub struct Target {
    pub bind: Bind,
    pub from: Expr,
    /// 601.2c: how many targets the slot takes (1..=1 for a single target; then `bind` is the
    /// target, else the set of them).
    pub min: u32,
    pub max: u32,
    /// 601.2d: an amount divided among the targets (each gets at least 1), announced, or
    /// divided evenly (rounded down); bound to `shares`.
    pub divide: Option<Expr>,
    pub evenly: bool,
    pub shares: Option<Bind>,
    /// "another target" (115.3): what these earlier slots chose can't be chosen here.
    pub other_than: Vec<Bind>,
    /// 700.2, 601.2c: a target of one mode only (1-based); chosen only if that mode is.
    pub mode: Option<u32>,
    /// 601.2c: a number of targets computed as they are chosen ("up to X target creatures";
    /// `exact`: "X target creatures"). The slot is then a multi-target one (`max` 255, `min` 0:
    /// with X = 0 it has no targets, 115.1).
    pub count: Option<(Expr, bool)>,
    /// 601.2c: "for each player, up to one target … that player controls (or owns)": no two
    /// targets with the same controller (1) or owner (2); "controlled by different players" (3);
    /// 0: no such rule.
    pub one_each: u8,
    /// 608.2b: with `one_each`, the binding of each target's player as it was targeted (in the
    /// targets' order). On resolution a target of 1 or 2 is illegal if it isn't that player's now;
    /// of 3, if its controller changed and it now shares one with another target (the owner's
    /// decision, 2026-11-30: the one that changed; the CR doesn't say).
    pub whose: Option<Bind>,
    /// "Any number of target … with total mana value N or less": the targets' total stays at
    /// most N.
    pub total: Option<(TotalOf, Expr)>,
    /// 601.2c, 201.2b: relations every two of the slot's targets have ("from a single graveyard",
    /// "with different mana values"); rechecked on resolution (608.2b).
    #[canon(added)]
    pub among: Vec<Among>,
}

/// A relation among the objects of one choice or target slot, judged for every two of them as each
/// is chosen (601.2c): one may be chosen only if it has it with each chosen before it.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Among {
    /// The expression, read on each object (`it`), differs for any two ("with different mana
    /// values", "with different powers").
    Distinct(Expr),
    /// The expression, read on each object (`it`), is the same for all ("from a single graveyard"
    /// reads the owner; "with equal toughness").
    Same(Expr),
    /// 201.2b: "with different names": each has a name, and no two have a name in common.
    DifferentNames,
}

/// What is done with objects chosen (the statement after a `choose`), for the question's words.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Purpose {
    Discard,
    Sacrifice,
    Destroy,
    Exile,
    /// Put into this zone.
    PutInto(ZoneName),
    Tap,
    Untap,
    Reveal,
}

/// What a total of chosen objects adds up ("with total mana value 6 or less", "with total power 4
/// or less"; 107.1b: a negative power counts as it is).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum TotalOf {
    ManaValue,
    Power,
}

// The derived text without `count` when it is unset, so `tcg ir` prints other cards as before (it was
// what abilities were hashed through until 2026-12-02; hashes now use `derive(Canon)`).
impl core::fmt::Debug for Target {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut d = f.debug_struct("Target");
        d.field("bind", &self.bind)
            .field("from", &self.from)
            .field("min", &self.min)
            .field("max", &self.max)
            .field("divide", &self.divide)
            .field("evenly", &self.evenly)
            .field("shares", &self.shares)
            .field("other_than", &self.other_than)
            .field("mode", &self.mode);
        if let Some(c) = &self.count {
            d.field("count", c);
        }
        if self.one_each != 0 {
            d.field("one_each", &self.one_each);
        }
        if let Some(w) = &self.whose {
            d.field("whose", w);
        }
        if !self.among.is_empty() {
            d.field("among", &self.among);
        }
        d.finish()
    }
}

impl Ability {
    /// The ability itself, also when hidden (granted by `GrantOwn`).
    pub fn unhidden(&self) -> &Ability {
        match self {
            Ability::Hidden(a) => a.unhidden(),
            a => a,
        }
    }
}

/// Domains of `choose-value` (v0.5 §5.10).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum ValueDomain {
    /// W U B R G = 0..5 (105.1).
    Color,
    /// A card id of the database: its name (201.4).
    CardName,
    /// 205.3m: a creature type (an index into the creature types of the database's cards).
    CreatureType,
    /// 110.4: a permanent type (an index into [`PERMANENT_TYPES`]).
    PermanentType,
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

/// 106.6, 603.7a: the triggered ability `add-mana … :when-spent` creates with its mana: it triggers as that mana
/// is spent to cast a spell matching `spells`, with that spell in `spell` (a binding of `program`, whose
/// other bindings are the creating program's).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub struct WhenSpent {
    pub spells: Pred,
    pub spell: Bind,
    pub program: alloc::sync::Arc<Program>,
}

/// What is chosen as the ability is put on the stack (ir-v2 §5.1).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Canon)]
pub struct Header {
    pub targets: Vec<Target>,
    pub additional_cost: Option<Cost>,
    /// 601.2f: extra generic mana computed from the choices ("{1} more for each target beyond
    /// the first").
    pub extra_generic: Option<Expr>,
    /// 700.2: the number of modes; the chosen one (1-based) is bound to `mode`.
    pub modes: u32,
    pub mode: Option<Bind>,
    /// 700.2d "choose one or more" ("one or both"): `mode` is then the set of chosen modes as a
    /// bitmask (bit i: mode i + 1), from 1 to 2^modes − 1.
    pub modes_any: bool,
    /// "Spend only [color] mana on X": X is paid as pips of this color.
    pub x_color: Option<u8>,
    /// 700.2: "choose one; if COND, you may choose both / any number instead": with `modes_any`,
    /// the set may have more than one mode only if this holds as the modes are chosen.
    pub modes_any_if: Option<Expr>,
    /// 700.2: "choose two" (and so on): with `modes_any`, exactly this many modes.
    pub modes_count: Option<u8>,
    /// 702.96a: the text of the spell cast for this named alternative cost (overload).
    pub via: Option<alloc::string::String>,
    /// 603.4, 603.7: a delayed triggered ability's intervening "if": it triggers only if this
    /// holds when its event happens, and does nothing if it doesn't as it resolves.
    pub cond: Option<Expr>,
    /// 702.42a: entwine: one mode (`modes_any`, a single bit) or all of them, paying the spell's
    /// optional cost named "entwine".
    pub entwine: bool,
    /// 700.2: "choose up to N" (and "choose any number", N the number of modes): with
    /// `modes_any`, at most N modes; a triggered ability may choose none, and is then removed
    /// from the stack (700.2b).
    pub modes_up_to: Option<u8>,
    /// 700.2d: "you may choose the same mode more than once": each written mode is a run of copies, as many
    /// as it can be chosen, each with its own targets; this is the written mode (1-based) of each copy, and
    /// a copy is chosen only with the one before it. Empty when no mode repeats.
    #[canon(added)]
    pub mode_of: Vec<u8>,
    /// 700.2i: the pawprints of each mode (each copy), and the most the chosen ones may total.
    #[canon(added)]
    pub pawprints: Vec<u8>,
    #[canon(added)]
    pub pawprint_total: Option<u8>,
    /// 700.2h, 702.172a: the additional cost of each mode (each copy), paid for those chosen (spree).
    #[canon(added)]
    pub mode_costs: Vec<Option<Cost>>,
    /// 700.2: "choose one that hasn't been chosen [this turn]": a mode this object's ability chose before
    /// (`Some(true)`: this turn) can't be chosen; with none left, the ability is removed from the stack.
    #[canon(added)]
    pub unchosen: Option<bool>,
    /// 700.2: "choose one; if COND, choose both / all instead": with `modes_any`, every mode when this holds as
    /// the modes are chosen (an optional cost it names is announced before them, 601.2b), else one.
    #[canon(added)]
    pub modes_all_if: Option<Expr>,
}

// The derived text without `modes_any_if` when it is unset, so `tcg ir` prints other cards as before
// (it was what abilities were hashed through until 2026-12-02; hashes now use `derive(Canon)`).
impl core::fmt::Debug for Header {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut d = f.debug_struct("Header");
        d.field("targets", &self.targets)
            .field("additional_cost", &self.additional_cost)
            .field("extra_generic", &self.extra_generic)
            .field("modes", &self.modes)
            .field("mode", &self.mode)
            .field("modes_any", &self.modes_any)
            .field("x_color", &self.x_color);
        if let Some(e) = &self.modes_any_if {
            d.field("modes_any_if", e);
        }
        if let Some(n) = &self.modes_count {
            d.field("modes_count", n);
        }
        if let Some(v) = &self.via {
            d.field("via", v);
        }
        if let Some(c) = &self.cond {
            d.field("cond", c);
        }
        if self.entwine {
            d.field("entwine", &self.entwine);
        }
        if let Some(n) = &self.modes_up_to {
            d.field("modes_up_to", n);
        }
        if !self.mode_of.is_empty() {
            d.field("mode_of", &self.mode_of);
        }
        if !self.pawprints.is_empty() {
            d.field("pawprints", &self.pawprints).field("pawprint_total", &self.pawprint_total);
        }
        if !self.mode_costs.is_empty() {
            d.field("mode_costs", &self.mode_costs);
        }
        if let Some(u) = &self.unchosen {
            d.field("unchosen", u);
        }
        if let Some(e) = &self.modes_all_if {
            d.field("modes_all_if", e);
        }
        d.finish()
    }
}

/// A compiled program: the header, the body, and the kind of each binding slot.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Canon)]
pub struct Program {
    pub header: Header,
    pub body: Vec<Stmt>,
    pub binds: Vec<BindKind>,
}

/// Activation options (ir-v2 §5.2).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Canon)]
pub struct ActivationOpts {
    /// Activate only as a sorcery (602.5d).
    pub sorcery: bool,
    /// "Activate only during your turn."
    pub your_turn: bool,
    /// 606: a loyalty ability (sorcery timing, one per permanent per turn).
    pub loyalty: bool,
    /// "Activate only once each turn."
    pub once_each_turn: bool,
    /// The zone the ability functions from (113.6); `None`: the battlefield.
    pub zone: Option<ZoneName>,
    /// 602.1b: "Activate only if COND" (checked when activating; `this` is the source).
    pub cond: Option<Expr>,
    /// 116: a special action (plot, 702.170b): taken like an activation (its cost paid), its
    /// effect happens immediately, without the stack.
    pub special: bool,
    /// 702.62a, 702.62c: "if you could begin to cast this card by putting it onto the stack":
    /// only when its timing allows casting it and no rule forbids casting it (suspend).
    pub castable: bool,
    /// 702.193a: a power-up ability: activated only once (by this object), its cost reduced by the
    /// permanent's mana cost if it entered this turn.
    pub power_up: bool,
    /// 702.177a: an exhaust ability: activated only once (by this object, 602.5b; a new object may again,
    /// 400.7), and "an exhaust ability" to what asks (702.177b).
    pub exhaust: bool,
}

/// The derived text, with `power_up` and `exhaust` only when set, so `tcg ir` prints other abilities as
/// before they existed (it was what programs were hashed through until 2026-12-02; hashes now use
/// `derive(Canon)`).
impl core::fmt::Debug for ActivationOpts {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut d = f.debug_struct("ActivationOpts");
        d.field("sorcery", &self.sorcery)
            .field("your_turn", &self.your_turn)
            .field("loyalty", &self.loyalty)
            .field("once_each_turn", &self.once_each_turn)
            .field("zone", &self.zone)
            .field("cond", &self.cond)
            .field("special", &self.special)
            .field("castable", &self.castable);
        if self.power_up {
            d.field("power_up", &self.power_up);
        }
        if self.exhaust {
            d.field("exhaust", &self.exhaust);
        }
        d.finish()
    }
}

/// ir-v2 §5: K2 kinds.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Ability {
    Spell(Program),
    /// 103.6b: "You may reveal this card from your opening hand. If you do, …": offered once the
    /// mulligans are done; the program runs if the player reveals it (usually a delayed
    /// trigger: "at the beginning of the first upkeep").
    OpeningHand(Program),
    Activated {
        cost: Cost,
        opts: ActivationOpts,
        program: Program,
    },
    /// 604: rule templates instantiated while the ability functions.
    Static {
        opts: StaticOpts,
        rules: Vec<Rule>,
    },
    /// 118.8, 601.2f: "As an additional cost to cast this spell, …" on a permanent card (an
    /// instant or sorcery has it in its spell header).
    AdditionalCost(Cost),
    /// An ability the card doesn't have; only an effect of its own can grant it (`GrantOwn`, e.g.
    /// a copy exception, 707.9b).
    Hidden(Box<Ability>),
    /// 702.5, 303.4: "Enchant [quality]": what an Aura spell targets and can be attached to.
    Enchant(Pred),
    /// 702.5d, 303.4: "Enchant player" (the players it can enchant: all, or e.g. opponents).
    EnchantPlayer(Expr),
    /// 603: "when/whenever/at …": a pattern and a program put on the stack when it triggers.
    Triggered {
        pattern: Box<EventPattern>,
        opts: TriggerOpts,
        program: Program,
    },
    /// 702: identity only; behavior comes from the prelude's definition at instantiation
    /// (v0.5 §5.9), or from a kernel procedure for intrinsic keywords.
    /// A keyword ability, with its arguments (`(keyword flashback {2}{U})`).
    Keyword(alloc::string::String, Vec<Expr>),
}

// ---------------------------------------------------------------------------------------------
// K3: static abilities, keywords, rules (ir-v2 §5, §8, §11)

/// Which abilities a grant by query takes (113.3).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum AbilityKind {
    Activated,
    Triggered,
    Static,
    All,
}

/// Colors (105.1), W U B R G as indices 0..5.
pub type ColorIndex = u8;

/// A characteristic or legality modification (ir-v2 §8.2, §8.4). The layer is derived from the
/// variant (613.1), never authored.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Mod {
    /// Layer 1 (707.2): become a copy of an object's copiable values, with exceptions that are
    /// part of the copiable values (707.9b).
    CopyOf(Expr, Vec<Mod>),
    /// 707.9e, 707.9f: an additional effect of the copy effect in the same rule: it enters with
    /// this many more counters of a kind, if what it would be matches.
    CopyEntersWith(alloc::string::String, Expr, Option<Pred>),
    /// Layer 6: gain one of the effect source's card's own hidden abilities (by index).
    GrantOwn(u16),
    /// Layer 6: gain an ability of the effect source's card (an inline quoted ability the
    /// compiler hoisted), with its arguments (the values it captured).
    Grant {
        index: u16,
        args: Vec<Expr>,
    },
    /// 707.9b: a copy's exception "it has no mana cost" (embalm, eternalize): part of its
    /// copiable values; its mana value is then 0 (202.3a).
    NoManaCost,
    /// Layer 2
    Control(Expr),
    /// Layer 4 (205.1a): replaces card types (instant/sorcery kept).
    SetTypes(Vec<CardType>),
    /// 205.1a: these card types are removed ("isn't a creature"), with the subtypes correlated
    /// with them that no remaining card type shares.
    RemoveTypes(Vec<CardType>),
    AddTypes(Vec<CardType>),
    /// Layer 4 (205.4): it loses these supertypes ("except it isn't legendary", 707.9b).
    RemoveSupertypes(Vec<Supertype>),
    /// Layer 4 (205.4b): it has these supertypes in addition to its others.
    AddSupertypes(Vec<Supertype>),
    /// Layer 4 (205.3m): it is every creature type ("gains all creature types").
    AllCreatureTypes,
    /// Layer 4 (205.3m): it loses all creature types (other subtypes stay).
    NoCreatureTypes,
    /// Layer 4 (205.1a, 305.7): replaces the subtypes of the kinds given.
    SetSubtypes(Vec<alloc::string::String>),
    AddSubtypes(Vec<alloc::string::String>),
    /// Layer 5
    SetColors(Vec<ColorIndex>),
    AddColors(Vec<ColorIndex>),
    /// Layer 6
    AddAbility(Box<Ability>),
    LoseAbility(alloc::string::String),
    /// 113.11: "can't have" that keyword: lost, and no effect or keyword counter can add it, whatever its
    /// timestamp (applied once layer 6 is done).
    CantHave(alloc::string::String),
    /// Players: "[PRED] spells you cast have [keyword]" (601.2f, 702.51a): a card they would cast as a spell
    /// matching PRED is judged with it before it is cast (castability, its total cost, its optional costs).
    /// On the stack, the compiler adds an `AddAbility` to the spells themselves (a rule of its own).
    SpellsHave(Pred, Box<Ability>),
    LoseAllAbilities,
    /// Layer 7a (604.3): a characteristic-defining ability setting power and toughness.
    CdaPt(Expr, Expr),
    /// Layer 4: add a creature type given as a value (a chosen type).
    AddSubtypeValue(Expr),
    /// Layer 7b: base power and toughness; `It`-relative expressions allowed (Opalescence).
    SetBasePt(Expr, Expr),
    /// Layer 7c
    ModifyPt(Expr, Expr),
    /// Layer 7d
    SwitchPt,
    /// Layer 7b: sets base toughness only (701.12g: an exchange with a life total).
    SetBaseToughness(Expr),
    /// Layer 7b: sets base power only (208.4, 613.4b).
    SetBasePower(Expr),
    /// Legality (ir-v2 §8.4), read by procedures, not layered.
    CantAttack,
    /// 702.3b: defender ("can't attack"), which an effect may let it ignore.
    CantAttackDefender,
    /// 508.1c: "can't attack unless [condition on the defending player]": the creature can attack
    /// a player (or a planeswalker that player controls) only when `cond` holds with `bind` set to
    /// that player.
    CantAttackUnless {
        bind: Bind,
        cond: Expr,
    },
    /// "You may have this creature assign its combat damage as though it weren't blocked": its
    /// controller may assign it as an unblocked creature does (510.1b instead of 510.1c).
    AssignAsThoughUnblocked,
    /// 701.43d, 508.1g: "You may exert this creature as it attacks": an optional cost to attack,
    /// chosen as it is declared an attacker.
    MayExertAsAttacks,
    /// 508.1h: attacking `player` (or a planeswalker they control) costs `cost` for this creature
    /// ("creatures can't attack you unless their controller pays … for each"). `player_only`: attacking that
    /// player, not a planeswalker they control ("creatures can't attack you unless …").
    AttackTax {
        player: Expr,
        cost: Cost,
        #[canon(added)]
        player_only: bool,
    },
    /// 502.3: "untap … during each other player's untap step": it untaps in other players' untap
    /// steps too, with their permanents.
    UntapsDuringOthersUntapSteps,
    /// "You may play that card [for as long as it remains exiled]": the effect's controller may
    /// play this object from the zone it's in (601.3, 305.1); a new object (400.7) has no such
    /// permission, so it lasts as long as the card stays there.
    MayPlay,
    /// As `MayPlay`, for lands only (305.1): the card, or a modal double-faced card's land face.
    MayPlayLand,
    /// "You may play that card without paying its mana cost": `MayPlay`, but a spell cast this way
    /// costs {0} rather than its mana cost (118.9), as whichever face it is cast.
    MayPlayFree,
    /// "Can attack as though it didn't have defender" (702.3b).
    AttacksDespiteDefender,
    /// 122.1: can't have counters put on it (or a player can't get them); only of this kind
    /// when given ("-1/-1 counters", "poison counters").
    CantHaveCounters(Option<alloc::string::String>),
    /// 601.3b: the player may cast spells matching this as though they had flash.
    FlashFor(Pred),
    /// "Spend only mana produced by [permanents matching this] to cast this spell" (106.3; 109.2:
    /// a description like "creatures" means permanents on the battlefield).
    SpendOnlyFrom(Pred),
    /// 609.4b: mana may be spent as though it were mana of any color (or of any type) to pay for
    /// what matches: a spell being cast, or an ability of a source.
    SpendManaAs {
        any_type: bool,
        what: Pred,
    },
    CantBlock,
    /// 509.1a: can block this many additional creatures each combat (instances add up).
    /// 509.1a: can block this many additional creatures (an expression: "for each Equipment
    /// attached to it").
    BlockAdditional(Expr),
    /// 702.164: a toxic ability's N; a creature's total toxic value is their sum (702.164b).
    Toxic(Expr),
    /// Can be blocked only by creatures matching (flying: `(or (has flying) (has reach))`).
    BlockRestriction(Pred),
    /// Players: can't cast spells matching.
    CantCast(Pred),
    /// Players: can't cast more than `more_than` spells matching each turn (101.2, 601.3): not once
    /// they have cast that many this turn, each judged as it was cast (608.2i).
    CantCastMore {
        pred: Pred,
        more_than: u32,
    },
    /// Objects or players: can't activate abilities (`non_mana`: mana abilities excepted).
    CantActivate {
        non_mana: bool,
    },
    /// 509.1b, 702.111b: can't be blocked except by this many or more creatures (menace: 2).
    MinBlockers(u32),
    /// 509.1c: all creatures able to block it do so (Lure).
    MustBeBlockedByAll,
    /// 509.1c: it must be blocked if able (by at least one creature).
    MustBeBlocked,
    /// 508.1d: attacks this object (a planeswalker) or player if able.
    /// 508.1d: attacks if able; `None`: any player or planeswalker ("attacks each combat").
    MustAttack(Option<Expr>),
    /// 701.15b: goaded by these players: it attacks each combat if able, and attacks a player
    /// other than them if able.
    Goaded(Expr),
    /// 508.1d: "attack each combat if able and attack a player other than you if able" without
    /// being goaded (Kardur): the same requirements as a goad by those players.
    MustAttackOtherThan(Expr),
    /// 509.1c: blocks this attacker if able.
    MustBlock(Expr),
    /// 613.1f, grant by query: has the abilities of these kinds that these objects have
    /// (Necrotic Ooze, Experiment Kraj, Mairsil), each with its arguments.
    AbilitiesOf {
        from: Expr,
        kind: AbilityKind,
    },
    /// Players: may cast spells matching from the top of their library (and it's revealed).
    PlayFromTop(Pred),
    /// 601.3: a card may be cast from this zone by its owner; with `cost`, only for that
    /// alternative cost (118.9; flashback couples the two); `exile`: the spell, cast this
    /// way, is exiled instead of going anywhere else (a rider on its cast record, 702.34a).
    MayCast {
        from: ZoneName,
        cost: Option<Cost>,
        exile: bool,
        /// "You may cast a creature spell from your graveyard this turn": one spell; the effect
        /// granting it ends as one is cast with it.
        once: bool,
        /// 118.8, 601.2f: what casting it this way costs in addition (retrace, jump-start).
        #[canon(added)]
        additional: Option<Cost>,
        /// 601.3: "once each turn" (or "once during each of your turns", with the static's condition): used
        /// by one spell each turn, for its source.
        #[canon(added)]
        each_turn: bool,
        /// 601.3e: "you may cast [PRED] spells from …": each way of casting a card of the set (a face, face
        /// down) is allowed when the spell it would become matches (`it` the card judged so).
        #[canon(added)]
        as_spell: Option<Pred>,
        /// 712.8a: cast "transformed": a double-faced card, back face up from the stack on (disturb, 702.146a).
        #[canon(added)]
        transformed: bool,
    },
    /// `MayCast` with a name for its cost (`:as escape`), recorded like a named alternative cost
    /// (118.9: "if it escaped").
    MayCastNamed {
        from: ZoneName,
        cost: Option<Cost>,
        exile: bool,
        label: alloc::string::String,
        /// As `MayCast`'s.
        #[canon(added)]
        additional: Option<Cost>,
        #[canon(added)]
        each_turn: bool,
        #[canon(added)]
        transformed: bool,
    },
    /// 601.2b, 601.2f: an optional additional cost of this spell (buyback, 702.27a), asked as
    /// it is cast; paid, its name is recorded on the spell (`(cast-via NAME)`).
    OptionalCost {
        cost: Cost,
        label: alloc::string::String,
        /// 702.174a: paying it is choosing an opponent too.
        opponent: bool,
        /// 702.157a: it may be paid any number of times; `TimesPaid` reads how many.
        #[canon(added)]
        repeatable: bool,
    },
    /// 118.9: players may pay this rather than the mana cost of spells matching they cast.
    AltCost {
        spells: Pred,
        cost: Cost,
        /// 601.3, 118.9: "once each turn, you may pay … rather than …": for one spell each turn, for its source.
        #[canon(added)]
        each_turn: bool,
    },
    /// 118.9 with a name (`:as evoke`): which alternative cost was paid is recorded on the spell
    /// and on the permanent it becomes ("if its evoke cost was paid", 702.74a).
    AltCostNamed {
        spells: Pred,
        cost: Cost,
        label: alloc::string::String,
        #[canon(added)]
        each_turn: bool,
        /// 702.190a: only during this step of the player's own turn, and then any time they could cast
        /// an instant.
        #[canon(added)]
        during: Option<StepName>,
    },
    /// 701.38d Players: while voting, they get N additional votes, cast at the same time as their vote; with
    /// `optional`, they may cast them ("you may vote an additional time").
    ExtraVote {
        n: u32,
        optional: bool,
    },
    /// Players: they don't lose unspent mana (of this color) as steps and phases end (an exception to
    /// 106.4, 500.5).
    KeepMana(Option<ColorIndex>),
    /// Players (402.2)
    NoMaxHandSize,
    /// Players (402.2, 613.11): the maximum hand size becomes N (`false`), or changes by N
    /// (`true`); applied in timestamp order.
    MaxHandSize(Expr, bool),
    /// 702.131b: players: they get the city's blessing any time they control ten or more permanents.
    Ascends,
    /// 401.5: players: they may look at the top card of their library any time.
    LookAtTop,
    /// 401.5: players: they play with the top card of their library revealed.
    RevealTop,
    /// 305.1, 401.5: players: they may play lands from the top of their library.
    LandsFromTop,
    /// 601.3: players: they may cast spells matching from the top of their library (which isn't revealed),
    /// at this additional cost, if any (118.8); once each turn, with the bool (601.3).
    CastFromTop(Pred, #[canon(added)] Option<Cost>, #[canon(added)] bool),
    /// Players: can't search libraries (701.23; Leonin Arbiter).
    CantSearch,
    /// 702.11: hexproof: can't be the target of spells or abilities opponents control.
    Hexproof,
    /// 702.11d: hexproof from what matches: can't be the target of spells matching opponents control,
    /// or of abilities they control from sources matching. Players too.
    HexproofFrom(Pred),
    /// 702.12: indestructible.
    Indestructible,
    /// 509.1b: can't be blocked.
    Unblockable,
    /// 702.14: landwalk: can't be blocked while the defending player controls a land of this
    /// subtype.
    Landwalk(alloc::string::String),
    /// 509.1b: this creature can block only creatures matching.
    CanBlockOnly(Pred),
    /// 702.16: protection from objects matching (damage prevented; can't be blocked, targeted,
    /// enchanted or equipped by them).
    Protection(Pred),
    /// 701.19c: can't be regenerated.
    CantBeRegenerated,
    /// 101.2: this spell can't be countered.
    CantBeCountered,
    /// 101.2: can't be countered by spells or abilities matching.
    CantBeCounteredBy(Pred),
    /// 115, 101.2: can't be the target of spells or abilities matching.
    CantBeTargetedBy(Pred),
    /// Players (305.2): may play this many additional lands each turn.
    ExtraLandDrops(u32),
    /// 614.1a: a player who would take this keyword action takes it this many times instead.
    RepeatAction(alloc::string::String, u32),
    /// Players: life total can't change (life gain and loss are forbidden, 119.7, 119.8).
    LifeCantChange,
    /// Players (119.7): can't gain life.
    CantGainLife,
    /// 615.12: "Damage can't be prevented" (a rule of the game while it applies; written as an
    /// effect on players). `combat`: combat damage only; `source`: damage from a source matching it
    /// only ("combat damage that would be dealt by creatures you control").
    DamageCantBePrevented {
        combat: bool,
        source: Option<Pred>,
    },
    /// Players (118.3, 101.2): can't pay life to cast spells or activate abilities (a cost with
    /// life in it can't be paid; Phyrexian mana is paid with mana).
    CantPayLifeForCosts,
    /// Players (118.3, 101.2): can't sacrifice permanents matching this to cast spells or
    /// activate abilities.
    CantSacrificeForCosts(Pred),
    /// Players (702.16j): protection from everything: can't be targeted; damage is prevented.
    ProtectionFromEverything,
    /// 509.1c: blocks if able: one requirement, obeyed by blocking any attacker.
    MustBlockAny,
    /// 510.1a: assigns combat damage equal to its toughness rather than its power.
    DamageByToughness,
    /// Players (614.10, 500.11): they skip this step of each of their turns.
    SkipStep(StepName),
    /// Players (305.1, 101.2): can't play lands matching.
    CantPlayLands(Pred),
}

/// The event kinds a pattern can name (v0.5 §5.3.1). K4: the replaceable kinds so far.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum EventKind {
    Draw,
    Move,
    Damage,
    LifeGain,
    LifeLoss,
    LoseGame,
    WinGame,
    /// 500–514: a step begins (triggers only).
    StepBegan,
    /// 508.1: a creature is declared as an attacker (triggers only).
    AttackerDeclared,
    /// 509.1: a creature is declared as a blocker (triggers only).
    BlockerDeclared,
    /// 509.3d: the same declaration seen from the attacker: it became blocked by this creature.
    BlockedBy,
    /// 509.3c: an attacking creature became blocked (once, however many creatures block it).
    AttackerBlocked,
    /// 509.1h: an attacking creature had no blockers declared ("attacks and isn't blocked").
    AttackerUnblocked,
    /// 509.3a: a creature blocks (once each combat, however many creatures it blocks).
    Blocks,
    /// 603.8: a state trigger (no event: its condition is checked).
    State,
    /// A player lost control of a permanent (its control changed away from them; 603.10d).
    ControlLost,
    /// 701.3: became unattached from a permanent (unattached, attached elsewhere, or left the
    /// battlefield while attached); the permanent binds as the source.
    Unattached,
    /// 601.2i: a spell becomes cast (triggers only).
    Cast,
    /// 707.10: a copy of a spell is put on the stack (not cast; triggers only).
    SpellCopied,
    /// 602.2b, 601.2i: an ability that uses the stack becomes activated (triggers only; not a mana
    /// ability, 605.3a). `action` "loyalty": only loyalty abilities (606.3).
    Activated,
    Untap,
    Tap,
    AddMana,
    /// 708.8, 702.37e: a face-down permanent was turned face up (triggers only).
    TurnedFaceUp,
    /// 702.170a: a card became plotted ("when this card becomes plotted"; triggers only).
    Plotted,
    /// 709.5h: a door of a Room was unlocked ("when you unlock this door": the ability's own
    /// half; triggers only).
    DoorUnlocked,
    /// 701.22d, 701.25d: a player performed a keyword action ("whenever you scry", "surveil";
    /// `action` names it; triggers only).
    KeywordAction,
    /// 613.1b, v0.5 §5.3.5: a projected control change (triggers only).
    ControlChanged,
    PutCounters,
    /// 122.1: counters put on a player (energy, poison; `counter` names the kind).
    PutPlayerCounters,
    /// 122.1: counters removed from an object (`counter` names the kind; triggers only).
    RemoveCounters,
    CreateTokens,
    /// 115: an object becomes the target of a spell or ability (`source`: the spell or ability).
    BecomesTarget,
    /// 732.1a: day becomes night or night becomes day (not the first change from neither); `action`
    /// "day" or "night": only to that one (triggers only).
    DayNight,
}

/// A phase an effect adds to a turn (500.8).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum PhaseName {
    Combat,
    Main,
}

/// Steps (500.1), for `step-begins` patterns.
/// How long added mana isn't lost as steps and phases end.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum ManaLasts {
    EndOfTurn,
    /// 702.189a, 500.5a: until the combat phase ends.
    EndOfCombat,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum StepName {
    Untap,
    Upkeep,
    Draw,
    PrecombatMain,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndOfCombat,
    PostcombatMain,
    End,
    Cleanup,
}

/// Options of a triggered ability (ir-v2 §9; v0.5 §5.6).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Canon)]
pub struct TriggerOpts {
    /// "Whenever one or more …": once per batch with a match (`PerBatch`).
    pub per_batch: bool,
    /// "This ability triggers only once each turn."
    pub once_each_turn: bool,
    /// 603.2h: "Do this only once each turn": it triggers only if its source's controller hasn't
    /// taken the indicated action (its `may`, accepted: `Stmt::DidOnce`) this turn.
    pub do_once: bool,
    /// 603.4: intervening "if": checked when it would trigger and as it resolves.
    pub cond: Option<Expr>,
    /// 113.6: the zone it functions from (`None`: the battlefield).
    pub zone: Option<ZoneName>,
    /// 715.2: a chapter ability with this chapter number. It triggers when lore counters put
    /// on its source in one batch take their number from below N to at least N (715.2b),
    /// judged at trigger time only: the condition is about the event, not rechecked as it
    /// resolves. 715.4 and 715.3c read it.
    pub chapter: Option<u32>,
    /// `(one-or-more PATTERN :each-player)`: once per batch for each player the pattern binds
    /// ("one or more creatures deal combat damage to a player": once for each player dealt
    /// damage, 603.2c), not once per batch ("your opponents are dealt combat damage").
    pub each_player: bool,
    /// `:nth N` ("whenever you cast your second spell each turn", "draw your second card each
    /// turn"): only for the Nth matching event of the turn.
    pub nth: Option<u32>,
    /// `(one-or-more PATTERN :count N)`: N is bound to the number of the batch's events the
    /// pattern matches (for `:each-player`, those of the bound player): "whenever you attack
    /// with three or more creatures", "… attack, draw that many cards" (603.2c, 508.3c).
    pub count: Option<Bind>,
    /// `(one-or-more PATTERN :each-object)`: once per batch for each object the pattern binds.
    pub each_object: bool,
    /// `(one-or-more PATTERN :total N)`: N is bound to the amounts of the batch's matching events
    /// together (for `:each-player` and `:each-object`, those of the bound player or object).
    pub total: Option<Bind>,
    /// `(one-or-more PATTERN :objects NAME)`: NAME is bound to the objects the pattern binds in the
    /// batch's matching events, each once ("put them onto the battlefield", 603.2c).
    #[canon(added)]
    pub objects: Option<Bind>,
    /// `(one-or-more PATTERN :players NAME)`: NAME is bound to the players the pattern binds in the
    /// batch's matching events, each once ("for each opponent dealt damage", 603.2c).
    #[canon(added)]
    pub players: Option<Bind>,
    /// 603.11: the static ability linked to a triggered one ("reveal this card as you draw it. When
    /// you reveal it this way, …", 702.94a): the program runs as the event happens, without the
    /// stack; its `reflexive` is the linked triggered ability.
    #[canon(added)]
    pub as_it_happens: bool,
}

// The derived text without `chapter` when it is unset, so `tcg ir` prints other cards as before (it
// was what abilities were hashed through until 2026-12-02; hashes now use `derive(Canon)`).
impl core::fmt::Debug for TriggerOpts {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut d = f.debug_struct("TriggerOpts");
        d.field("per_batch", &self.per_batch)
            .field("once_each_turn", &self.once_each_turn)
            .field("cond", &self.cond)
            .field("zone", &self.zone);
        if let Some(n) = &self.chapter {
            d.field("chapter", n);
        }
        if self.each_player {
            d.field("each_player", &true);
        }
        if let Some(n) = &self.nth {
            d.field("nth", n);
        }
        if let Some(b) = &self.count {
            d.field("count", b);
        }
        if self.each_object {
            d.field("each_object", &true);
        }
        if self.do_once {
            d.field("do_once", &true);
        }
        if let Some(b) = &self.total {
            d.field("total", b);
        }
        if let Some(b) = &self.objects {
            d.field("objects", b);
        }
        if let Some(b) = &self.players {
            d.field("players", b);
        }
        if self.as_it_happens {
            d.field("as_it_happens", &true);
        }
        d.finish()
    }
}

/// What a trigger modifier does (603.2d, S1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum TriggerAction {
    /// Matching events don't cause abilities to trigger.
    Suppress,
    /// The ability triggers this many additional times.
    Additional(u32),
}

/// The cause a `Move` pattern requires (keyword actions lowered to moves, v0.5 §5.3.1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum PatCause {
    /// 508.3b: an attack on a player's planeswalkers counts as attacking that player too ("attacks
    /// you or a planeswalker you control"); on `attacks` patterns with a defender.
    OrPlaneswalkers,
    /// 506.5, 702.83b: the creature attacks alone, the only one declared as an attacker; on
    /// `attacks` patterns (`:alone`).
    Alone,
    /// 701.9a: discarded, by an effect, to pay a cost (cycling included) or for hand size (514.1).
    Discard,
    /// 701.9a: discarded because an effect says so, not to pay a cost nor for hand size; on
    /// `discarded` patterns (`:effect`).
    DiscardByEffect,
    /// 702.29c: discarded to pay a cycling cost (`cycles`).
    Cycle,
    /// 701.8a: destroyed, whether or not it can be regenerated.
    Destroy,
    /// 701.19c: a destruction that can be regenerated, what a regeneration effect replaces; on
    /// `destroyed` patterns (`:regeneration`).
    Regenerable,
    /// 502.3: untapping during the untap step.
    UntapStep,
    /// 106.12: tapping a permanent for mana (the tap cost of a mana ability, and its mana).
    TapForMana,
    /// 701.21a: sacrificed (as a cost or by an effect).
    Sacrifice,
    /// 608.2n: a spell put into a zone as the last step of its resolution ("as it resolves"),
    /// not countered or moved by an effect; on `moves` patterns (`:resolves`).
    Resolve,
    /// "When the last [kind] counter is removed": the removal left none of that kind on the
    /// object (702.62a); on `counters-removed` patterns (`:last`).
    LastCounter,
    /// 504.1: a draw that isn't the first card the player draws in their own draw step; on `draws`
    /// patterns (`:except-first-in-draw-step`).
    NotFirstInDrawStep,
    /// 122.1c: destroyed as the result of an effect, not by a state-based action (704.5g, 704.5h). No card
    /// writes it: it is of the kernel's rule for shield counters.
    DestroyByEffect,
}

/// An event pattern (ir-v2 §9): a kind, the participants it binds and what they must match.
/// Unset parts match anything.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub struct EventPattern {
    pub kind: EventKind,
    /// The object: the one moving; a damaged permanent.
    pub object: Option<Bind>,
    pub object_pred: Option<Pred>,
    /// The player: drawing, gaining or losing life, losing or winning; a damaged player.
    pub player: Option<Bind>,
    pub players: Option<Expr>,
    /// The source of damage.
    pub source: Option<Bind>,
    pub source_pred: Option<Pred>,
    pub amount: Option<Bind>,
    pub from: Option<ZoneName>,
    pub to: Option<ZoneName>,
    pub cause: Option<PatCause>,
    pub step: Option<StepName>,
    /// `StepBegan`: only in this added phase (500.8).
    pub phase: Option<alloc::boxed::Box<Expr>>,
    /// Damage: only combat damage (510.2).
    pub combat: bool,
    /// Damage: only noncombat damage (120.2b: any damage not dealt as combat damage).
    pub noncombat: bool,
    /// `KeywordAction`: which action ("scry", "surveil", …).
    pub action: Option<alloc::string::String>,
    /// The kind of counters (`PutCounters`).
    pub counter: Option<alloc::string::String>,
    /// 603.8: a state trigger's condition.
    pub state: Option<Expr>,
    /// `PutCounters`, `PutPlayerCounters`: who puts them (122.6).
    pub by: Option<alloc::boxed::Box<Expr>>,
    /// `:when COND`: a condition judged as the event happens, with the pattern's names bound, and
    /// never again (unlike a trigger's intervening "if", 603.4). Triggers only.
    #[canon(added)]
    pub when: Option<alloc::boxed::Box<Expr>>,
    /// `:from (or Z…)`, `:from (not Z…)`: the zone it came from is one of these, or none of them
    /// (`from` is then `None`). On `casts`, a hand is the caster's own (601.2a).
    #[canon(added)]
    pub from_set: Option<alloc::boxed::Box<ZoneSet>>,
    /// `:to (or Z…)`, `:to (not Z…)` on a zone change: the zone it went to (`to` is then `None`).
    /// "Leaves the battlefield without dying" is `:from battlefield :to (not graveyard)` (700.4).
    #[canon(added)]
    pub to_set: Option<alloc::boxed::Box<ZoneSet>>,
    /// `KeywordAction`: `:action (or A B …)`, the actions after the first (`action`), any of which
    /// matches ("whenever you scry or surveil").
    #[canon(added)]
    pub or_actions: Vec<alloc::string::String>,
    /// `PutCounters` (`:each-counter`): the event counts once for each counter put (603.2c:
    /// "whenever a +1/+1 counter is put on"), a trigger triggering that many times.
    #[canon(added)]
    pub each_counter: bool,
}

/// A set of zones an event pattern's `:from` or `:to` names.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum ZoneSet {
    AnyOf(Vec<ZoneName>),
    NoneOf(Vec<ZoneName>),
}

impl EventPattern {
    pub fn new(kind: EventKind) -> EventPattern {
        EventPattern {
            kind,
            object: None,
            object_pred: None,
            player: None,
            players: None,
            source: None,
            source_pred: None,
            amount: None,
            from: None,
            to: None,
            cause: None,
            step: None,
            phase: None,
            counter: None,
            combat: false,
            noncombat: false,
            action: None,
            state: None,
            by: None,
            when: None,
            from_set: None,
            to_set: None,
            or_actions: Vec::new(),
            each_counter: false,
        }
    }
}

/// A rewrite of one field of the matched event (614.1).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Change {
    /// A `Move` goes to this zone instead.
    To(ZoneName, Place),
    /// A permanent enters tapped (614.1c).
    Tapped,
    /// Damage, life gained or lost, mana, counters, tokens: the new amount.
    Amount(Expr),
    /// Damage is dealt to this player instead (redirection, 614.1).
    DamageToPlayer(Expr),
    /// 614.1c, 122.6: the permanent enters with counters (a companion `PutCounters` in the same
    /// batch, S5).
    WithCounters(alloc::string::String, Expr),
    /// 508.4: the permanent enters attacking, what its controller chooses (a companion `JoinCombat`
    /// in the same batch); not tapped by this.
    Attacking,
    /// 508.4: the permanent enters attacking this player, planeswalker or battle, which the effect
    /// specifies; 508.4a: if it can't be attacked then, the permanent enters but isn't attacking.
    Attacks(Expr),
    /// 723.3a: the permanent enters prepared (a companion `Prepare` in the same batch).
    Prepared,
    /// 614.1a: "those tokens plus N TOKEN are created instead": a companion `CreateTokens` of that
    /// definition under the same controller, part of the modified event (614.5: the replacements
    /// already applied to it don't apply to these; the others may).
    PlusTokens(Expr, alloc::boxed::Box<CardDef>),
}

/// What a replacement or prevention effect does (614, 615).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum ReplaceAction {
    Modify(Vec<Change>),
    /// 614.1a: the event doesn't happen; this program runs instead.
    Instead(alloc::sync::Arc<Program>),
    /// 615.1: prevent the damage (all of it, or up to the amount).
    Prevent(Option<Expr>),
    /// 615.5: prevent it, then an additional effect immediately afterward.
    /// The bind: `prevented`, the damage prevented this way (0 if it can't be prevented, 615.12).
    PreventThen(Option<Expr>, alloc::sync::Arc<Program>, Bind),
    /// 614.12a: "as ~ enters": the program runs (choices are made) before it enters; the event
    /// then happens, and what `this` remembers or is affected by carries to the new object.
    AsEnters(alloc::sync::Arc<Program>),
}

/// A rule template (ir-v2 §8; v0.5 §5.5.1).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Rule {
    /// Apply each mod to every object or player in the set (`It` names each one).
    Affect { set: Expr, mods: Vec<Mod> },
    /// 601.2f: spells matching cost {N} more (positive) or less (negative); the generic part
    /// can't go below {0}.
    CostChange { spells: Pred, generic: Expr },
    /// 601.2f: spells matching cost an additional cost to cast, paid with the rest of the total
    /// cost by the spell's caster ("cost an additional 3 life to cast").
    CostAdd { spells: Pred, cost: Cost },
    /// 702.85b: an action its controller may take "as you cascade", with the cards that
    /// cascade exiled bound to `exiled`: run after the last card is exiled, before the cast.
    AsYouCascade { exiled: Bind, program: alloc::sync::Arc<Program> },
    /// 602.2b, 601.2f: activated abilities (mana abilities too) of sources matching cost {N}
    /// more or less; the generic part can't go below {0}, and with `min_one` the mana in the
    /// cost can't go below one mana ("can't reduce … to less than one mana"). `kind`: only the abilities
    /// of that keyword ("equip abilities you activate", 702.6a; ninjutsu; cycling and typecycling, 702.29).
    /// `targeting`: only an activation with a target matching it ("that target enchanted creature").
    AbilityCostChange {
        sources: Pred,
        generic: Expr,
        min_one: bool,
        #[canon(added)]
        kind: Option<alloc::string::String>,
        #[canon(added)]
        targeting: Option<Pred>,
    },
    /// 101.2: matching events can't happen.
    Forbid(EventPattern),
    /// 614, 615 (ir-v2 §8.3). `cond` must hold when the event would happen; with `optional`, that
    /// player chooses whether to apply it ("you may"). `binds`: the environment the pattern and
    /// the action need.
    Replace { pattern: EventPattern, cond: Option<Expr>, optional: Option<Expr>, action: ReplaceAction, binds: u16 },
    /// 603.2d (S1): modify how events matching the pattern make the abilities of `sources`
    /// (`None`: any) trigger.
    /// `pattern` `None`: whatever makes them trigger.
    TriggerMod { pattern: Option<EventPattern>, sources: Option<Expr>, action: TriggerAction },
}

/// Where and when a static ability functions (113.6, 611.3).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default, Canon)]
pub struct StaticOpts {
    /// `None`: the battlefield for permanents, the stack for spells (113.6).
    pub zone: Option<ZoneName>,
    /// 611.3: "as long as …", "during your turn": the rules exist only while this holds.
    pub cond: Option<Expr>,
    /// 116.2d: a player may pay this to ignore the ability's effect (on them) until end of turn.
    pub ignore: Option<Cost>,
    /// 113.6b: it functions in every zone ("would be put into a graveyard from anywhere").
    pub anywhere: bool,
}

/// Durations of recorded effects (ir-v2 §8.6). K3: end of turn and forever.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Duration {
    EndOfTurn,
    Forever,
    /// 615.7, 615.8, 701.19a: used up when it applies; with `this_turn`, also ends at cleanup.
    NextTime {
        this_turn: bool,
    },
    /// "Until your next turn": ends as the controller's next turn begins.
    UntilYourNextTurn,
    /// 611.2a "until the end of your next turn": applies now; marked started as the
    /// controller's next turn begins, and ends in that turn's cleanup step (514.2).
    ThroughYourNextTurn,
    /// 724.1-like delayed start: inactive until the player's next turn begins; ends with it.
    DuringNextTurnOf(Expr),
    /// "… doesn't untap during its controller's next untap step": ends when that player's next
    /// untap step is over.
    ThroughNextUntapOf(Expr),
    /// 611.2b "for as long as": one-way; watched from when the ability is put on the stack (S4);
    /// never resumes once it fails.
    While(Expr),
    /// "Until you lose control of it" (702.62a: "of the spell or the permanent it becomes"): ends
    /// the first time no object it affects exists under its controller's control. Its sets follow
    /// a spell onto the battlefield (400.7a).
    UntilControlLost,
    /// "Until your next end step": ends as the controller's next end step begins (513.1), not the one
    /// that is under way as it was created.
    UntilYourNextEndStep,
}
