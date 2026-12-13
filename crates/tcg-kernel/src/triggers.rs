//! Triggered abilities (v0.5 §5.6; 603).
//!
//! - Listeners are the triggered abilities in the *projected* abilities of permanents (a removed
//!   ability doesn't listen; a granted one does).
//! - After a batch is applied, each event is matched against the listeners: leaves-the-battlefield
//!   events against the listeners and characteristics from before the batch (look-back, 603.10a),
//!   every other event against those after it.
//! - Granularity: once per matching event (603.2c), or once per batch for "one or more" (v0.5 §5.6).
//! - Trigger modifiers (603.2d, S1): suppression first, then each instance triggers 1 + Σ
//!   additional times. Each instance is an `AbilityTriggered` event (S13), recorded in the turn
//!   history ("only once each turn").
//! - Pending triggers go on the stack the next time a player would receive priority (603.3), in
//!   APNAP order, each player choosing the order of their own (603.3b); targets are chosen then,
//!   and an ability with no legal target is removed (603.3d).

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;

use tcg_ir::{Ability, EventKind, EventPattern, PatCause, Rule, StepName, TriggerAction, TriggerOpts};

use crate::chars::Chars;
use crate::db::CardId;
use crate::events::{Cause, DamageTarget, Event};
use crate::frames::{Frame, Next};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::interp::{Ctx, zone_of};
use crate::invariants::{Batch, Why};
use crate::protocol::{DecisionKind, Reason};
use crate::state::{Step, Zone};
use crate::value::Value;

/// A pattern's `:from`/`:to` set of zones (603.6): with none, every zone is in it.
pub(crate) fn zone_in_set(set: Option<&tcg_ir::ZoneSet>, z: Zone) -> bool {
    match set {
        None => true,
        Some(tcg_ir::ZoneSet::AnyOf(zs)) => zs.iter().any(|n| zone_of(*n) == z),
        Some(tcg_ir::ZoneSet::NoneOf(zs)) => !zs.iter().any(|n| zone_of(*n) == z),
    }
}

/// 603.2h: the keyword action recording that a triggered ability's "do this only once each turn"
/// was done (`Stmt::DidOnce`).
pub(crate) fn did_once(ability: u16) -> alloc::string::String {
    alloc::format!("did-once-{ability}")
}

/// An event read as a keyword or special action (`performs`, `acts`): its name, the player who
/// performed it, the object that did (or the card played), the other object involved, its number,
/// and (`play`) the zone the card came from with whether that zone is the player's own.
struct ActionEvent<'a> {
    action: &'a str,
    player: PlayerId,
    object: Option<ObjectId>,
    with: Option<ObjectId>,
    amount: Option<i64>,
    from: Option<(Zone, bool)>,
}

/// A triggered ability that listens: its source, the card and index of the ability, its controller.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Listener {
    source: ObjectId,
    card: CardId,
    ability: u16,
    controller: PlayerId,
    /// The instance's arguments: its program's first bindings.
    args: Vec<Value>,
    /// A keyword's triggered ability (702.91a battle cry, …): the keyword and the ability's index
    /// in its definition. It triggers like a delayed trigger, carrying its program (`ability`
    /// is then `u16::MAX`).
    keyword: Option<(alloc::string::String, usize)>,
    /// The ability instance's identity (`AbilityInst::ident`): granted copies from different
    /// sources are different instances.
    instance: u32,
}

/// What the trigger matching of one batch needs from before it was applied.
pub(crate) struct Before {
    /// Empty unless an event of the batch is one some ability looks back at (603.10a-g).
    listeners: Vec<Listener>,
    projection: alloc::sync::Arc<crate::chars::Projection>,
}

/// 603.10: whether a pattern that matches this event looks back in time: the abilities, the
/// characteristics and the continuous effects just before the event count.
fn looks_back(p: &EventPattern, e: &Event) -> bool {
    match e {
        // 603.10a: leaving the battlefield.
        Event::Move { from: Zone::Battlefield, .. } => !from_anywhere(p),
        Event::LeftGame { from: Zone::Battlefield, .. } => true,
        // 603.10a: a card leaving a graveyard (not an ability about entering the battlefield from
        // one, 603.6a), and an object all players can see put into a hand or library.
        Event::Move { from, to, .. } if p.kind == EventKind::Move => {
            *from == Zone::Graveyard
                && p.from == Some(tcg_ir::ZoneName::Graveyard)
                && p.to != Some(tcg_ir::ZoneName::Battlefield)
                || matches!(from, Zone::Graveyard | Zone::Exile | Zone::Stack | Zone::Command)
                    && matches!(to, Zone::Hand | Zone::Library)
        }
        // 603.10c
        Event::Unattach { .. } | Event::Attach { from: Some(_), .. } => p.kind == EventKind::Unattached,
        // 603.10d
        Event::ControlChanged { .. } => p.kind == EventKind::ControlLost,
        // 603.10f
        Event::LoseGame { .. } => true,
        _ => false,
    }
}

/// 603.6c: an ability that triggers when a card is put into a zone "from anywhere" is never a
/// leaves-the-battlefield ability.
fn from_anywhere(p: &EventPattern) -> bool {
    p.kind == EventKind::Move && p.from.is_none() && p.to.is_some()
}

/// Whether some pattern looks back at this event (`looks_back`): always (`Some(true)`), depending
/// on the pattern (`Some(false)`), or none does.
fn looked_back_at(e: &Event) -> Option<bool> {
    match e {
        Event::LeftGame { from: Zone::Battlefield, .. } | Event::LoseGame { .. } => Some(true),
        Event::Move { from: Zone::Battlefield | Zone::Graveyard, .. }
        | Event::Move { from: Zone::Exile | Zone::Stack | Zone::Command, to: Zone::Hand | Zone::Library, .. }
        | Event::Unattach { .. }
        | Event::Attach { from: Some(_), .. }
        | Event::ControlChanged { .. } => Some(false),
        _ => None,
    }
}

pub(crate) fn step_name(s: Step) -> StepName {
    match s {
        Step::Untap => StepName::Untap,
        Step::Upkeep => StepName::Upkeep,
        Step::Draw => StepName::Draw,
        Step::PrecombatMain => StepName::PrecombatMain,
        Step::BeginningOfCombat => StepName::BeginningOfCombat,
        Step::DeclareAttackers => StepName::DeclareAttackers,
        Step::DeclareBlockers => StepName::DeclareBlockers,
        Step::CombatDamage => StepName::CombatDamage,
        Step::EndOfCombat => StepName::EndOfCombat,
        Step::PostcombatMain => StepName::PostcombatMain,
        Step::End => StepName::End,
        Step::Cleanup => StepName::Cleanup,
    }
}

/// Kernel-only events never cause triggers (v0.5 §5.3.1).
/// 726.2: the source of an ability that has none (the monarch's inherent abilities): no object
/// has this id.
pub(crate) const NO_SOURCE: ObjectId = ObjectId(tcg_base::Id { slot: u32::MAX, generation: u32::MAX });

/// 726.2: "that player draws a card" (the controller is the monarch it triggered for).
fn monarch_draw() -> tcg_ir::Program {
    use tcg_ir::{Expr, Stmt, Verb};
    tcg_ir::Program {
        header: tcg_ir::Header::default(),
        body: alloc::vec![Stmt::Verb(Verb::Draw { who: Expr::You, n: Expr::Int(1) })],
        binds: Vec::new(),
    }
}

/// 726.2: "its controller becomes the monarch" (binding 0: the creature, read through last known
/// information if it has left).
fn monarch_steal() -> tcg_ir::Program {
    use tcg_ir::{Bind, BindKind, Expr, Stmt, Verb};
    tcg_ir::Program {
        header: tcg_ir::Header::default(),
        body: alloc::vec![Stmt::Verb(Verb::BecomeMonarch(Expr::ControllerOf(alloc::boxed::Box::new(Expr::Var(
            Bind(0)
        )))))],
        binds: alloc::vec![BindKind::Live],
    }
}

fn kernel_only(e: &Event) -> bool {
    matches!(
        e,
        Event::AbilityTriggered { .. }
            | Event::TriggerStacked { .. }
            | Event::ManaActivated { .. }
            | Event::TriggerEventChosen { .. }
            | Event::EndEffect { .. }
            | Event::Link { .. }
            | Event::Encode { .. }
            | Event::JoinCombat { .. }
            | Event::WillEnterTransformed { .. }
            | Event::WillBeCrafted { .. }
            | Event::WatchFailed { .. }
            | Event::ExcessDamage { .. }
            | Event::EndTurn
    )
}

/// Whether a trigger pattern of this kind can trigger: `trigger_matches` has a case for it, or
/// (state triggers, 603.8) the kernel checks it itself. A kind that can't is refused by the
/// capability gate (db.rs), so a card naming it isn't playable instead of silently never
/// triggering (M1: `PutCounters` compiled and never matched). Exhaustive on purpose: a new kind
/// needs a decision here, and a sample event in the test below.
pub(crate) fn triggerable(k: EventKind) -> bool {
    match k {
        EventKind::Draw
        | EventKind::Move
        | EventKind::Damage
        | EventKind::LifeGain
        | EventKind::LifeLoss
        | EventKind::LoseGame
        | EventKind::StepBegan
        | EventKind::AttackerDeclared
        | EventKind::BlockerDeclared
        | EventKind::BlockedBy
        | EventKind::AttackerBlocked
        | EventKind::AttackerUnblocked
        | EventKind::Blocks
        | EventKind::State
        | EventKind::ControlLost
        | EventKind::Unattached
        | EventKind::Cast
        | EventKind::Activated
        | EventKind::SpellCopied
        | EventKind::Untap
        | EventKind::Tap
        | EventKind::AddMana
        | EventKind::ControlChanged
        | EventKind::PutCounters
        | EventKind::PutPlayerCounters
        | EventKind::RemoveCounters
        | EventKind::CreateTokens
        | EventKind::TurnedFaceUp
        | EventKind::DoorUnlocked
        | EventKind::Plotted
        | EventKind::KeywordAction
        | EventKind::BecomesTarget
        | EventKind::DayNight => true,
        // 104.3: winning ends the game; nothing would resolve. A forbid rule only (Platinum Angel).
        EventKind::WinGame => false,
    }
}

