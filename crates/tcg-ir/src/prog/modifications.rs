//! Modifications (613): what an `affect` or an effect changes.

use super::*;

/// A characteristic or legality modification (arch: language.ir.layers). The layer is derived from the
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
    /// Legality (arch: language.ir.families), read by procedures, not layered.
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
