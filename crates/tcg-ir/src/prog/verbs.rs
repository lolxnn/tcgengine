//! Verbs (arch: language.ir.families): the statements that change the game.

use super::*;

/// Where a moved object goes in its new zone.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Place {
    Top,
    Bottom,
    /// 401: Nth from the top of a library (N >= 2); on the bottom if it has fewer than N - 1 cards.
    FromTop(u8),
}
/// Why a move happens, when the CR distinguishes it (arch: engine.events.kinds: keyword actions are lowered to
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
/// arch: language.ir.families: core verbs, one event kind each.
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
/// Steps (500.1), for `step-begins` patterns.
/// How long added mana isn't lost as steps and phases end.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum ManaLasts {
    EndOfTurn,
    /// 702.189a, 500.5a: until the combat phase ends.
    EndOfCombat,
}