/// What a trigger pattern reads objects from, besides the game as it is.
#[derive(Clone, Copy)]
pub(crate) enum Seen<'a> {
    /// The characteristics as they were before the batch, for a pattern that looks back (603.10).
    Back(&'a BTreeMap<ObjectId, Arc<Chars>>),
    /// Those before the batch, for objects that are gone after it.
    Live(&'a BTreeMap<ObjectId, Arc<Chars>>),
    /// Turn history: the event's objects as they were then (608.2i).
    History(&'a BTreeMap<ObjectId, Arc<Chars>>),
}

impl Before {
    /// What a pattern reads when it is matched against `e`.
    fn seen(&self, p: &EventPattern, e: &Event) -> Seen<'_> {
        if looks_back(p, e) { Seen::Back(&self.projection.chars) } else { Seen::Live(&self.projection.chars) }
    }
}

/// The kind of an event, as `CardDb::looks_back` names the patterns that look back at it.
pub(crate) fn history_kind(e: &Event) -> &'static str {
    match e {
        Event::Move { .. } | Event::LeftGame { .. } => "Move",
        Event::Damage { .. } => "Damage",
        Event::Cast { .. } => "Cast",
        Event::AttackerDeclared { .. } => "AttackerDeclared",
        Event::BlockerDeclared { .. } => "BlockerDeclared",
        Event::Blocks { .. } => "Blocks",
        Event::AttackerBlocked { .. } => "AttackerBlocked",
        Event::AttackerUnblocked { .. } => "AttackerUnblocked",
        Event::Tap { .. } => "Tap",
        Event::Untap { .. } => "Untap",
        Event::BecameTarget { .. } => "BecomesTarget",
        Event::PutCounters { .. } => "PutCounters",
        Event::RemoveCounters { .. } => "RemoveCounters",
        Event::ControlChanged { .. } => "ControlChanged",
        Event::Plot { .. } => "Plotted",
        Event::TurnFace { .. } => "TurnedFaceUp",
        Event::Unlock { .. } => "DoorUnlocked",
        Event::KeywordAction { .. } => "KeywordAction",
        Event::Attach { .. } | Event::Unattach { .. } => "Unattached",
        _ => "",
    }
}

/// The objects an event is about, as its patterns name them.
fn history_objects(e: &Event) -> Vec<ObjectId> {
    match e {
        Event::Move { object, from: Zone::Battlefield, new, .. } => core::iter::once(*object).chain(*new).collect(),
        Event::Move { new, .. } => new.iter().copied().collect(),
        Event::LeftGame { object, .. }
        | Event::Tap { object }
        | Event::Untap { object }
        | Event::PutCounters { object, .. }
        | Event::RemoveCounters { object, .. }
        | Event::ControlChanged { object, .. }
        | Event::Plot { object }
        | Event::TurnFace { object, .. }
        | Event::Unlock { object, .. } => alloc::vec![*object],
        Event::Damage { source, to: DamageTarget::Object(o), .. } => alloc::vec![*source, *o],
        Event::Damage { source, .. } => alloc::vec![*source],
        Event::Cast { spell } => alloc::vec![*spell],
        Event::AttackerDeclared { attacker, .. }
        | Event::AttackerBlocked { attacker }
        | Event::AttackerUnblocked { attacker } => alloc::vec![*attacker],
        Event::BlockerDeclared { blocker, attacker } => alloc::vec![*blocker, *attacker],
        Event::Blocks { blocker } => alloc::vec![*blocker],
        Event::BecameTarget { object, target: crate::protocol::TargetChoice::Object(o), .. } => {
            alloc::vec![*object, *o]
        }
        Event::KeywordAction { object: Some(o), .. } => alloc::vec![*o],
        Event::Unattach { object, from } | Event::Attach { object, from: Some(from), .. } => {
            alloc::vec![*object, *from]
        }
        _ => Vec::new(),
    }
}

impl Game {
    /// 122.1i, 729.1: the active player, if these events begin their precombat main phase and they have
    /// one or more rad counters.
    fn irradiated(&self, applied: &[(Cause, Event)]) -> Option<PlayerId> {
        let main = |e: &Event| matches!(e, Event::StepBegan { step: crate::state::Step::PrecombatMain });
        let p = self.state.active();
        let rad = self.state.player(p).counters.iter().any(|(k, n)| k == "rad" && *n > 0);
        (rad && applied.iter().any(|(_, e)| main(e))).then_some(p)
    }

    /// 702.95b, 702.95e: the creature `o` is paired with: both still creatures on the battlefield
    /// under the control of the player who paired them.
    pub(crate) fn paired_with(&self, o: ObjectId) -> Option<ObjectId> {
        self.paired_with_by(o, &|x| self.chars(x))
    }

    /// `paired_with` reading characteristics through `cv` (while they're being computed, the
    /// projection's view: found by XMage's SoulbondKeywordTest, a stolen creature's pair read
    /// its owner as controller and never applied).
    pub(crate) fn paired_with_by(
        &self,
        o: ObjectId,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
    ) -> Option<ObjectId> {
        let (a, b, p) = *self.state.pairs().iter().find(|(a, b, _)| *a == o || *b == o)?;
        let ok = |x: ObjectId| {
            self.state.object(x).is_some_and(|y| y.zone == Zone::Battlefield)
                && cv(x).is_some_and(|c| c.is(tcg_ir::CardType::Creature) && c.controller == p)
        };
        (ok(a) && ok(b)).then_some(if a == o { b } else { a })
    }

    /// 601.2a: the zone a spell, or the spell this permanent was (400.7d), was cast from (the move that
    /// put it on the stack); `None` for a copy, which wasn't cast (707.10).
    /// 504.1: whether a draw by `player` is the first card they draw in their own draw step: it is
    /// their draw step, and no card they drew in it comes before `card` (`None`: a draw about to
    /// happen, as a replacement sees it).
    pub(crate) fn first_in_draw_step(&self, player: PlayerId, card: Option<ObjectId>) -> bool {
        if self.state.active() != player || self.state.step() != Some(crate::state::Step::Draw) {
            return false;
        }
        let log = self.state.log();
        let start = log.iter().rposition(|e| matches!(e.env.event, Event::StepBegan { .. })).map_or(0, |i| i + 1);
        log[start..]
            .iter()
            .filter(|e| !e.undone)
            .find_map(|e| match e.env.event {
                Event::Draw { player: q, card: Some(c) } if q == player => Some(Some(c) == card),
                _ => None,
            })
            .unwrap_or(card.is_none())
    }

    pub(crate) fn cast_zone(&self, id: ObjectId) -> Option<Zone> {
        // The log is searched backward: the permanent's arrival first, then its spell's.
        let mut spell = id;
        self.state.log().iter().rev().filter(|e| !e.undone).find_map(|e| match e.env.event {
            Event::Move { new: Some(n), from, to: Zone::Stack, .. } if n == spell => Some(from),
            Event::Move { object, new: Some(n), from: Zone::Stack, to: Zone::Battlefield, .. } if n == spell => {
                spell = object;
                None
            }
            _ => None,
        })
    }

    /// The triggered abilities of permanents, from the projection (v0.5 §5.6).
    fn listeners(&self, p: &crate::chars::Projection) -> Vec<Listener> {
        // 113.6: triggered abilities function on the battlefield, or in the zone they name.
        // 114.4: an emblem's abilities function in the command zone.
        // 114.4: an emblem's abilities function in the command zone; another object's there
        // (a commander) only those that say so (113.6: eminence, `:zone command`).
        let mut objects: Vec<(ObjectId, Option<tcg_ir::ZoneName>)> =
            self.state.battlefield().iter().map(|&o| (o, None)).collect();
        objects.extend(self.state.command().iter().map(|&o| {
            let emblem = self.state.object(o).is_some_and(|x| x.emblem);
            (o, (!emblem).then_some(tcg_ir::ZoneName::Command))
        }));
        for pl in 0..self.state.players() {
            let g = &self.state.player(PlayerId(pl)).graveyard;
            objects.extend(g.iter().map(|&o| (o, Some(tcg_ir::ZoneName::Graveyard))));
        }
        // 113.6: abilities that say they function in exile (madness's "when this card is
        // exiled this way", 702.35a).
        objects.extend(
            self.state
                .exile()
                .iter()
                .filter(|&&o| self.state.object(o).is_some_and(|x| self.db.exile_triggers(x.card)))
                .map(|&o| (o, Some(tcg_ir::ZoneName::Exile))),
        );
        // 113.6k: a spell's abilities that say they function on the stack ("when you cast
        // this spell"); abilities on the stack aren't cards and have none.
        objects.extend(
            self.state
                .stack()
                .iter()
                .filter(|&&o| self.state.stack_data(o).is_none_or(|d| d.ability.is_none()))
                .map(|&o| (o, Some(tcg_ir::ZoneName::Stack))),
        );
        self.listeners_among(p, objects)
    }

    /// `listeners`, among these objects (each with the zone its abilities must name).
    fn listeners_among(
        &self,
        p: &crate::chars::Projection,
        objects: Vec<(ObjectId, Option<tcg_ir::ZoneName>)>,
    ) -> Vec<Listener> {
        let db = self.db.clone();
        let mut out = Vec::new();
        for (id, zone) in objects {
            let Some(c) = p.chars.get(&id) else { continue };
            // A spell is controlled by its caster; in a graveyard or the command zone, the
            // owner controls the ability.
            let controller = if zone.is_some_and(|z| z != tcg_ir::ZoneName::Stack) {
                self.state.object(id).map_or(c.controller, |o| o.owner)
            } else {
                c.controller
            };
            let here = |opts: &TriggerOpts| opts.zone.filter(|z| *z != tcg_ir::ZoneName::Battlefield) == zone;
            for a in &c.abilities {
                match &a.def {
                    crate::chars::AbilityRef::Card { card, index } => {
                        if let Ability::Triggered { opts, .. } = db.def(*card).abilities[*index as usize].unhidden()
                            && here(opts)
                        {
                            out.push(Listener {
                                source: id,
                                card: *card,
                                ability: *index,
                                controller,
                                args: a.args.clone(),
                                keyword: None,
                                instance: a.ident(u32::from(*index)),
                            });
                        }
                    }
                    // A keyword defined as a triggered ability (702.91a battle cry, …).
                    crate::chars::AbilityRef::Keyword(k) => {
                        for (i, ab) in db.keyword(k).iter().enumerate() {
                            if let Ability::Triggered { opts, .. } = ab.unhidden()
                                && here(opts)
                            {
                                out.push(Listener {
                                    source: id,
                                    card: c.card,
                                    ability: u16::MAX,
                                    controller,
                                    args: a.args.clone(),
                                    keyword: Some((k.clone(), i)),
                                    instance: a.ident(0x1_0000 + i as u32),
                                });
                            }
                        }
                    }
                }
            }
        }
        out
    }

    /// 603.8: state triggers whose condition holds and that aren't already waiting to be put
    /// on the stack or on it ("doesn't trigger again until the ability has resolved, has been
    /// countered, or has otherwise left the stack").
    pub(crate) fn state_triggers(&self) -> Vec<Event> {
        // 114.4: an emblem's abilities function in the command zone.
        let emblems = self.state.command().iter().filter(|&&o| self.state.object(o).is_some_and(|x| x.emblem));
        let objects = self.state.battlefield().iter().chain(emblems).map(|&o| (o, None)).collect();
        self.state_triggers_among(&self.listeners_among(&self.projection_now(), objects))
    }

