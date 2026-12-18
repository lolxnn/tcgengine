//! Events: the only way the game changes (arch: engine.events). Each kind has a CR-defined unit
//! (arch: engine.events.kinds). Proposed events are wrapped in an [`EventEnv`] and applied in batches by the
//! `Propose` frame.

use alloc::boxed::Box;
use alloc::vec::Vec;

use tcg_base::{Canon, Sink};

use crate::db::CardId;
use crate::ids::{BatchId, EventId, ObjectId, PlayerId, PlayerSet};
use crate::protocol::{Outcome, TargetChoice};
use crate::state::{Step, Zone};
use crate::value::Value;

mod damage;
mod modify;
mod propose;
mod replace;

pub(crate) use propose::*;

/// Where a moved object goes within its new zone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Position {
    Top,
    Bottom,
    /// 401: Nth from the top (N >= 2), or the bottom if the zone has fewer than N - 1 objects.
    FromTop(u8),
}

impl Position {
    /// Where an object put at `place` goes.
    pub fn of(place: tcg_ir::Place) -> Position {
        match place {
            tcg_ir::Place::Top => Position::Top,
            tcg_ir::Place::Bottom => Position::Bottom,
            tcg_ir::Place::FromTop(n) => Position::FromTop(n),
        }
    }
}

/// Why an event happens (arch: engine.events.envelope; S10). Keyword actions are moves with their cause
/// (arch: engine.events.kinds).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cause {
    /// A turn-based action or rules procedure.
    Procedure,
    /// A state-based action (704).
    Sba,
    /// Playing a land (116.2a).
    PlayLand,
    /// 103.5
    Mulligan,
    /// 514.1: discarding down to the maximum hand size (a discard, 701.9a).
    Cleanup,
    /// 601.2a, 602.2a
    Cast,
    /// Paying a cost (601.2h); costs aren't effects.
    Cost,
    /// 106.12: tapping a permanent for mana: the mana ability's {T} and the mana it adds.
    TapForMana,
    /// 605.1b: mana added by a triggered mana ability.
    TriggeredMana,
    /// A resolving spell or ability's effect.
    Effect,
    /// 701.6
    Counter,
    /// 701.8
    Destroy,
    /// 701.8 with "can't be regenerated" (701.19c).
    DestroyNoRegen,
    /// 701.21
    Sacrifice,
    /// 701.9: by an effect.
    Discard,
    /// 701.9, 601.2h: to pay a cost.
    DiscardCost,
    /// 702.29a, 702.29c: discarding a card to pay a cycling cost ("cycling" it); it is a discard
    /// too (701.9a), so discard patterns see it.
    Cycle,
    /// 701.13
    Exile,
    /// 608.2n, 608.3
    Resolve,
    /// 608.2b: every target illegal; the spell doesn't resolve.
    Fizzle,
    /// 704.5g, 704.5h: destroyed by a state-based action, for its damage: a destruction (701.8b; it can be
    /// regenerated), but not as the result of an effect (122.1c).
    DestroyForDamage,
}

impl Cause {
    /// 701.9a: a move that is a discard, whatever made it.
    pub fn is_discard(self) -> bool {
        matches!(self, Cause::Discard | Cause::DiscardCost | Cause::Cycle | Cause::Cleanup)
    }

    /// 701.8b: a move that is a destruction: an effect's, or a state-based action's.
    pub fn is_destruction(self) -> bool {
        matches!(self, Cause::Destroy | Cause::DestroyNoRegen | Cause::DestroyForDamage)
    }
}

/// Why a player lost (104.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LossReason {
    /// 104.3a
    Concession,
    /// 704.5a
    Life,
    /// 704.5b
    EmptyLibrary,
    /// 704.5c
    Poison,
    /// 104.3e: an effect says the player loses the game.
    Effect,
    /// 903.10a, 704.6c: 21 or more combat damage from one commander.
    CommanderDamage,
}

