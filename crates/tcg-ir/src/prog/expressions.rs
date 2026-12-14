//! Expressions (arch: language.ir.families): values computed from the game.

use super::*;

/// An expression (arch: language.ir.families). Typing is checked by the compiler.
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
    /// The object the ability belongs to (arch: language.ir.families).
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
    /// Union of object sets (arch: language.ir.program `collect`).
    Union(Vec<Expr>),
    /// Inside a rule's `affect`: the object or player being affected (arch: language.ir.families).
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
/// What a total of chosen objects adds up ("with total mana value 6 or less", "with total power 4
/// or less"; 107.1b: a negative power counts as it is).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum TotalOf {
    ManaValue,
    Power,
}
/// Domains of `choose-value` (arch: engine.api.atomic).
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