    fn state_triggers_among(&self, listeners: &[Listener]) -> Vec<Event> {
        let mut out = Vec::new();
        // (While the game is being set up, its state isn't a game state yet.)
        if self.state.turn_number() == 0 {
            return out;
        }
        for l in listeners {
            let ability = match &l.keyword {
                Some((k, i)) => &self.db.keyword(k)[*i],
                None => &self.db.def(l.card).abilities[l.ability as usize],
            };
            let Ability::Triggered { pattern, program, .. } = ability.unhidden() else { continue };
            let Some(cond) = pattern.state.as_ref().filter(|_| pattern.kind == EventKind::State) else { continue };
            let program = l.keyword.as_ref().map(|_| alloc::sync::Arc::new(program.clone()));
            let waiting =
                self.state.triggers().iter().any(|t| {
                    t.source == l.source && t.card == l.card && t.ability == l.ability && t.program == program
                });
            let on_stack = self.state.stack().iter().any(|&s| {
                self.state
                    .stack_data(s)
                    .is_some_and(|d| d.ability == Some((l.source, l.ability)) && d.program == program)
            });
            let mut env = l.args.clone();
            let ctx = Ctx { this: l.source, you: l.controller, it: None };
            env.resize(env.len().max(16), Value::None);
            if !waiting && !on_stack && self.eval(ctx, &env, cond).truthy() {
                // 603.2d: the effects that double whatever triggers.
                let times = self.state_trigger_times(l.source);
                let event = Event::AbilityTriggered {
                    created: 0,
                    source: l.source,
                    card: l.card,
                    ability: l.ability,
                    controller: l.controller,
                    env: l.args.clone(),
                    program,
                    origin: l.keyword.as_ref().map(|(k, _)| crate::protocol::TriggerOrigin::Keyword(k.clone())),
                    instance: l.instance,
                    among: Vec::new(),
                };
                out.extend(core::iter::repeat_n(event, times as usize));
            }
        }
        out
    }

    /// 603.2d: how many times a state trigger of `source` triggers: once, and the additional times of
    /// the effects that apply whatever makes it trigger.
    fn state_trigger_times(&self, source: ObjectId) -> u32 {
        let rules: Vec<crate::chars::EventRule> = self.with_projection(|p| {
            p.events.iter().filter(|r| matches!(r.rule, Rule::TriggerMod { .. })).cloned().collect()
        });
        let mut times = 1;
        for m in &rules {
            if let Rule::TriggerMod { pattern: None, sources, action } = &m.rule
                && sources.as_ref().is_none_or(|s| self.eval(m.ctx, &m.env, s).objects().contains(&source))
            {
                match action {
                    // "… abilities don't trigger": whatever would make them trigger (603.2d).
                    TriggerAction::Suppress => return 0,
                    TriggerAction::Additional(n) => times += n,
                }
            }
        }
        times
    }

    /// Before a batch is applied: what look-back matching will need (M1).
    pub(crate) fn before_batch(&self, events: &[(Cause, Event, Option<crate::ids::EventId>)]) -> Option<Before> {
        if events.iter().all(|(_, e, _)| kernel_only(e)) {
            return None;
        }
        // (A proposed move doesn't name the zone it leaves yet.)
        let zone = |o: &ObjectId| self.state.object(*o).map(|x| x.zone);
        let back = events.iter().any(|(_, e, _)| match e {
            Event::Move { object, to, .. } => match zone(object) {
                Some(Zone::Battlefield | Zone::Graveyard) => true,
                Some(Zone::Exile | Zone::Stack | Zone::Command) => matches!(to, Zone::Hand | Zone::Library),
                _ => false,
            },
            Event::LeftGame { object, .. } => zone(object) == Some(Zone::Battlefield),
            e => looked_back_at(e).is_some(),
        });
        let projection = self.projection_now();
        let listeners = if back { self.listeners(&projection) } else { Vec::new() };
        Some(Before { listeners, projection })
    }

    /// `before_batch` for the control changes a batch made (603.10d): the abilities of permanents
    /// as that batch found them.
    pub(crate) fn before_control_change(
        &self,
        projection: alloc::sync::Arc<crate::chars::Projection>,
        battlefield: impl Iterator<Item = ObjectId>,
    ) -> Before {
        let listeners = self.listeners_among(&projection, battlefield.map(|o| (o, None)).collect());
        Before { listeners, projection }
    }

    /// 608.2i: remember the objects of this batch's events as they are now (those that left the
    /// battlefield, as they last existed there), for cards that look back at such events.
    pub(crate) fn remember_history(&mut self, from: usize, batch: crate::ids::BatchId, before: &Before) {
        if self.db.looks_back().is_empty() {
            return;
        }
        let events: Vec<(u64, Event)> = self.state.log()[from..]
            .iter()
            .filter(|e| e.env.batch == batch && self.db.looks_back().contains(history_kind(&e.env.event)))
            .map(|e| (e.env.id.0, e.env.event.clone()))
            .collect();
        for (id, e) in events {
            let mut out = Vec::new();
            let mut objects = history_objects(&e);
            // 122.6: counters an object enters with are put on the permanent it became in this batch.
            if let Event::PutCounters { object, .. } = &e
                && self.state.object(*object).is_none()
            {
                objects.extend(self.state.follow(*object, Why::SameBatch(Batch::Id(batch))));
            }
            for o in objects {
                let l = self.state.lki(o);
                let chars = before.projection.chars.get(&o).cloned().filter(|_| self.state.object(o).is_none());
                let chars = chars.or_else(|| self.chars(o)).or_else(|| l.map(|l| l.chars.clone()));
                let (owner, token) = match (self.state.object(o), l) {
                    (Some(x), _) => (x.owner, x.token),
                    (None, Some(l)) => (l.owner, l.token),
                    _ => continue,
                };
                if let Some(chars) = chars {
                    out.push(crate::state::Witness { id: o, chars, owner, token });
                }
            }
            if !out.is_empty() {
                self.state.witness(id, out);
            }
        }
    }