/// An explicit tag per reason, from 1 (0 is "hasn't lost" in the state's encoding).
impl Canon for LossReason {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(match self {
            LossReason::Concession => 1,
            LossReason::Life => 2,
            LossReason::EmptyLibrary => 3,
            LossReason::Poison => 4,
            LossReason::Effect => 5,
            LossReason::CommanderDamage => 6,
        });
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DamageTarget {
    Player(PlayerId),
    Object(ObjectId),
}

/// 111.1, 614.1a: all a `CreateTokens` event creates: its `count`, and those a replacement added.
pub(crate) fn token_count(count: u32, plus: &[(CardId, u32)]) -> u32 {
    plus.iter().fold(count, |n, (_, k)| n.saturating_add(*k))
}

/// What a token copy has beyond its definition (707.2): 707.8a the back face up; the copied
/// object's copiable values, if a copy effect or being face down changed them; 707.9 its exceptions,
/// in the order they apply.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CopyOrigin {
    pub transformed: bool,
    pub values: Option<alloc::boxed::Box<crate::chars::Chars>>,
    pub except: Vec<CopyExcept>,
}

/// 707.9: exceptions of a token copy ("except it's a 4/4 black Zombie"): the modifications, the
/// creating ability's `this` and `you`, its bindings, and the card of `this`.
pub type CopyExcept = (Vec<tcg_ir::Mod>, ObjectId, PlayerId, Vec<crate::value::Value>, Option<CardId>);

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Event {
    /// 103.1: the player who will choose who plays first was determined (randomly).
    ChooserDetermined {
        player: PlayerId,
    },
    /// 103.1: who takes the first turn.
    StartingPlayer {
        player: PlayerId,
    },
    /// 701.24
    Shuffle {
        player: PlayerId,
    },
    /// 121.2: one card. `card` is the card drawn (its new object); `None` when the library was
    /// empty (704.5b).
    Draw {
        player: PlayerId,
        card: Option<ObjectId>,
    },
    /// 400.7: `object` leaves its zone; once applied, `new` is the object it became. `card` is
    /// `None` in the redacted form of a move between hidden zones. `controller`: who controls it
    /// if it goes to the battlefield or the stack (110.2a); `None` means its owner.
    Move {
        object: ObjectId,
        card: Option<CardId>,
        from: Zone,
        to: Zone,
        position: Position,
        tapped: bool,
        controller: Option<PlayerId>,
        new: Option<ObjectId>,
    },
    /// 103.5
    Mulligan {
        player: PlayerId,
        count: u32,
    },
    /// 701.26
    Tap {
        object: ObjectId,
    },
    Untap {
        object: ObjectId,
    },
    /// 120: one (source, recipient, amount).
    Damage {
        source: ObjectId,
        to: DamageTarget,
        amount: u32,
        combat: bool,
        /// 702.2b: the source had deathtouch.
        deathtouch: bool,
        /// 702.80: the source had wither (120.3d).
        wither: bool,
        /// 702.90: the source had infect (120.3b, 120.3d).
        infect: bool,
        /// 615.12: can't be prevented.
        unpreventable: bool,
    },
    /// 119.3, 120.3a
    LifeLoss {
        player: PlayerId,
        amount: u32,
    },
    /// 119.3
    LifeGain {
        player: PlayerId,
        amount: u32,
    },
    /// 514.2
    DamageRemoved {
        object: ObjectId,
    },
    TurnBegan {
        player: PlayerId,
        number: u32,
    },
    StepBegan {
        step: Step,
    },
    /// 508.1
    AttackerDeclared {
        attacker: ObjectId,
        defender: PlayerId,
        /// 508.1b: the planeswalker it attacks, if any.
        planeswalker: Option<ObjectId>,
    },
    /// 509.1
    /// 509.1h, 509.3c: an attacking creature became blocked.
    /// 509.1h: an attacking creature had no blockers declared.
    AttackerUnblocked {
        attacker: ObjectId,
    },
    AttackerBlocked {
        attacker: ObjectId,
    },
    /// 509.3a: a creature blocks (once, however many attackers it blocks).
    Blocks {
        blocker: ObjectId,
    },
    BlockerDeclared {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    /// 511.3
    CombatEnded,
    /// 506.4: a creature is removed from combat (701.19a).
    RemovedFromCombat {
        object: ObjectId,
    },
    /// 510.4: a combat damage step begins as the first-strike step (`first`, with the creatures
    /// that had first or double strike) or as the second step (kernel-only).
    CombatDamageStep {
        first: bool,
        had: Vec<ObjectId>,
    },
    /// 106.4: `amount` mana of one color (W U B R G C = 0..5).
    AddMana {
        player: PlayerId,
        color: u8,
        amount: u32,
        /// 106.3: what produced it.
        source: Option<crate::state::ManaSource>,
        /// 106.6: a spending restriction.
        only: Option<crate::state::Restriction>,
        /// Until when it isn't lost as steps and phases end.
        until: Option<tcg_ir::ManaLasts>,
    },
    /// One unit of mana spent: its index in the player's pool.
    SpendMana {
        player: PlayerId,
        unit: u32,
    },
    /// 106.4: the pool empties at the end of a step or phase, but for the units an effect keeps
    /// (their indexes).
    PoolEmptied {
        player: PlayerId,
        kept: Vec<u32>,
    },
    /// 602.2a: an activated ability is put on the stack; `object` is the new stack object.
    AbilityOnStack {
        source: ObjectId,
        card: CardId,
        ability: u16,
        controller: PlayerId,
        object: Option<ObjectId>,
        /// A delayed trigger's program (603.7).
        program: Option<alloc::sync::Arc<tcg_ir::Program>>,
        /// 701.27g: a delayed trigger's creation (`DelayedTrigger::created`); 0 otherwise.
        created: u64,
    },
    /// 608.2n: an ability leaves the stack and ceases to exist.
    AbilityRemoved {
        object: ObjectId,
    },
    /// 601.2c: target `slot` of a spell or ability on the stack.
    BecameTarget {
        object: ObjectId,
        slot: u16,
        target: TargetChoice,
    },
    /// A header binding of a spell or ability on the stack (a cost's result, arch: language.ir.bindings).
    Bound {
        object: ObjectId,
        slot: u16,
        value: Value,
    },
    /// 601.2i: the spell became cast.
    Cast {
        spell: ObjectId,
    },
    /// 602.2: the ability became activated.
    Activated {
        ability: ObjectId,
    },
    /// 602.5b: a mana ability that can be activated only once each turn was activated (kernel-only).
    ManaActivated {
        source: ObjectId,
        ability: u16,
    },
    /// 734: an illegal or cancelled action was reversed; the rules state is as before it.
    RolledBack,
    /// 611.2: a recorded continuous effect begins; `id` is filled in when applied.
    CreateEffect {
        source: ObjectId,
        /// 707.2: the card whose ability made it, when the source is a copy: its rules' own abilities
        /// are that card's.
        card: Option<CardId>,
        controller: PlayerId,
        duration: tcg_ir::Duration,
        rules: Vec<tcg_ir::Rule>,
        sets: Vec<Vec<ObjectId>>,
        /// The players each rule affects (fixed too).
        players: Vec<Vec<PlayerId>>,
        /// The creating program's bindings (611.2d).
        env: Vec<Value>,
        /// 611.2d: the value of X when the effect began (the spell is gone when it applies).
        x: u32,
        /// 611.2c: its grants' arguments per (rule, modification, object), fixed now.
        grant_args: Vec<(u32, u32, ObjectId, Vec<Value>)>,
        /// 614.12a: created as this object enters: its affected set follows the object onto
        /// the battlefield.
        follows: Option<ObjectId>,
        id: Option<u32>,
        /// 707.2c: a copy effect's copiable values, as it began.
        copied: Option<alloc::boxed::Box<crate::chars::Chars>>,
    },
    /// 603.7: a delayed triggered ability is created; `id` is filled in when applied.
    CreateDelayed {
        source: ObjectId,
        controller: PlayerId,
        pattern: tcg_ir::EventPattern,
        once: bool,
        this_turn: bool,
        /// Only during this turn number (`:next-turn`).
        only_turn: Option<u32>,
        program: alloc::sync::Arc<tcg_ir::Program>,
        env: Vec<Value>,
        id: Option<u32>,
        /// The ability that created it (for showing its text).
        from: Option<u16>,
    },
    /// 603.7c: a delayed trigger is over (kernel-only).
    EndDelayed {
        id: u32,
    },
    /// 701.9b: `count` objects chosen at random among these; filled in when applied.
    RandomObjects {
        among: Vec<ObjectId>,
        count: u32,
        chosen: Vec<ObjectId>,
    },
    /// A player chosen at random among these; filled in when applied.
    RandomPlayer {
        among: Vec<PlayerId>,
        chosen: Option<PlayerId>,
    },
    /// 500.8: phases added after the current one; `first` identifies the first (filled in when
    /// applied), the next ones follow it.
    AddPhases {
        phases: Vec<tcg_ir::PhaseName>,
        first: Option<u32>,
    },
    /// 500.11: the player skips their next combat phase.
    SkipCombat {
        player: PlayerId,
    },
    /// 701.20: objects are revealed to (or looked at by) these players.
    Reveal {
        objects: Vec<ObjectId>,
        to: PlayerSet,
    },
    /// A delayed-start recorded effect begins (kernel-only).
    EffectStarted {
        id: u32,
    },
    /// 514.2 and other expiries: a recorded effect ends (kernel-only).
    EndEffect {
        id: u32,
    },
    /// 603.2: an ability triggered (kernel-only; recorded in the turn history, S13). `env`: the
    /// bindings its pattern made.
    AbilityTriggered {
        source: ObjectId,
        card: CardId,
        ability: u16,
        controller: PlayerId,
        env: Vec<Value>,
        /// A delayed trigger's program (603.7); `None` for a card's ability.
        program: Option<alloc::sync::Arc<tcg_ir::Program>>,
        /// What a delayed or keyword trigger comes from (`ability` is then `u16::MAX`).
        origin: Option<crate::protocol::TriggerOrigin>,
        /// The ability instance (`AbilityInst::ident`): a printed ability's index, or an identity
        /// mixing in what granted it. "Only once each turn" counts per instance (two Dionus grant
        /// two abilities that each trigger, its ruling).
        instance: u32,
        /// 603.7b: the bindings for the other simultaneous events a delayed ability that triggers
        /// once could have triggered for; its controller chooses (`TriggerEventChosen`).
        among: Vec<Vec<Value>>,
        /// 701.27g: a delayed trigger's creation (`DelayedTrigger::created`); 0 for another.
        created: u64,
    },
    /// 603.7b: which event the pending trigger `index` triggered for (kernel-only): 0, the one it
    /// has, or one of its `among`.
    TriggerEventChosen {
        index: u32,
        which: u32,
    },
    /// 614.12a: `object` remembers a choice (it carries to the permanent it becomes).
    Remember {
        object: ObjectId,
        value: Value,
    },
    /// 701.38a: a player voted for this (an option's number, an object or a player): public as it is cast
    /// (the voters after know it), or, in a secret vote, once all have voted. Changes nothing.
    Voted {
        voter: PlayerId,
        choice: Value,
    },
    /// 702.34a: the spell is being cast with flashback.
    Flashback {
        object: ObjectId,
    },
    /// 700.2: modes chosen for `source`'s ability `ability`, remembered for "choose one that hasn't been
    /// chosen [this turn]" (bit i: mode i + 1).
    ModesChosen {
        source: ObjectId,
        ability: u16,
        modes: u32,
    },
    /// 601.3: a once-each-turn permission or alternative cost of `source` (`rule` its hash) was used this
    /// turn.
    PermissionUsed {
        source: ObjectId,
        rule: u64,
    },
    /// 601.2h: one mana of this color (W U B R G C = 0..5) was spent to cast this spell.
    ManaSpentOn {
        object: ObjectId,
        color: u8,
        /// 106.3: what produced it.
        source: Option<crate::state::ManaSource>,
    },
    /// 118.9: the spell is being cast with this named alternative cost.
    CastVia {
        object: ObjectId,
        label: alloc::string::String,
    },
    /// 601.3: the spell is being cast under this named permission, which sets no cost.
    CastUnder {
        object: ObjectId,
        label: alloc::string::String,
    },
    /// 716.3b: the spell is being cast as an Adventure.
    Adventure {
        object: ObjectId,
    },
    /// 719.3, 702.160a: the card is being cast as a prototyped spell (before it moves to the
    /// stack; the spell and the permanent it becomes are prototyped).
    Prototyped {
        object: ObjectId,
    },
    /// 702.103b: the card is being cast bestowed (before it moves to the stack), or (`on` false)
    /// the spell or permanent ceases to be bestowed (702.103e, 702.103f).
    Bestowed {
        object: ObjectId,
        on: bool,
    },
    /// 903.9a: its owner left this commander where it is (asked once for this object).
    CommanderStays {
        object: ObjectId,
    },
    /// 709.3: the half of a split card being cast (1: left, 2: right).
    Half {
        object: ObjectId,
        half: u8,
    },
    /// 712.11a: the next move of `object` onto the battlefield puts it there transformed
    /// (kernel-only, proposed just before the move).
    WillEnterTransformed {
        object: ObjectId,
    },
    /// 702.167c: the next move of `object` onto the battlefield is a craft ability's: the permanent it
    /// becomes was crafted with `materials` (cards in exile). Kernel-only, proposed just before the move.
    WillBeCrafted {
        object: ObjectId,
        materials: alloc::vec::Vec<ObjectId>,
    },
    /// 508.4: a card just put onto the battlefield (`object`, the id it had before the move) is
    /// attacking `player` (and the planeswalker `walker`); it was never declared as an attacker.
    JoinCombat {
        object: ObjectId,
        player: PlayerId,
        walker: Option<ObjectId>,
    },
    /// 500.7: `player` takes an extra turn after this one.
    ExtraTurn {
        player: PlayerId,
    },
    /// 702.131a: `player` gets the city's blessing.
    CityBlessing {
        player: PlayerId,
    },
    /// 726.3: `player` becomes the monarch.
    BecameMonarch {
        player: PlayerId,
    },
    /// 732.1: it becomes day or night; `from`, what it was (`None`: neither, 732.1a).
    DayNight {
        to: crate::state::DayNight,
        from: Option<crate::state::DayNight>,
    },
    /// 702.33d: the spell's controller declared paying its kicker cost (it is kicked).
    Kicked {
        object: ObjectId,
    },
    /// 601.2b: the spell's controller declared paying this optional additional cost.
    OptionalCost {
        object: ObjectId,
        label: alloc::string::String,
    },
    /// 601.2b: the value of X of a spell being cast.
    ChooseX {
        object: ObjectId,
        x: u32,
    },
    /// 122.1: one (object, kind, amount); `object` may be an entering object's previous id (122.6).
    PutCounters {
        object: ObjectId,
        kind: alloc::string::String,
        amount: u32,
        /// 122.6: the player who puts them.
        by: Option<PlayerId>,
    },
    /// 122.1: counters put on a player (poison counters, 122.1f).
    PutPlayerCounters {
        player: PlayerId,
        kind: alloc::string::String,
        amount: u32,
        /// 122.1: the player who puts them.
        by: Option<PlayerId>,
    },
    /// 122.1, 107.14: counters removed from a player (energy paid).
    RemovePlayerCounters {
        player: PlayerId,
        kind: alloc::string::String,
        amount: u32,
    },
    /// 122.1: counters removed from an object.
    RemoveCounters {
        object: ObjectId,
        kind: alloc::string::String,
        amount: u32,
    },
    /// 606.3: a loyalty ability of this permanent was activated this turn (kernel-only).
    LoyaltyActivated {
        object: ObjectId,
    },
    /// 111.1: one (definition, controller, count).
    CreateTokens {
        card: CardId,
        controller: PlayerId,
        count: u32,
        tapped: bool,
        /// 508.4: put onto the battlefield attacking (not declared as attackers): per token, the
        /// defending player it attacks and the planeswalker, if it attacks one. Empty: not
        /// attacking.
        attacking: Vec<(PlayerId, Option<ObjectId>)>,
        /// The tokens created, filled in when applied (so "create a token … it gains haste" can
        /// refer to them).
        /// 111.3: power and toughness set by the creating effect ("an X/X token").
        pt: Option<(i32, i32)>,
        /// 122.6: the counters each enters with (put by a companion event of its move onto the
        /// battlefield, so replacement effects on counters apply).
        counters: Option<(alloc::string::String, u32)>,
        created: Vec<ObjectId>,
        /// 707.2, 707.9: a token copy's copiable values beyond its definition's, applied as it's
        /// created (so enters triggers see them).
        copy: Option<alloc::boxed::Box<CopyOrigin>>,
        /// 614.1a: tokens of other definitions a replacement added ("those tokens plus an additional
        /// Food token"), created by the same event after the others (614.5: one event for the
        /// replacements still to apply). Tapped, attacking and counters apply to them too; the copy
        /// doesn't. The event's amount is `count` plus these.
        plus: Vec<(CardId, u32)>,
    },
    /// 114.1: a player gets an emblem (`created`: filled in when applied).
    CreateEmblem {
        card: CardId,
        controller: PlayerId,
        created: Vec<ObjectId>,
    },
    /// 701.27: a double-faced permanent turns its other face up.
    Transform {
        object: ObjectId,
    },
    /// 116.2d: a player ignores a static ability's effect until end of turn.
    Ignore {
        player: PlayerId,
        source: ObjectId,
        ability: u32,
    },
    /// 615.7: a prevention shield prevented this much damage (kernel-only).
    ShieldUsed {
        id: u32,
        amount: u32,
    },
    /// 723.3a, 723.3c: the permanent becomes prepared, and its controller creates a copy of its
    /// prepare spell (`face`) in exile (`copy`, filled in as it's applied).
    Prepare {
        object: ObjectId,
        face: crate::db::CardId,
        copy: Option<ObjectId>,
    },
    /// 709.5c-e: a Room's half (0 left, 1 right) gets its unlocked designation; `door` is that
    /// half's definition (709.5h: "when you unlock this door").
    Unlock {
        object: ObjectId,
        half: u8,
        door: crate::db::CardId,
    },
    /// 120.10: a damage event dealt this much excess damage to the permanent (a result,
    /// computed before the damage was marked; kernel-only, read from the log).
    ExcessDamage {
        object: ObjectId,
        amount: u32,
    },
    /// 701.22d, 701.25d: a player performed a keyword action (scry, surveil, …).
    KeywordAction {
        player: PlayerId,
        action: alloc::string::String,
        /// The permanent that performed it, for an action an object performs (connive,
        /// 701.50f), as it last existed.
        object: Option<ObjectId>,
        /// The other object the action involved (the creature an exploit sacrificed, 702.110b).
        with: Option<ObjectId>,
    },
    /// 702.170a: the exiled card becomes plotted.
    Plot {
        object: ObjectId,
    },
    /// 702.185a: the exiled card becomes warped.
    Warp {
        object: ObjectId,
    },
    /// 702.143a, 702.143d: the exiled card becomes foretold.
    Foretell {
        object: ObjectId,
    },
    /// A permanent gets (or, with no value, loses) a named designation (701.37b, 701.54b).
    Designate {
        object: ObjectId,
        name: alloc::string::String,
        value: Option<i64>,
    },
    /// 702.171a: the permanent becomes saddled (until end of turn).
    Saddle {
        object: ObjectId,
        /// 702.171c: the creatures that saddled it.
        by: Vec<ObjectId>,
    },
    /// 702.95a: two creatures become paired (soulbond).
    Pair {
        a: ObjectId,
        b: ObjectId,
        controller: PlayerId,
    },
    /// 702.95e: a pair is broken (for good: re-forming needs a new soulbond).
    Unpair {
        a: ObjectId,
    },
    /// 723.3b: the permanent becomes unprepared.
    Unprepare {
        object: ObjectId,
    },
    /// 704.5d: a token outside the battlefield ceases to exist (kernel-only).
    CeaseToExist {
        object: ObjectId,
    },
    /// 701.3: `object` (an Aura) becomes attached to `to`.
    Attach {
        object: ObjectId,
        to: ObjectId,
        /// What it was attached to before (it becomes unattached from it).
        from: Option<ObjectId>,
    },
    /// 303.4: `object` (an Aura) becomes attached to a player.
    AttachPlayer {
        object: ObjectId,
        to: PlayerId,
    },
    /// 406.3, 708: a card turned face down (only `known` may look at it) or face up.
    TurnFace {
        object: ObjectId,
        down: bool,
        known: PlayerSet,
        /// Face down: what lists its characteristics (708.2).
        how: crate::state::FaceDown,
    },
    /// 701.3d: no longer attached to anything; it stays on the battlefield.
    Unattach {
        object: ObjectId,
        from: ObjectId,
    },
    /// 705: a coin flip; `won` is filled in when applied (random).
    CoinFlip {
        player: PlayerId,
        won: Option<bool>,
    },
    /// 706.1: a roll of an N-sided die; `result` is filled in when applied (random, 1..=N).
    DieRoll {
        player: PlayerId,
        sides: u32,
        result: Option<u32>,
    },
    /// 724.1: `controller` will control `player` during `player`'s next turn.
    ControlPlayer {
        player: PlayerId,
        controller: PlayerId,
    },
    /// 725.1c: the turn is ending: the game skips to the cleanup step (kernel-only).
    EndTurn,
    /// 707.12: a copy of the card `card` is created in exile under `controller` (to be cast; it
    /// ceases to exist otherwise, 704.5e); `copy` is filled in as it's applied.
    CopyCard {
        card: crate::db::CardId,
        controller: PlayerId,
        copy: Option<ObjectId>,
    },
    /// 707.10: a copy of `original` is put on the stack under `controller`; `object` is the copy.
    CopySpell {
        original: ObjectId,
        controller: PlayerId,
        object: Option<ObjectId>,
    },
    /// 702.26a: a permanent phases out / in (no zone change).
    PhaseOut {
        object: ObjectId,
        /// 702.26g: indirectly, with what it is attached to.
        with: Option<ObjectId>,
    },
    PhaseIn {
        object: ObjectId,
    },
    /// 610.3: `object` (in exile) returns when `source` leaves the battlefield (kernel-only).
    Link {
        source: ObjectId,
        object: ObjectId,
        /// 610.3 (`exile-until`): returned when the source leaves; else 607 (`(linked)` only).
        auto: bool,
    },
    /// 702.99b: `card` (in exile, or a spell moved there in the same batch) is encoded on `on` (kernel-only).
    Encode {
        card: ObjectId,
        on: ObjectId,
    },
    /// 613.1b, arch: engine.events.pipeline: the projected controller changed (from the projection diff; not
    /// replaceable).
    ControlChanged {
        object: ObjectId,
        from: PlayerId,
        to: PlayerId,
    },
    /// S4: a one-way condition of a spell or ability on the stack failed (kernel-only).
    WatchFailed {
        object: ObjectId,
    },
    /// 603.3: the pending trigger at `index` is being put on the stack (kernel-only).
    TriggerStacked {
        index: u32,
    },
    /// 104.3
    LoseGame {
        player: PlayerId,
        reason: LossReason,
    },
    /// 800.4a, 104.5: a player who lost leaves the game (the procedure of 800.4a follows).
    PlayerLeft {
        player: PlayerId,
    },
    /// 800.4a: an object leaves the game (its owner left), or ceases to exist (a spell copy or
    /// ability on the stack controlled by a player who left). Outside the game is not a zone
    /// (400.11): the object is gone, with no successor. `card` and `from` are filled in when it
    /// is applied. A permanent leaving the game triggers leaves-the-battlefield abilities (603.6c).
    LeftGame {
        object: ObjectId,
        card: Option<CardId>,
        from: Zone,
    },
    /// 104
    GameOver {
        outcome: Outcome,
    },
}

/// The envelope of every proposed and applied event (arch: engine.events.envelope).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct EventEnv {
    pub id: EventId,
    /// Simultaneity (arch: engine.events.kinds).
    pub batch: BatchId,
    /// The originally proposed event this one descends from (614.5); itself while nothing is
    /// replaced (replacement arrives in K4).
    pub lineage: EventId,
    pub cause: Cause,
    pub event: Event,
}

/// Who may see an event (P8). A private event has a redacted form for everyone else.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Visibility {
    Public,
    Private { to: PlayerSet, redacted: Box<Event> },
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct LogEntry {
    pub env: EventEnv,
    pub visibility: Visibility,
    /// 734.1: undone with the action it was part of (the log itself is append-only).
    pub undone: bool,
}

impl Canon for Position {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            Position::Top => s.u8(0),
            Position::Bottom => s.u8(1),
            Position::FromTop(n) => {
                s.u8(2);
                s.u8(*n);
            }
        }
    }
}

impl Canon for DamageTarget {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            DamageTarget::Player(p) => {
                s.u8(0);
                p.canon(s);
            }
            DamageTarget::Object(o) => {
                s.u8(1);
                o.canon(s);
            }
        }
    }
}

/// The events a list of log entries shows to `viewer` (`None`: omniscient).
pub(crate) fn visible_to(entries: &[LogEntry], viewer: Option<PlayerSet>) -> Vec<Event> {
    entries
        .iter()
        .map(|e| match (&e.visibility, viewer) {
            (Visibility::Private { to, redacted }, Some(v)) if to.0 & v.0 == 0 => (**redacted).clone(),
            _ => e.env.event.clone(),
        })
        .collect()
}
