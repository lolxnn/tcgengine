//! Event patterns (arch: language.ir.families): what triggers and replacements match.

use super::*;

/// The event kinds a pattern can name (arch: engine.events.kinds).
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
    /// 613.1b, arch: engine.events.pipeline: a projected control change (triggers only).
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
/// The cause a `Move` pattern requires (keyword actions lowered to moves, arch: engine.events.kinds).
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
/// An event pattern (arch: language.ir.families): a kind, the participants it binds and what they must match.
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