    /// Step 8 of v0.5 §5.3.2: match the events applied since `from` (in the log) against the
    /// listeners; record each instance as an `AbilityTriggered` event.
    pub(crate) fn match_triggers(&mut self, from: usize, batch: crate::ids::BatchId, before: Before) {
        // Only this batch's events: batches applied meanwhile (nested) were matched themselves.
        let applied: Vec<(Cause, Event)> = self.state.log()[from..]
            .iter()
            .filter(|e| e.env.batch == batch)
            .map(|e| (e.env.cause, e.env.event.clone()))
            .collect();
        // Their places in the log (for `:nth`, which counts this turn's matching events).
        let places: Vec<usize> = self.state.log()[from..]
            .iter()
            .enumerate()
            .filter(|(_, e)| e.env.batch == batch)
            .map(|(i, _)| from + i)
            .collect();
        // 111.1: tokens enter the battlefield by a move from staging (after_batch), matched by
        // "enters" patterns like any other entering object.
        let projection = self.projection_now();
        let mut after = self.listeners(&projection);
        // 113.6, 702.94a: a card just drawn, for its abilities that function as it is drawn.
        let drawn: Vec<(ObjectId, Option<tcg_ir::ZoneName>)> = applied
            .iter()
            .filter_map(|(_, e)| match e {
                Event::Draw { card: Some(c), .. } => Some((*c, Some(tcg_ir::ZoneName::Hand))),
                _ => None,
            })
            .collect();
        if !drawn.is_empty() {
            after.extend(self.listeners_among(&projection, drawn));
        }
        if after.is_empty()
            && before.listeners.is_empty()
            && self.state.delayed().is_empty()
            && self.state.monarch().is_none()
            && self.irradiated(&applied).is_none()
        {
            return;
        }
        let db = self.db.clone();
        let mut out: Vec<Event> = Vec::new();
        let mut batch_done: Vec<(Listener, Option<Value>)> = Vec::new();
        let mut damage_done: Vec<(Listener, crate::events::DamageTarget)> = Vec::new();
        // The delayed abilities that trigger once, and their places in `out`.
        let mut ended: Vec<(u32, core::ops::Range<usize>)> = Vec::new();
        let once: Vec<(ObjectId, u32)> = Vec::new();
        let mut fired = once;
        for (k, (cause, e)) in applied.iter().enumerate() {
            if kernel_only(e) {
                continue;
            }
            // 603.10: the abilities that look back are those just before the event.
            let class = looked_back_at(e);
            let old = if class.is_some() { before.listeners.as_slice() } else { &[] };
            let new = if class == Some(true) { &[] } else { after.as_slice() };
            for (l, old) in old.iter().map(|l| (l, true)).chain(new.iter().map(|l| (l, false))) {
                let ability = match &l.keyword {
                    Some((k, i)) => &db.keyword(k)[*i],
                    None => &db.def(l.card).abilities[l.ability as usize],
                };
                let Ability::Triggered { pattern, opts, program } = ability.unhidden() else {
                    continue;
                };
                if class == Some(false) && looks_back(pattern, e) != old {
                    continue;
                }
                let seen = before.seen(pattern, e);
                // "One or more": once per batch, and once per attacked player for an attack
                // pattern that binds one (508.3b): the key is checked after matching.
                // With :each-player, once per bound player ("one or more … deal combat damage to
                // a player": rulings, each opponent dealt damage at once; census c6, Feywild
                // Visitor). Without, once ("your opponents are dealt combat damage": Mindblade
                // Render's ruling).
                // With :each-object, once per object bound, or per source of a damage pattern that binds only that.
                let object_key = pattern.object.or(pattern.source).filter(|_| opts.each_object);
                let per_object = object_key.is_some();
                let per_player =
                    (pattern.kind == EventKind::AttackerDeclared || opts.each_player) && pattern.player.is_some();
                if opts.per_batch && !per_player && !per_object && batch_done.iter().any(|(x, _)| x == l) {
                    continue;
                }
                let ctx = Ctx { this: l.source, you: l.controller, it: None };
                let mut env = alloc::vec![Value::None; program.binds.len().max(l.args.len())];
                env[..l.args.len()].clone_from_slice(&l.args);
                if !self.trigger_matches(pattern, ctx, &mut env, *cause, e, seen) {
                    continue;
                }
                // 603.2c, 510.2: "whenever X is dealt damage", dealt by several sources at once
                // (two blockers, a sweeper and a creature), is one event for X: it triggers once,
                // its amount the total (owner decision 2026-11-23, after the Dromad Purebred and
                // Screaming Nemesis rulings; Nested Ghoul's 2011 ruling is superseded). A
                // pattern that binds the source (`:source (s …)`) is per source.
                if pattern.kind == EventKind::Damage
                    && pattern.source.is_none()
                    && !opts.per_batch
                    && let Event::Damage { to, .. } = e
                {
                    if damage_done.iter().any(|(x, t)| x == l && t == to) {
                        continue;
                    }
                    if let Some(b) = pattern.amount {
                        let total: u32 = applied
                            .iter()
                            .filter_map(|(c2, e2)| match e2 {
                                Event::Damage { to: t2, amount, .. } if t2 == to => {
                                    let mut env2 = alloc::vec![Value::None; env.len()];
                                    env2[..l.args.len()].clone_from_slice(&l.args);
                                    self.trigger_matches(pattern, ctx, &mut env2, *c2, e2, seen).then_some(*amount)
                                }
                                _ => None,
                            })
                            .sum();
                        if let Some(slot) = env.get_mut(b.0 as usize) {
                            *slot = Value::Int(i64::from(total));
                        }
                    }
                    damage_done.push((l.clone(), *to));
                }
                // 709.5h: "when you unlock this door": only the ability's own half.
                if pattern.kind == tcg_ir::EventKind::DoorUnlocked
                    && let Event::Unlock { door, .. } = e
                    && *door != l.card
                {
                    continue;
                }
                // "Your second spell each turn": this is the Nth matching event of the turn.
                if let Some(n) = opts.nth
                    && {
                        let mut env2 = alloc::vec![Value::None; env.len()];
                        env2[..l.args.len()].clone_from_slice(&l.args);
                        self.nth_of_turn(pattern, opts, ctx, &env2, places[k]) != n
                    }
                {
                    continue;
                }
                // 603.11: not a triggered ability: the static one linked to it, done as the event happens.
                if opts.as_it_happens {
                    if self.state.turn_number() > 0 {
                        let prog = match &l.keyword {
                            Some(_) => crate::interp::Prog::Rule(alloc::sync::Arc::new(program.clone())),
                            None => crate::interp::Prog::Ability(crate::interp::ProgKey {
                                card: l.card,
                                ability: l.ability,
                            }),
                        };
                        self.immediate.push(crate::interp::ProgFrame::rule(prog, ctx, env));
                    }
                    continue;
                }
                // `:count N`: how many of the batch's events the pattern matches (those of the
                // same bound player with :each-player), read by an intervening "if" and the effect.
                if opts.count.is_some() || opts.total.is_some() || opts.objects.is_some() || opts.players.is_some() {
                    let bound = pattern.player.filter(|_| per_player).or(object_key);
                    let key = bound.and_then(|p| env.get(p.0 as usize).cloned());
                    let mut objects: Vec<ObjectId> = Vec::new();
                    let mut players: Vec<PlayerId> = Vec::new();
                    let matched: Vec<i64> = applied
                        .iter()
                        .filter_map(|(c2, e2)| {
                            let mut env2 = alloc::vec![Value::None; env.len()];
                            env2[..l.args.len()].clone_from_slice(&l.args);
                            let hit = self.trigger_matches(pattern, ctx, &mut env2, *c2, e2, before.seen(pattern, e2))
                                && key.as_ref().is_none_or(|k| bound.and_then(|p| env2.get(p.0 as usize)) == Some(k));
                            // 603.2c: what the matching events are about, each once.
                            if hit {
                                let read = |b: Option<tcg_ir::Bind>| b.and_then(|b| env2.get(b.0 as usize));
                                let of = pattern.object.or(pattern.source);
                                for o in read(of).map(Value::objects).unwrap_or_default() {
                                    if !objects.contains(&o) {
                                        objects.push(o);
                                    }
                                }
                                for p in read(pattern.player).map(Value::players).unwrap_or_default() {
                                    if !players.contains(&p) {
                                        players.push(p);
                                    }
                                }
                            }
                            hit.then(|| event_amount(e2))
                        })
                        .collect();
                    if let Some(slot) = opts.count.and_then(|b| env.get_mut(b.0 as usize)) {
                        *slot = Value::Int(matched.len() as i64);
                    }
                    if let Some(slot) = opts.total.and_then(|b| env.get_mut(b.0 as usize)) {
                        *slot = Value::Int(matched.iter().sum());
                    }
                    if let Some(slot) = opts.objects.and_then(|b| env.get_mut(b.0 as usize)) {
                        *slot = Value::Objects(objects);
                    }
                    if let Some(slot) = opts.players.and_then(|b| env.get_mut(b.0 as usize)) {
                        *slot = Value::Players(players);
                    }
                }
                // 506.5: "attacks alone": the only attacker of the declaration (one batch).
                if pattern.kind == EventKind::AttackerDeclared
                    && pattern.cause == Some(PatCause::Alone)
                    && applied.iter().filter(|(_, x)| matches!(x, Event::AttackerDeclared { .. })).count() != 1
                {
                    continue;
                }
                // 715.2b: a chapter ability triggers when this batch's lore counters took the
                // count on its source from below N to at least N.
                if let Some(n) = opts.chapter
                    && !self.chapter_crossed(l.source, n, &applied)
                {
                    continue;
                }
                // 603.4: an intervening "if" must hold for it to trigger. 107.3m: an enters trigger's
                // X is the X of the spell that became the permanent, before the ability is on the
                // stack too (ravenous: "if X is 5 or more").
                if let Some(c) = &opts.cond {
                    let enters = pattern.kind == EventKind::Move && pattern.to == Some(tcg_ir::ZoneName::Battlefield);
                    let x = enters.then(|| self.cast_x(ctx.this)).flatten();
                    let saved = self.x_probe.get();
                    if let Some(x) = x {
                        self.x_probe.set(Some((ctx.this, x)));
                    }
                    let holds = self.eval(ctx, &env, c).truthy();
                    self.x_probe.set(saved);
                    if !holds {
                        continue;
                    }
                }
                // 603.2d (S1): suppression first, then additional times.
                let rules = if old { &before.projection.events } else { &projection.events };
                let mut times = self.trigger_times(rules, Some(l.source), pattern, (*cause, e), &before, old);
                // 603.2c, 122.6: "whenever a +1/+1 counter is put on …" triggers once for each counter
                // (the cards' rulings), `:each-counter`.
                if pattern.each_counter
                    && let Event::PutCounters { amount, .. } = e
                {
                    times *= *amount;
                }
                if times == 0 {
                    continue;
                }
                if opts.per_batch {
                    let key = pattern
                        .player
                        .filter(|_| per_player)
                        .or(object_key)
                        .and_then(|b| env.get(b.0 as usize).cloned());
                    if (per_player || per_object) && batch_done.iter().any(|(x, k)| x == l && *k == key) {
                        continue;
                    }
                    // Any of the batch's events that make it trigger may be the one that has it trigger
                    // again (Teysa Karlov: an artifact and a creature put into a graveyard at once).
                    if rules.iter().any(|r| matches!(r.rule, Rule::TriggerMod { .. })) {
                        for (c2, e2) in applied.iter().skip(k + 1) {
                            let mut env2 = alloc::vec![Value::None; env.len()];
                            env2[..l.args.len()].clone_from_slice(&l.args);
                            if self.trigger_matches(pattern, ctx, &mut env2, *c2, e2, before.seen(pattern, e2))
                                // (Only the events of this instance's own player or object, 603.2c.)
                                && pattern
                                    .player
                                    .filter(|_| per_player)
                                    .or(object_key)
                                    .is_none_or(|b| env2.get(b.0 as usize) == key.as_ref())
                            {
                                let t = self.trigger_times(rules, Some(l.source), pattern, (*c2, e2), &before, old);
                                times = times.max(t);
                            }
                        }
                    }
                    batch_done.push((l.clone(), key));
                }
                // 605.1b, 605.4a: a triggered mana ability resolves immediately, without the stack.
                if l.keyword.is_none()
                    && matches!(pattern.kind, EventKind::Tap | EventKind::AddMana)
                    && crate::cast::is_mana_ability(program)
                {
                    for _ in 0..times {
                        let mut pf = crate::interp::ProgFrame::new(
                            crate::interp::ProgKey { card: l.card, ability: l.ability },
                            ctx,
                            env.clone(),
                        );
                        pf.mana_cause = Some(Cause::TriggeredMana);
                        self.immediate.push(pf);
                    }
                    continue;
                }
                for _ in 0..times {
                    if !self.once_ok(opts, l, &fired) {
                        break;
                    }
                    fired.push((l.source, l.instance));
                    out.push(Event::AbilityTriggered {
                        created: 0,
                        source: l.source,
                        card: l.card,
                        ability: l.ability,
                        controller: l.controller,
                        env: env.clone(),
                        // A keyword's trigger carries its program, like a delayed trigger's.
                        program: l.keyword.as_ref().map(|_| alloc::sync::Arc::new(program.clone())),
                        origin: l.keyword.as_ref().map(|(k, _)| crate::protocol::TriggerOrigin::Keyword(k.clone())),
                        instance: l.instance,
                        among: Vec::new(),
                    });
                }
            }
            // 603.7: delayed triggered abilities.
            for d in self.state.delayed().to_vec() {
                if d.only_turn.is_some_and(|t| t != self.state.turn_number()) {
                    continue;
                }
                let ctx = Ctx { this: d.source, you: d.controller, it: None };
                let mut env = d.env.clone();
                env.resize(d.program.binds.len().max(env.len()), Value::None);
                if !self.trigger_matches(&d.pattern, ctx, &mut env, *cause, e, before.seen(&d.pattern, e)) {
                    continue;
                }
                // 506.5: "attacks alone", as for a triggered ability of an object.
                if d.pattern.kind == EventKind::AttackerDeclared
                    && d.pattern.cause == Some(PatCause::Alone)
                    && applied.iter().filter(|(_, x)| matches!(x, Event::AttackerDeclared { .. })).count() != 1
                {
                    continue;
                }
                // 603.4: an intervening "if" must hold for it to trigger (a `:once` one that didn't
                // keeps waiting: it hasn't triggered).
                if let Some(c) = &d.program.header.cond
                    && !self.eval(ctx, &env, c).truthy()
                {
                    continue;
                }
                // 603.2d, 603.7: a triggered ability too, though no ability of a permanent.
                let back = class == Some(true) || looks_back(&d.pattern, e);
                let rules = if back { &before.projection.events } else { &projection.events };
                let times = self.trigger_times(rules, None, &d.pattern, (*cause, e), &before, back);
                if times == 0 {
                    continue;
                }
                // 603.7b: it triggers once, for an event its controller chooses among these
                // simultaneous ones.
                if d.once
                    && let Some((_, at)) = ended.iter().find(|(id, _)| *id == d.id)
                {
                    for x in &mut out[at.clone()] {
                        if let Event::AbilityTriggered { env: first, among, .. } = x
                            && *first != env
                            && !among.contains(&env)
                        {
                            among.push(env.clone());
                        }
                    }
                    continue;
                }
                let card = self
                    .state
                    .object(d.source)
                    .map(|o| o.card)
                    .or_else(|| self.state.lki(d.source).map(|l| l.card))
                    .unwrap_or(crate::db::CardId(0));
                if d.once {
                    ended.push((d.id, out.len()..out.len() + times as usize));
                }
                for _ in 0..times {
                    out.push(Event::AbilityTriggered {
                        created: d.created,
                        source: d.source,
                        card,
                        ability: u16::MAX,
                        controller: d.controller,
                        env: env.clone(),
                        program: Some(d.program.clone()),
                        origin: d.from.map(crate::protocol::TriggerOrigin::Ability),
                        instance: u32::MAX,
                        among: Vec::new(),
                    });
                }
            }
        }
        // 726.2: the monarch's two inherent triggered abilities: no source, controlled by the
        // player who was the monarch when they triggered.
        if let Some(m) = self.state.monarch() {
            for (_, e) in &applied {
                let program = match e {
                    // "At the beginning of the monarch's end step, that player draws a card."
                    Event::StepBegan { step: crate::state::Step::End } if self.state.active() == m => {
                        Some((monarch_draw(), Vec::new()))
                    }
                    // "Whenever a creature deals combat damage to the monarch, its controller
                    // becomes the monarch."
                    Event::Damage { source, to: crate::events::DamageTarget::Player(p), combat: true, .. }
                        if *p == m
                            && self
                                .chars(*source)
                                .or_else(|| before.projection.chars.get(source).cloned())
                                .is_some_and(|c| c.is(tcg_ir::CardType::Creature)) =>
                    {
                        Some((monarch_steal(), alloc::vec![Value::Object(*source)]))
                    }
                    _ => None,
                };
                if let Some((program, env)) = program {
                    out.push(Event::AbilityTriggered {
                        created: 0,
                        source: NO_SOURCE,
                        card: crate::db::CardId(0),
                        ability: u16::MAX,
                        controller: m,
                        env,
                        program: Some(alloc::sync::Arc::new(program)),
                        origin: None,
                        instance: u32::MAX,
                        among: Vec::new(),
                    });
                }
            }
        }
        // 729.1: the inherent triggered ability of rad counters (its text is the prelude's `rad`): no
        // source, controlled by the active player.
        if let Some(player) = self.irradiated(&applied) {
            for a in db.keyword("rad") {
                if let tcg_ir::Ability::Triggered { program, .. } = a {
                    out.push(Event::AbilityTriggered {
                        created: 0,
                        source: NO_SOURCE,
                        card: crate::db::CardId(0),
                        ability: u16::MAX,
                        controller: player,
                        env: Vec::new(),
                        program: Some(alloc::sync::Arc::new(program.clone())),
                        origin: None,
                        instance: u32::MAX,
                        among: Vec::new(),
                    });
                }
            }
        }
        out.extend(ended.into_iter().map(|(id, _)| Event::EndDelayed { id }));
        // 603.8: a state trigger triggers as soon as the game state matches, in the middle of a
        // resolution too.
        out.extend(self.state_triggers_among(&after));
        if !out.is_empty() {
            self.apply_events(out.into_iter().map(|e| (Cause::Procedure, e, None)).collect());
        }
    }

