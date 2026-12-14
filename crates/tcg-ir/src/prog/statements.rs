//! Statements (arch: language.ir.program): programs, their headers and targets, and control flow.

use super::*;

/// How many objects a choice takes.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub enum Count {
    /// Exactly n, or all of them if fewer exist (609.3).
    Exactly(Expr),
    /// Up to n.
    UpTo(Expr),
}
/// arch: language.ir.program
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

/// 106.6, 603.7a: the triggered ability `add-mana … :when-spent` creates with its mana: it triggers as that mana
/// is spent to cast a spell matching `spells`, with that spell in `spell` (a binding of `program`, whose
/// other bindings are the creating program's).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Canon)]
pub struct WhenSpent {
    pub spells: Pred,
    pub spell: Bind,
    pub program: alloc::sync::Arc<Program>,
}
/// What is chosen as the ability is put on the stack (arch: language.ir.program).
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
