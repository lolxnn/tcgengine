//! Rules of a static ability or an effect (arch: language.ir.families): what they do and how long they last.

use super::*;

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
/// A rule template (arch: language.ir.families, engine.chars.rules).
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
    /// 614, 615 (arch: language.ir.families). `cond` must hold when the event would happen; with `optional`, that
    /// player chooses whether to apply it ("you may"). `binds`: the environment the pattern and
    /// the action need.
    Replace { pattern: EventPattern, cond: Option<Expr>, optional: Option<Expr>, action: ReplaceAction, binds: u16 },
    /// 603.2d (S1): modify how events matching the pattern make the abilities of `sources`
    /// (`None`: any) trigger.
    /// `pattern` `None`: whatever makes them trigger.
    TriggerMod { pattern: Option<EventPattern>, sources: Option<Expr>, action: TriggerAction },
}
/// Durations of recorded effects (arch: language.ir.families).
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