    /// 603.2d (S1): how many times an ability that triggers on `e` does: never if suppressed, else
    /// once and the additional times. `source`: the object whose ability it is, if it is one's (a
    /// delayed triggered ability isn't an ability of the permanent that created it).
    fn trigger_times(
        &self,
        rules: &[crate::chars::EventRule],
        source: Option<ObjectId>,
        pattern: &tcg_ir::EventPattern,
        (cause, e): (Cause, &Event),
        before: &Before,
        back: bool,
    ) -> u32 {
        let mut times = 1;
        for m in rules {
            let Rule::TriggerMod { pattern: mp, sources, action } = &m.rule else { continue };
            // What triggers on a permanent being sacrificed or destroyed triggers on what causes it to
            // die, not on its dying (Teysa Karlov's ruling of 2019-01-25).
            if let Some(mp) = mp
                && matches!(pattern.cause, Some(PatCause::Sacrifice | PatCause::Destroy))
                && mp.cause != pattern.cause
            {
                continue;
            }
            let mut menv = m.env.clone();
            menv.resize(menv.len().max(16), Value::None);
            if let Some(mp) = mp
                && !self.trigger_matches(mp, m.ctx, &mut menv, cause, e, before.seen(mp, e))
            {
                continue;
            }
            // 603.10a: an ability that looks back is one its source had before the event, so the source
            // is judged as it was then.
            let then = |l: ObjectId| match sources {
                Some(tcg_ir::Expr::Objects { zones, owner: None, pred })
                    if back && zones.contains(&tcg_ir::ZoneName::Battlefield) =>
                {
                    let was = |id: ObjectId| before.projection.chars.get(&id).cloned();
                    was(l).is_some() && self.matches_in(&was, m.ctx, &menv, l, pred)
                }
                _ => false,
            };
            if let Some(s) = sources
                && source.is_none_or(|l| !self.eval(m.ctx, &menv, s).objects().contains(&l) && !then(l))
            {
                continue;
            }
            match action {
                TriggerAction::Suppress => return 0,
                TriggerAction::Additional(n) => times += n,
            }
        }
        times
    }

    /// 122.6: whether the player who puts the counters is among the pattern's.
    pub(crate) fn put_by(&self, p: &tcg_ir::EventPattern, ctx: Ctx, env: &[Value], by: Option<PlayerId>) -> bool {
        p.by.as_ref().is_none_or(|e| by.is_some_and(|b| self.eval(ctx, env, e).players().contains(&b)))
    }

    /// 715.2b: whether the lore counters put on `saga` by this batch took their number from
    /// less than `n` to at least `n` (counters on an entering object go on what it became, 122.6).
    fn chapter_crossed(&self, saga: ObjectId, n: u32, applied: &[(Cause, Event)]) -> bool {
        let added: u32 = applied
            .iter()
            .filter_map(|(_, e)| match e {
                Event::PutCounters { object, kind, amount, .. }
                    if kind == "lore"
                        && (*object == saga
                            || self.state.follow(*object, Why::SameBatch(Batch::Of(e))) == Some(saga)) =>
                {
                    Some(*amount)
                }
                _ => None,
            })
            .sum();
        let now = self.counters_on(saga, "lore");
        added > 0 && now.saturating_sub(added) < n && now >= n
    }

    /// 715.2d: a permanent's chapter numbers (empty: it has no chapter abilities).
    pub(crate) fn chapters(&self, id: ObjectId) -> Vec<u32> {
        let Some(c) = self.chars(id) else { return Vec::new() };
        c.abilities
            .iter()
            .filter_map(|a| match &a.def {
                crate::chars::AbilityRef::Card { card, index } => {
                    match self.db.def(*card).abilities[*index as usize].unhidden() {
                        Ability::Triggered { opts, .. } => opts.chapter,
                        _ => None,
                    }
                }
                crate::chars::AbilityRef::Keyword(_) => None,
            })
            .collect()
    }

    /// "This ability triggers only once each turn" (turn history, S13).
    /// "This ability triggers only once each turn": per ability instance (a granted copy from
    /// each source is its own, Dionus's ruling).
    fn once_ok(&self, opts: &TriggerOpts, l: &Listener, fired: &[(ObjectId, u32)]) -> bool {
        let once = !opts.once_each_turn
            || (!self.state.triggered_this_turn(l.source, l.instance) && !fired.contains(&(l.source, l.instance)));
        // 603.2h: "Do this only once each turn": not if it was done this turn.
        once && !(opts.do_once && self.did_once_this_turn(l.source, l.ability))
    }

    /// 603.2h: whether this turn the ability `ability` of `source` had its "do this" done.
    pub(crate) fn did_once_this_turn(&self, source: ObjectId, ability: u16) -> bool {
        let log = self.state.log();
        let start = log.iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
        let name = did_once(ability);
        log[start..].iter().any(|e| {
            !e.undone
                && matches!(&e.env.event, Event::KeywordAction { action, object: Some(o), .. }
                    if *o == source && *action == name)
        })
    }

