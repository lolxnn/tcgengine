//! Abilities (arch: language.ir.families): spell, activated, triggered, static and the rest, with their options.

use super::*;

impl Ability {
    /// The ability itself, also when hidden (granted by `GrantOwn`).
    pub fn unhidden(&self) -> &Ability {
        match self {
            Ability::Hidden(a) => a.unhidden(),
            a => a,
        }
    }
}

/// Activation options (arch: language.ir.families).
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

/// Ability kinds (arch: language.ir.families).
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
    /// (arch: language.prelude.keywords), or from a kernel procedure for intrinsic keywords.
    /// A keyword ability, with its arguments (`(keyword flashback {2}{U})`).
    Keyword(alloc::string::String, Vec<Expr>),
}
/// Which abilities a grant by query takes (113.3).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum AbilityKind {
    Activated,
    Triggered,
    Static,
    All,
}
/// Options of a triggered ability (arch: language.ir.families, engine.triggers.model).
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