    /// The keyword or special action an event is, for `performs` and `acts` patterns: the events
    /// the prelude and the kernel raise as `KeywordAction`, and those the kernel already raises for
    /// an action of their own (`last` reads an object as it last existed).
    fn action_event<'a>(
        &self,
        e: &'a Event,
        cause: Cause,
        last: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
    ) -> Option<ActionEvent<'a>> {
        let controller = |o: ObjectId| last(o).map(|c| c.controller);
        let owner = |o: ObjectId| self.state.object(o).map(|x| x.owner).or_else(|| self.state.lki(o).map(|l| l.owner));
        let plain = |action: &'a str, player: PlayerId, object: Option<ObjectId>| ActionEvent {
            action,
            player,
            object,
            with: None,
            amount: None,
            from: None,
        };
        Some(match e {
            Event::KeywordAction { player, action, object, with } => {
                // An object that moved in the same batch (a card milled to pay a cost) is the one it became.
                let object = object.map(|o| {
                    if self.state.object(o).is_some() || self.state.lki(o).is_some() {
                        o
                    } else {
                        self.state.follow(o, Why::SameBatch(Batch::Of(e))).unwrap_or(o)
                    }
                });
                // 400.7j: the other object, moved by the action itself (the card an explore revealed, put
                // into a hand or a graveyard), is found where it went.
                let with = with.map(|w| {
                    if self.state.object(w).is_some() || self.state.lki(w).is_some() {
                        w
                    } else {
                        self.state.follow(w, Why::NewObjectForm).unwrap_or(w)
                    }
                });
                ActionEvent { with, ..plain(action.as_str(), *player, object) }
            }
            // Glossary "Play": to play a card is to play it as a land (305.1, 116.2a: the land, under
            // its controller's control) or to cast it as a spell (601.2i: the spell, its caster's).
            Event::Move { new: Some(n), from, to: Zone::Battlefield, .. } if cause == Cause::PlayLand => {
                let player = controller(*n)?;
                ActionEvent { from: Some((*from, owner(*n) == Some(player))), ..plain("play", player, Some(*n)) }
            }
            Event::Cast { spell } => {
                let player = controller(*spell)?;
                let from = self.cast_zone(*spell).map(|z| (z, owner(*spell) == Some(player)));
                ActionEvent { from, ..plain("play", player, Some(*spell)) }
            }
            // 701.27f: a permanent transforms (not a modal double-faced card turned over as it is
            // played or cast, 712.11, which isn't on the battlefield).
            Event::Transform { object } if cause != Cause::PlayLand => {
                let on = match self.state.object(*object) {
                    Some(x) => x.zone == Zone::Battlefield,
                    None => self.state.lki(*object).is_some_and(|l| l.zone == Zone::Battlefield),
                };
                if !on {
                    return None;
                }
                plain("transform", controller(*object)?, Some(*object))
            }
            // 701.3a: attached to a permanent (not to a player, 303.4).
            Event::Attach { object, to, .. } => {
                ActionEvent { with: Some(*to), ..plain("attach", controller(*object)?, Some(*object)) }
            }
            // 702.143a: the card is foretold by its owner.
            Event::Foretell { object } => plain("foretell", owner(*object)?, Some(*object)),
            // 706.2: one die, its result.
            Event::DieRoll { player, result: Some(r), .. } => {
                ActionEvent { amount: Some(i64::from(*r)), ..plain("roll-die", *player, None) }
            }
            // 705.2: only the player who flipped wins or loses the flip.
            Event::CoinFlip { player, won: Some(w) } => plain(if *w { "win-flip" } else { "lose-flip" }, *player, None),
            // 726.3
            Event::BecameMonarch { player } => plain("become-monarch", *player, None),
            _ => return None,
        })
    }

    /// Match a pattern against an applied event, binding its names into `env`; then its `:when`
    /// condition, judged now, as the event happens (603.2), with those names bound.
    pub(crate) fn trigger_matches(
        &self,
        p: &EventPattern,
        ctx: Ctx,
        env: &mut Vec<Value>,
        cause: Cause,
        e: &Event,
        seen: Seen,
    ) -> bool {
        self.event_matches(p, ctx, env, cause, e, seen)
            && p.when.as_ref().is_none_or(|c| self.eval(ctx, env, c).truthy())
    }

    /// The event part of `trigger_matches`: kind, participants, predicates.
    fn event_matches(
        &self,
        p: &EventPattern,
        ctx: Ctx,
        env: &mut Vec<Value>,
        cause: Cause,
        e: &Event,
        seen: Seen,
    ) -> bool {
        let (before, history) = match seen {
            Seen::Back(b) | Seen::Live(b) => (b, false),
            Seen::History(b) => (b, true),
        };
        let set = |env: &mut Vec<Value>, b: Option<tcg_ir::Bind>, v: Value| {
            if let Some(b) = b {
                if env.len() <= b.0 as usize {
                    env.resize(b.0 as usize + 1, Value::None);
                }
                env[b.0 as usize] = v;
            }
        };
        let player_ok = |env: &[Value], pl: PlayerId| match &p.players {
            None => true,
            Some(x) => self.eval(ctx, env, x).players().contains(&pl),
        };
        let pre = |o: ObjectId| match seen {
            Seen::Live(_) => self.chars(o).or_else(|| before.get(&o).cloned()),
            _ => before.get(&o).cloned().or_else(|| self.chars(o)),
        };
        // 608.2h: and one that had left before, as it last existed.
        let last = |o: ObjectId| pre(o).or_else(|| self.chars_or_lki(o));
        let now = |o: ObjectId| if history { pre(o) } else { self.chars(o) };
        match (p.kind, e) {
            (EventKind::KeywordAction, e) => {
                let Some(a) = self.action_event(e, cause, &last) else { return false };
                if p.action.as_deref().is_some_and(|x| x != a.action && !p.or_actions.iter().any(|o| o == a.action)) {
                    return false;
                }
                // `:from` (`play`): the zone the card was played from (601.2a, 305.1); a hand in a set
                // is the player's own, as on `casts`.
                if p.from.is_some() || p.from_set.is_some() {
                    let Some((zone, own)) = a.from else { return false };
                    if p.from.is_some_and(|z| zone_of(z) != zone) {
                        return false;
                    }
                    let in_set = |z: &tcg_ir::ZoneName| zone == zone_of(*z) && (zone != Zone::Hand || own);
                    let set_ok = match p.from_set.as_deref() {
                        None => true,
                        Some(tcg_ir::ZoneSet::AnyOf(zs)) => zs.iter().any(in_set),
                        Some(tcg_ir::ZoneSet::NoneOf(zs)) => !zs.iter().any(in_set),
                    };
                    if !set_ok {
                        return false;
                    }
                }
                // 701.50b, 701.50f: an object's action ("a creature you control connives") is
                // judged by the object as it last existed, also if it has left the battlefield.
                let lki = |x: ObjectId| before.get(&x).filter(|_| history).cloned().or_else(|| self.chars_or_lki(x));
                set(env, p.player, Value::Player(a.player));
                if !player_ok(env, a.player) {
                    return false;
                }
                if p.object.is_some() {
                    let Some(o) = a.object else { return false };
                    set(env, p.object, Value::Object(o));
                    if !p.object_pred.as_ref().is_none_or(|q| self.matches_in(&lki, ctx, env, o, q)) {
                        return false;
                    }
                }
                if p.source.is_some() {
                    let Some(w) = a.with else { return false };
                    set(env, p.source, Value::Object(w));
                    if !p.source_pred.as_ref().is_none_or(|q| self.matches_in(&lki, ctx, env, w, q)) {
                        return false;
                    }
                }
                if p.amount.is_some() {
                    let Some(n) = a.amount else { return false };
                    set(env, p.amount, Value::Int(n));
                }
                true
            }
            (EventKind::Draw, Event::Draw { player, card: Some(c) }) => {
                set(env, p.player, Value::Player(*player));
                set(env, p.object, Value::Object(*c));
                player_ok(env, *player)
                    && (p.cause != Some(PatCause::NotFirstInDrawStep) || !self.first_in_draw_step(*player, Some(*c)))
                    && p.object_pred.as_ref().is_none_or(|q| self.matches(ctx, env, *c, q))
            }
            // 603.10f: the players just before the event.
            (EventKind::LoseGame, Event::LoseGame { player, .. }) => {
                set(env, p.player, Value::Player(*player));
                self.losers_are_players.set(!history);
                let ok = player_ok(env, *player);
                self.losers_are_players.set(false);
                ok
            }
            (EventKind::LifeGain, Event::LifeGain { player, amount })
            | (EventKind::LifeLoss, Event::LifeLoss { player, amount }) => {
                set(env, p.player, Value::Player(*player));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(env, *player)
            }
            (
                EventKind::BecomesTarget,
                Event::BecameTarget { object: by, slot, target: crate::protocol::TargetChoice::Object(o) },
            ) => {
                // A spell that targets an object more than once (115.3: once per "target") makes
                // it become its target once (Heroic, Unsettled Mariner and Battle Mammoth rulings).
                if self.state.stack_data(*by).is_some_and(|d| {
                    d.targets
                        .iter()
                        .enumerate()
                        .any(|(i, t)| i != usize::from(*slot) && *t == Some(crate::protocol::TargetChoice::Object(*o)))
                }) {
                    return false;
                }
                // (`(becomes-target :player …)` with no object name: only a player.)
                if p.object.is_none() && p.players.is_some() {
                    return false;
                }
                set(env, p.object, Value::Object(*o));
                set(env, p.source, Value::Object(*by));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *o, q))
                    && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *by, q))
            }
            // 115.1: a player becomes a target (`:player`), once however many of the spell's or
            // ability's targets it is (115.3), as for an object.
            (
                EventKind::BecomesTarget,
                Event::BecameTarget { object: by, slot, target: crate::protocol::TargetChoice::Player(pl) },
            ) if p.players.is_some() => {
                if self.state.stack_data(*by).is_some_and(|d| {
                    d.targets
                        .iter()
                        .enumerate()
                        .any(|(i, t)| i < usize::from(*slot) && *t == Some(crate::protocol::TargetChoice::Player(*pl)))
                }) {
                    return false;
                }
                set(env, p.player, Value::Player(*pl));
                set(env, p.source, Value::Object(*by));
                player_ok(env, *pl) && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *by, q))
            }
            (EventKind::Tap, Event::Tap { object }) => {
                if p.cause == Some(PatCause::TapForMana) && cause != Cause::TapForMana {
                    return false;
                }
                set(env, p.object, Value::Object(*object));
                // 602.2: only its controller can have activated its mana ability.
                if p.player.is_some() || p.players.is_some() {
                    let Some(c) = now(*object).map(|c| c.controller) else { return false };
                    set(env, p.player, Value::Player(c));
                    if !player_ok(env, c) {
                        return false;
                    }
                }
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::AddMana, Event::AddMana { player, amount, .. }) => {
                if p.cause == Some(PatCause::TapForMana) && cause != Cause::TapForMana {
                    return false;
                }
                set(env, p.player, Value::Player(*player));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(env, *player)
            }
            (EventKind::BlockerDeclared, Event::BlockerDeclared { blocker, attacker })
            | (EventKind::BlockedBy, Event::BlockerDeclared { attacker: blocker, blocker: attacker }) => {
                set(env, p.object, Value::Object(*blocker));
                set(env, p.source, Value::Object(*attacker));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *blocker, q))
                    && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *attacker, q))
            }
            (EventKind::Unattached, Event::Unattach { object, from })
            | (EventKind::Unattached, Event::Attach { object, from: Some(from), .. }) => {
                set(env, p.object, Value::Object(*object));
                set(env, p.source, Value::Object(*from));
                // 603.10c; 701.3d: what it was attached to may have left before it became unattached.
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *object, q))
                    && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&last, ctx, env, *from, q))
            }
            (EventKind::Unattached, Event::Move { object, from: Zone::Battlefield, .. }) => {
                let Some(host) = self.state.lki(*object).and_then(|l| l.attached_to) else { return false };
                set(env, p.object, Value::Object(*object));
                set(env, p.source, Value::Object(host));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *object, q))
                    && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&last, ctx, env, host, q))
            }
            (EventKind::Blocks, Event::Blocks { blocker }) => {
                set(env, p.object, Value::Object(*blocker));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *blocker, q))
            }
            (EventKind::AttackerUnblocked, Event::AttackerUnblocked { attacker })
            | (EventKind::AttackerBlocked, Event::AttackerBlocked { attacker }) => {
                set(env, p.object, Value::Object(*attacker));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *attacker, q))
            }
            // 601.2i: the spell's controller is the player who cast it.
            (EventKind::Cast, Event::Cast { spell }) => {
                set(env, p.object, Value::Object(*spell));
                // (History: a spell that has resolved is read through its stand-in in `before`.)
                let caster = pre(*spell).map(|c| c.controller);
                if let Some(c) = caster {
                    set(env, p.player, Value::Player(c));
                }
                // 601.2a: the zone it was cast from (the move that put it on the stack).
                let from_ok = p.from.is_none_or(|z| self.cast_zone(*spell) == Some(zone_of(z)));
                // A set of zones, a hand in it being the caster's own ("from anywhere other than
                // your hand": a card of another player's hand counts, 601.2a).
                let set_ok = p.from_set.as_deref().is_none_or(|set| {
                    let zone = self.cast_zone(*spell);
                    let owner =
                        self.state.object(*spell).map(|o| o.owner).or_else(|| self.state.lki(*spell).map(|l| l.owner));
                    let from = |z: &tcg_ir::ZoneName| {
                        zone == Some(zone_of(*z)) && (zone_of(*z) != Zone::Hand || owner.is_some() && owner == caster)
                    };
                    match set {
                        tcg_ir::ZoneSet::AnyOf(zs) => zs.iter().any(from),
                        tcg_ir::ZoneSet::NoneOf(zs) => !zs.iter().any(from),
                    }
                });
                from_ok
                    && set_ok
                    && caster.is_some_and(|c| player_ok(env, c))
                    && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *spell, q))
            }
            // 707.10: the copy, controlled by the player who copied it; a spell, not an ability.
            (EventKind::SpellCopied, Event::CopySpell { object: Some(copy), controller, .. }) => {
                if self.state.stack_data(*copy).is_some_and(|d| d.ability.is_some()) {
                    return false;
                }
                set(env, p.object, Value::Object(*copy));
                set(env, p.player, Value::Player(*controller));
                player_ok(env, *controller)
                    && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *copy, q))
            }
            // 602.2b, 601.2i: the player who activated it controls it (602.2); its source as it last
            // existed (608.2h: one sacrificed to activate it is gone by now).
            (EventKind::Activated, Event::Activated { ability }) => {
                let Some((source, index)) = self.state.stack_data(*ability).and_then(|d| d.ability) else {
                    return false;
                };
                set(env, p.object, Value::Object(*ability));
                let activator = pre(*ability).map(|c| c.controller);
                if let Some(a) = activator {
                    set(env, p.player, Value::Player(a));
                }
                // A loyalty ability (606.3), an exhaust ability (702.177a) or a power-up ability
                // (702.193a): the ability's definition, by the index into its object's card (as
                // resolving reads it).
                let kind_ok = p.action.is_none()
                    || self.state.object(*ability).is_some_and(|o| {
                        match self.db.def(o.card).abilities.get(usize::from(index)).map(Ability::unhidden) {
                            Some(Ability::Activated { opts, .. }) => match p.action.as_deref() {
                                Some("loyalty") => opts.loyalty,
                                Some("exhaust") => opts.exhaust,
                                Some("power-up") => opts.power_up,
                                _ => false,
                            },
                            _ => false,
                        }
                    });
                set(env, p.source, Value::Object(source));
                // 109.2: "an ability of an artifact" is of a permanent: the source is on the
                // battlefield, or left it (sacrificed to activate it); not a card in a hand or a
                // graveyard (cycling, ninjutsu, unearth).
                let permanent = || match self.state.object(source) {
                    Some(o) => o.zone == Zone::Battlefield,
                    None => self.state.lki(source).is_some_and(|l| l.zone == Zone::Battlefield),
                };
                kind_ok
                    && activator.is_some_and(|a| player_ok(env, a))
                    && p.source_pred.as_ref().is_none_or(|q| permanent() && self.matches_in(&last, ctx, env, source, q))
            }
            (EventKind::AttackerDeclared, Event::AttackerDeclared { attacker, defender, planeswalker }) => {
                // 508.3b: the attacked player, when the pattern names one: attacking their
                // planeswalker counts only with `:or-planeswalkers`.
                if p.player.is_some() || p.players.is_some() {
                    if planeswalker.is_some() && p.cause != Some(PatCause::OrPlaneswalkers) {
                        return false;
                    }
                    set(env, p.player, Value::Player(*defender));
                    if !player_ok(env, *defender) {
                        return false;
                    }
                }
                set(env, p.object, Value::Object(*attacker));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *attacker, q))
            }
            // 732.1a: "day becomes night or night becomes day": not the first change from neither.
            (EventKind::DayNight, Event::DayNight { to, from }) => {
                from.is_some()
                    && p.action.as_deref().is_none_or(|a| (a == "night") == (*to == crate::state::DayNight::Night))
            }
            (EventKind::Plotted, Event::Plot { object }) => {
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::ControlLost, Event::ControlChanged { object, from, .. }) => {
                set(env, p.object, Value::Object(*object));
                // 603.10d: as it was under the control of the player who lost it.
                player_ok(env, *from)
                    && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *object, q))
            }
            (EventKind::ControlChanged, Event::ControlChanged { object, .. }) => {
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            // 709.5h: the Room it became, if it unlocked as it entered.
            (EventKind::DoorUnlocked, Event::Unlock { object, .. }) => {
                let o = if self.state.object(*object).is_some_and(|x| x.zone == Zone::Battlefield) {
                    *object
                } else {
                    self.state.follow(*object, Why::SameBatch(Batch::Of(e))).unwrap_or(*object)
                };
                set(env, p.object, Value::Object(o));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, o, q))
            }
            (EventKind::TurnedFaceUp, Event::TurnFace { object, down: false, .. }) => {
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::Untap, Event::Untap { object }) => {
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::StepBegan, Event::StepBegan { step }) => {
                let active = self.state.active();
                p.step.is_none_or(|s| s == step_name(*step))
                    && player_ok(env, active)
                    // 500.8: "at the beginning of that combat".
                    && p.phase.as_ref().is_none_or(|e| {
                        let id = self.state.added_phase();
                        id != 0 && self.eval(ctx, env, e).int() == i64::from(id)
                    })
            }
            (EventKind::Move, Event::Move { object, from, to, new: Some(new), .. }) => {
                if p.from.is_some_and(|z| zone_of(z) != *from) || p.to.is_some_and(|z| zone_of(z) != *to) {
                    return false;
                }
                // 603.6: from (to) one of a set of zones, or none of them; 700.4: "without dying".
                if !zone_in_set(p.from_set.as_deref(), *from) || !zone_in_set(p.to_set.as_deref(), *to) {
                    return false;
                }
                match p.cause {
                    Some(PatCause::Discard) if !cause.is_discard() => return false,
                    Some(PatCause::DiscardByEffect) if cause != Cause::Discard => return false,
                    Some(PatCause::Cycle) if cause != Cause::Cycle => return false,
                    // 701.8b: also a destruction that can't be regenerated (701.19c).
                    Some(PatCause::Destroy) if !cause.is_destruction() => {
                        return false;
                    }
                    Some(PatCause::Sacrifice) if cause != Cause::Sacrifice => return false,
                    Some(PatCause::Resolve) if cause != Cause::Resolve => return false,
                    _ => {}
                }
                // Leaving the battlefield: the object as it last existed there (603.10a); otherwise
                // the object it became, or, in turn history, its stand-in if it has since left
                // (608.2h: `before` holds it; a live match has none for a new object).
                let id = if *from == Zone::Battlefield && !from_anywhere(p) { *object } else { *new };
                // Another look-back (a card leaving a graveyard): the object it became, with the
                // characteristics it had there.
                let was = |o: ObjectId| match seen {
                    Seen::Back(b) if o == *new => b.get(object).cloned().or_else(|| pre(o)),
                    _ => pre(o),
                };
                set(env, p.object, Value::Object(id));
                // 603.10: whose control it entered under, fixed now ("that player").
                if p.player.is_some() || p.players.is_some() {
                    let Some(c) = was(id).map(|c| c.controller) else { return false };
                    set(env, p.player, Value::Player(c));
                    if !player_ok(env, c) {
                        return false;
                    }
                }
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&was, ctx, env, id, q))
            }
            // 603.6c: a permanent that leaves the game because its owner left triggers
            // leaves-the-battlefield abilities (looking back, 603.10a); it goes to no zone, so a
            // pattern naming a destination ("dies", "is put into exile") doesn't match.
            (EventKind::Move, Event::LeftGame { object, from: Zone::Battlefield, .. }) => {
                // Only a phased-in permanent (603.6c): one projected before the batch.
                if p.to.is_some()
                    || p.from.is_some_and(|z| zone_of(z) != Zone::Battlefield)
                    || p.cause.is_some()
                    || !before.contains_key(object)
                {
                    return false;
                }
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *object, q))
            }
            (EventKind::Damage, Event::Damage { source, to, amount, combat, .. }) => {
                if (p.combat && !*combat) || (p.noncombat && *combat) {
                    return false;
                }
                set(env, p.source, Value::Object(*source));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                // 113.7a, 608.2h: a source that has left, as it last existed.
                if !p.source_pred.as_ref().is_none_or(|q| self.matches_in(&last, ctx, env, *source, q)) {
                    return false;
                }
                match to {
                    DamageTarget::Player(pl) => {
                        set(env, p.player, Value::Player(*pl));
                        !(p.players.is_none() && p.object_pred.is_some()) && player_ok(env, *pl)
                    }
                    DamageTarget::Object(o) => {
                        set(env, p.object, Value::Object(*o));
                        !(p.object_pred.is_none() && p.players.is_some())
                            && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *o, q))
                    }
                }
            }
            // 111.1: tokens created under a player's control ("whenever you create one or more tokens").
            (EventKind::CreateTokens, Event::CreateTokens { card, controller, count, copy, plus, .. })
                if p.object.is_none() =>
            {
                set(env, p.player, Value::Player(*controller));
                set(env, p.amount, Value::Int(i64::from(crate::events::token_count(*count, plus))));
                // `:of`: the tokens of the event, by their definitions (any of its kinds).
                p.object_pred.as_ref().is_none_or(|q| {
                    (*count > 0 && self.token_def_matches(ctx, env, *card, *controller, copy.as_deref(), q))
                        || plus
                            .iter()
                            .any(|(c, k)| *k > 0 && self.token_def_matches(ctx, env, *c, *controller, None, q))
                }) && player_ok(env, *controller)
            }
            // `:token`: each token created, as it enters by its move from staging (111.1, 603.2c: "whenever
            // you create a token" triggers once for each: the cards' rulings).
            (EventKind::CreateTokens, Event::Move { from: Zone::Staging, new: Some(n), .. }) if p.object.is_some() => {
                let Some(c) = pre(*n).map(|c| c.controller) else { return false };
                set(env, p.player, Value::Player(c));
                set(env, p.object, Value::Object(*n));
                player_ok(env, c) && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *n, q))
            }
            // 122.1: counters removed from an object, in any zone (time counters in exile);
            // `:last`: none of that kind is left (matched once the batch is applied).
            (EventKind::RemoveCounters, Event::RemoveCounters { object, kind, amount }) => {
                // (Nothing removed is no event.)
                if *amount == 0 || p.counter.as_ref().is_some_and(|k| k != kind) {
                    return false;
                }
                if p.cause == Some(PatCause::LastCounter) && self.counters_on(*object, kind) > 0 {
                    return false;
                }
                set(env, p.object, Value::Object(*object));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::PutPlayerCounters, Event::PutPlayerCounters { player, kind, amount, by }) => {
                if p.counter.as_ref().is_some_and(|k| k != kind) {
                    return false;
                }
                if !self.put_by(p, ctx, env, *by) {
                    return false;
                }
                set(env, p.player, Value::Player(*player));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(env, *player)
            }
            // 122.6: counters given to an object as it enters are "put" on it: the event names the
            // object it was, the trigger sees the permanent it became.
            (EventKind::PutCounters, Event::PutCounters { object, kind, amount, by }) => {
                if p.counter.as_ref().is_some_and(|k| k != kind) {
                    return false;
                }
                if !self.put_by(p, ctx, env, *by) {
                    return false;
                }
                let o = match self.state.object(*object) {
                    Some(x) if x.zone == Zone::Battlefield => *object,
                    _ => self.state.follow(*object, Why::SameBatch(Batch::Of(e))).unwrap_or(*object),
                };
                // 122.6: counters put on an object are those put on a permanent, or on an object as it
                // enters: not on a card that stayed in exile (suspend's time counters, a hit counter).
                // It is the object the counters ended on (`o`), not the one the event names: a card
                // exiled with counters is a card in exile too. (One that has left its zone since, a
                // permanent read back in turn history, is judged by the zone it left, 608.2h.)
                let zone = self.state.object(o).map(|x| x.zone).or_else(|| self.state.lki(o).map(|l| l.zone));
                if zone.is_some_and(|z| z != Zone::Battlefield) {
                    return false;
                }
                set(env, p.object, Value::Object(o));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, o, q))
            }
            _ => false,
        }
    }

    // ---------------------------------------------------------------------------------------
    // 603.3: putting triggered abilities on the stack

    /// The pending triggers of the first player in APNAP order who has any (603.3b).
    fn next_triggers(&self) -> Vec<u32> {
        let ts = self.state.triggers();
        for p in self.state.turn_order_from(self.state.active()) {
            let mine: Vec<u32> =
                ts.iter().enumerate().filter(|(_, t)| t.controller == p).map(|(i, _)| i as u32).collect();
            if !mine.is_empty() {
                return mine;
            }
        }
        // Controllers no longer in the game: their abilities are removed (800.4a).
        (0..ts.len() as u32).collect()
    }

    pub(crate) fn step_triggers(&mut self) -> Next {
        let ts = self.state.triggers().to_vec();
        if ts.is_empty() {
            return Next::Pop;
        }
        let mine = self.next_triggers();
        let controller = ts[mine[0] as usize].controller;
        if self.state.player(controller).lost.is_some() {
            return Next::Call(Frame::Triggers { choices: None, event_of: None }, self.drop_trigger(mine[0]));
        }
        if mine.len() > 1 {
            let sources = mine.iter().map(|&i| ts[i as usize].source).collect();
            let abilities = mine
                .iter()
                .map(|&i| (ts[i as usize].card, ts[i as usize].ability, ts[i as usize].origin.clone()))
                .collect();
            let max = mine.len() as u32 - 1;
            let kind = DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { sources, abilities }, min: 0, max };
            return Next::Ask(Frame::Triggers { choices: Some(mine), event_of: None }, controller, kind);
        }
        self.put_trigger(mine[0])
    }

    /// The pending trigger chosen to go on the stack next.
    pub(crate) fn put_trigger(&mut self, index: u32) -> Next {
        let t = self.state.triggers()[index as usize].clone();
        // 603.7b: which of simultaneous events a delayed ability triggered for.
        if !t.among.is_empty() {
            let objects =
                core::iter::once(&t.env).chain(&t.among).map(|env| t.event_object(env).unwrap_or(t.source)).collect();
            let max = t.among.len() as u32;
            let kind = DecisionKind::ChooseNumber { reason: Reason::TriggerEvent { objects }, min: 0, max };
            return Next::Ask(Frame::Triggers { choices: None, event_of: Some(index) }, t.controller, kind);
        }
        let cast = self.begin_trigger(t, index);
        Next::Call(Frame::Triggers { choices: None, event_of: None }, cast)
    }

    /// 603.7b: the event chosen for a delayed ability; it then goes on the stack.
    pub(crate) fn choose_trigger_event(&mut self, index: u32, which: u32) -> Next {
        self.apply_events(alloc::vec![(Cause::Procedure, Event::TriggerEventChosen { index, which }, None)]);
        self.put_trigger(index)
    }

    fn drop_trigger(&self, index: u32) -> Frame {
        crate::events::propose(Cause::Procedure, alloc::vec![Event::TriggerStacked { index }])
    }
}

impl Game {
    /// How many events of this turn, up to and including the one at `upto` in the log, match a
    /// trigger pattern for this listener (`:nth`: "your second spell each turn"); objects that
    /// have since changed zones are read as they last existed.
    fn nth_of_turn(&self, pattern: &EventPattern, opts: &TriggerOpts, ctx: Ctx, env: &[Value], upto: usize) -> u32 {
        let log = self.state.log();
        let start =
            log[..upto].iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
        // "Their second spell each turn", "an opponent loses life for the first time": counted for
        // each player, the one who acted or to whom it happened (found by conversion agents: Kraum
        // counted all opponents' spells together).
        let actor = |i: usize| -> Option<PlayerId> {
            match &log[i].env.event {
                Event::Draw { player, .. }
                | Event::LifeGain { player, .. }
                | Event::LifeLoss { player, .. }
                | Event::PutPlayerCounters { player, .. }
                | Event::CreateTokens { controller: player, .. } => Some(*player),
                Event::KeywordAction { player, .. } if pattern.object.is_none() => Some(*player),
                Event::Cast { spell } => log[..i].iter().rev().find_map(|e| match e.env.event {
                    Event::Move { new: Some(n), to: Zone::Stack, controller, .. } if n == *spell => controller,
                    _ => None,
                }),
                _ => None,
            }
        };
        let who = actor(upto);
        // 121.1: "the first card you draw each turn" is the first of all of them, whatever `:card` asks.
        let any_card = (pattern.kind == EventKind::Draw && pattern.object.is_some()).then(|| EventPattern {
            object: None,
            object_pred: None,
            ..pattern.clone()
        });
        let pattern = any_card.as_ref().unwrap_or(pattern);
        // 603.2c: simultaneous events are one time for "one or more", and for "is dealt damage"
        // (one event for each recipient, as `match_triggers` counts them).
        let per_recipient = pattern.kind == EventKind::Damage && pattern.source.is_none();
        let mut times: Vec<(crate::ids::BatchId, Option<DamageTarget>)> = Vec::new();
        let mut n = 0;
        for (i, e) in log.iter().enumerate().take(upto + 1).skip(start) {
            if actor(i) != who || self.count_turn_matches(pattern, ctx, env, i, i + 1) == 0 {
                continue;
            }
            let key = match &e.env.event {
                _ if opts.per_batch => Some((e.env.batch, None)),
                Event::Damage { to, .. } if per_recipient => Some((e.env.batch, Some(*to))),
                _ => None,
            };
            match key {
                Some(k) if times.contains(&k) => {}
                k => {
                    times.extend(k);
                    n += 1;
                }
            }
        }
        n
    }
}

/// The amount an event is about (counters, damage, life, mana, tokens), 1 for one of none.
fn event_amount(e: &Event) -> i64 {
    match e {
        Event::PutCounters { amount, .. }
        | Event::PutPlayerCounters { amount, .. }
        | Event::RemoveCounters { amount, .. }
        | Event::Damage { amount, .. }
        | Event::LifeGain { amount, .. }
        | Event::LifeLoss { amount, .. }
        | Event::AddMana { amount, .. } => i64::from(*amount),
        Event::CreateTokens { count, plus, .. } => i64::from(crate::events::token_count(*count, plus)),
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Position;
    use crate::events::{DamageTarget, LossReason};
    use crate::protocol::TargetChoice;
    use crate::state::{Step, Zone};
    use alloc::sync::Arc;
    use tcg_ir::CardDef;
    use tcg_ir::CardType;

    /// Every kind a trigger can name matches a sample event of that kind with an otherwise
    /// unconstrained pattern. Catches a kind with no case in `trigger_matches`.
    #[test]
    fn every_triggerable_kind_can_match() {
        let forest = CardDef {
            name: "Forest".into(),
            oracle_id: None,
            mana_cost: None,
            supertypes: alloc::vec![tcg_ir::Supertype::Basic],
            types: alloc::vec![CardType::Land],
            subtypes: alloc::vec!["forest".into()],
            power: None,
            toughness: None,
            colors: Vec::new(),
            loyalty: None,
            abilities: Vec::new(),
            back: None,
            adventure: None,
            prototype: None,
            bestow: None,
            prepare: None,
            modal: false,
            halves: Vec::new(),
        };
        let db = Arc::new(crate::db::CardDb::new(alloc::vec![forest]).unwrap());
        let deck = alloc::vec![crate::db::CardId(0); 30];
        let side = || crate::setup::PlayerSetup {
            deck: deck.clone(),
            battlefield: alloc::vec![crate::db::CardId(0)],
            hand: Vec::new(),
            graveyard: Vec::new(),
            exile: Vec::new(),
            commanders: Vec::new(),
        };
        let setup = crate::setup::Setup {
            players: alloc::vec![side(), side()],
            seed: 3,
            limits: crate::setup::Limits::default(),
            options: crate::setup::Options::default(),
        };
        let g = Game::new(db, setup).unwrap();
        let o = g.state.player(PlayerId(0)).library[0];
        let q = g.state.player(PlayerId(1)).library[0];
        let p = PlayerId(0);
        // 122.6: counters are put on a permanent.
        let permanent = g.state.battlefield()[0];
        let all = [
            EventKind::Draw,
            EventKind::Move,
            EventKind::Damage,
            EventKind::LifeGain,
            EventKind::LifeLoss,
            EventKind::LoseGame,
            EventKind::WinGame,
            EventKind::StepBegan,
            EventKind::AttackerDeclared,
            EventKind::BlockerDeclared,
            EventKind::BlockedBy,
            EventKind::AttackerBlocked,
            EventKind::AttackerUnblocked,
            EventKind::Blocks,
            EventKind::State,
            EventKind::ControlLost,
            EventKind::Unattached,
            EventKind::Cast,
            EventKind::Activated,
            EventKind::SpellCopied,
            EventKind::Untap,
            EventKind::Tap,
            EventKind::AddMana,
            EventKind::ControlChanged,
            EventKind::PutCounters,
            EventKind::PutPlayerCounters,
            EventKind::RemoveCounters,
            EventKind::CreateTokens,
            EventKind::BecomesTarget,
            EventKind::DayNight,
        ];
        for k in all {
            let sample = match k {
                EventKind::Draw => Event::Draw { player: p, card: Some(o) },
                EventKind::Move => Event::Move {
                    object: o,
                    card: None,
                    from: Zone::Library,
                    to: Zone::Hand,
                    position: Position::Top,
                    tapped: false,
                    controller: None,
                    new: Some(q), // applied moves name the new object
                },
                EventKind::Damage => Event::Damage {
                    source: o,
                    to: DamageTarget::Player(p),
                    amount: 1,
                    combat: false,
                    deathtouch: false,
                    wither: false,
                    infect: false,
                    unpreventable: false,
                },
                EventKind::LifeGain => Event::LifeGain { player: p, amount: 1 },
                EventKind::LifeLoss => Event::LifeLoss { player: p, amount: 1 },
                EventKind::LoseGame => Event::LoseGame { player: p, reason: LossReason::Life },
                EventKind::StepBegan => Event::StepBegan { step: Step::Upkeep },
                EventKind::AttackerDeclared => Event::AttackerDeclared { attacker: o, defender: p, planeswalker: None },
                EventKind::BlockerDeclared | EventKind::BlockedBy => Event::BlockerDeclared { blocker: o, attacker: q },
                EventKind::AttackerBlocked => Event::AttackerBlocked { attacker: o },
                EventKind::AttackerUnblocked => Event::AttackerUnblocked { attacker: o },
                EventKind::Blocks => Event::Blocks { blocker: o },
                EventKind::ControlLost | EventKind::ControlChanged => {
                    Event::ControlChanged { object: o, from: p, to: PlayerId(1) }
                }
                EventKind::Unattached => Event::Unattach { object: o, from: q },
                EventKind::Cast => Event::Cast { spell: o },
                EventKind::SpellCopied => Event::CopySpell { original: q, controller: p, object: Some(o) },
                EventKind::Untap => Event::Untap { object: o },
                EventKind::DoorUnlocked => Event::Unlock { object: o, half: 0, door: crate::db::CardId(0) },
                EventKind::Plotted => Event::Plot { object: o },
                EventKind::DayNight => {
                    Event::DayNight { to: crate::state::DayNight::Night, from: Some(crate::state::DayNight::Day) }
                }
                EventKind::KeywordAction => {
                    Event::KeywordAction { player: p, action: "scry".into(), object: None, with: None }
                }
                EventKind::TurnedFaceUp => Event::TurnFace {
                    object: o,
                    down: false,
                    known: crate::ids::PlayerSet::all(2),
                    how: crate::state::FaceDown::Plain,
                },
                EventKind::Tap => Event::Tap { object: o },
                EventKind::AddMana => {
                    Event::AddMana { player: p, color: 0, amount: 1, source: None, only: None, until: None }
                }
                EventKind::PutCounters => {
                    Event::PutCounters { object: permanent, kind: "+1/+1".into(), amount: 1, by: Some(p) }
                }
                EventKind::PutPlayerCounters => {
                    Event::PutPlayerCounters { player: p, kind: "energy".into(), amount: 1, by: Some(p) }
                }
                EventKind::RemoveCounters => Event::RemoveCounters { object: o, kind: "time".into(), amount: 1 },
                EventKind::CreateTokens => Event::CreateTokens {
                    card: crate::db::CardId(0),
                    controller: p,
                    count: 1,
                    tapped: false,
                    attacking: Vec::new(),
                    pt: None,
                    counters: None,
                    created: Vec::new(),
                    copy: None,
                    plus: Vec::new(),
                },
                EventKind::BecomesTarget => Event::BecameTarget { object: q, slot: 0, target: TargetChoice::Object(o) },
                // Not matched against events: state triggers are checked by the kernel (603.8),
                // and a win can't trigger.
                EventKind::State | EventKind::WinGame => continue,
                // Needs an ability on the stack (its stack data names the source): matched in the
                // harness's `activates_*` tests instead.
                EventKind::Activated => {
                    assert!(triggerable(k));
                    continue;
                }
            };
            assert!(triggerable(k), "{k:?}");
            let ctx = Ctx { this: o, you: p, it: None };
            let mut env = Vec::new();
            assert!(
                g.trigger_matches(
                    &EventPattern::new(k),
                    ctx,
                    &mut env,
                    Cause::Effect,
                    &sample,
                    Seen::Live(&BTreeMap::new())
                ),
                "a {k:?} pattern never matches a {k:?} event"
            );
        }
    }
}
