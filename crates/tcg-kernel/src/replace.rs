//! The `Propose` frame: one batch of simultaneous events through the replacement step
//! (v0.5 §5.3.2 step 1), then applied.
//!
//! For each proposed event, in order:
//! - `Forbid` rules (101.2) drop it, before the first replacement and after each one (D2);
//! - the applicable replacement and prevention rules are found (for an entering permanent,
//!   against the hypothetical projection, 614.12); a rule applies at most once to an event and
//!   its descendants (614.5: `applied` is inherited down the rewrite tree, S2);
//! - if more than one applies, the affected player (or the affected object's controller)
//!   chooses (616.1); "you may" replacements ask first (614.1);
//! - a modification rewrites the event, which is examined again (616.1f, 616.2); prevention
//!   removes it (615); an `instead` program runs in its place (614.1a), and the events it proposes
//!   inherit the lineage and the applied rules.
//!
//! Damage adds its result events (120.3) to the batch; they go through the same step. A used-up
//! effect (615.7, 701.19a) ends as it applies.
//!
//! Deviation, recorded: the events an `instead` program proposes are applied as their own
//! batches, before the rest of the replaced event's batch (v0.5 §5.3.2 keeps them in it). No
//! catalog card distinguishes the two yet.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use tcg_ir::{Change, EventKind, EventPattern, PatCause, ReplaceAction, Rule};

use crate::chars::{EventRule, RuleKey};
use crate::event::{Cause, DamageTarget, Event, LossReason, Position};
use crate::frames::{Frame, Next};
use crate::game::Game;
use crate::ids::{EventId, ObjectId, PlayerId};
use crate::interp::{Prog, ProgFrame, zone_of};
use crate::protocol::{DecisionKind, Reason, Response};
use crate::state::Zone;
use crate::value::Value;

/// What a replacement program's events inherit from the event it replaced (614.5).
#[derive(Clone, Debug)]
pub(crate) struct Inherit {
    pub lineage: EventId,
    pub applied: Vec<RuleKey>,
    /// The replaced event's cause: a discard, cycling or sacrifice moved elsewhere instead is
    /// still that action (701.9a, 701.21a; census r3: a discard exiled instead triggered no
    /// "whenever you discard"). A destruction replaced isn't a destruction (701.8a).
    pub cause: Cause,
}

/// A proposed event on its way through the replacement step.
#[derive(Clone, Debug)]
struct Pend {
    event: Event,
    cause: Cause,
    /// `None`: the event is its own lineage.
    lineage: Option<EventId>,
    applied: Vec<RuleKey>,
    /// 903.9b: its owner has been asked about the command zone for this event.
    commander_asked: bool,
    /// 303.4f: what this Aura will enchant has been settled for this event.
    aura_asked: bool,
}

#[derive(Clone, Debug)]
enum Wait {
    /// 616.1: the decider picks one of these for the first queued event.
    Choose(Vec<(EventRule, Vec<Value>)>),
    /// 614.1: whether to apply this optional replacement.
    May(Box<(EventRule, Vec<Value>)>),
    /// 903.9b: whether to put this commander into the command zone instead.
    Commander,
    /// 303.4f: what this Aura entering the battlefield will enchant.
    Aura(ObjectId),
}

#[derive(Clone, Debug)]
pub(crate) struct ProposeFrame {
    queue: Vec<Pend>,
    done: Vec<Pend>,
    wait: Option<Wait>,
    /// 615.5: the additional effects of preventions applied to this batch, not yet run.
    after: Vec<Additional>,
}

/// 615.5: one prevention effect's additional effect. The effect is applied once to all the
/// simultaneous damage it prevents (615.13; Phantom Wurm ruling), so it is run once, with the
/// batch's totals, after the batch's last damage event. Damage to another recipient, or from
/// another source where the pattern binds the source, is its own application.
#[derive(Clone, Debug)]
struct Additional {
    rule: EventRule,
    to: DamageTarget,
    source: Option<ObjectId>,
    env: Vec<Value>,
    prevented: u32,
    amount: u32,
}

impl ProposeFrame {
    pub fn new(cause: Cause, events: Vec<Event>, inherit: Option<&Inherit>) -> ProposeFrame {
        let queue = events
            .into_iter()
            .map(|event| Pend {
                event,
                cause,
                lineage: inherit.map(|i| i.lineage),
                applied: inherit.map(|i| i.applied.clone()).unwrap_or_default(),
                commander_asked: false,
                aura_asked: false,
            })
            .collect();
        ProposeFrame { queue, done: Vec::new(), wait: None, after: Vec::new() }
    }

    /// A batch whose events have different causes (state-based actions, 704.3).
    pub fn mixed(events: Vec<(Cause, Event)>) -> ProposeFrame {
        let queue = events
            .into_iter()
            .map(|(cause, event)| Pend {
                event,
                cause,
                lineage: None,
                applied: Vec::new(),
                commander_asked: false,
                aura_asked: false,
            })
            .collect();
        ProposeFrame { queue, done: Vec::new(), wait: None, after: Vec::new() }
    }
}

impl ProposeFrame {
    /// The first event doesn't happen; nor do the companions of a move onto the battlefield (its
    /// counters, what it would be attached to, its attack: 122.6, 303.4f, 508.4).
    fn drop_first(&mut self, g: &Game) {
        if let Event::Move { object: o, to: Zone::Battlefield, .. } = self.queue.remove(0).event
            && g.state.object(o).is_none_or(|x| x.zone != Zone::Battlefield)
        {
            let with = |p: &Pend| {
                matches!(p.event,
                    Event::PutCounters { object, .. }
                    | Event::Attach { object, .. }
                    | Event::AttachPlayer { object, .. }
                    | Event::JoinCombat { object, .. }
                    | Event::Prepare { object, .. }
                    | Event::Unlock { object, .. } if object == o)
            };
            self.queue.retain(|p| !with(p));
            self.done.retain(|p| !with(p));
        }
    }
}

pub(crate) fn propose(cause: Cause, events: Vec<Event>) -> Frame {
    Frame::Propose(Box::new(ProposeFrame::new(cause, events, None)))
}

impl Game {
    /// An event that can't happen to what it's about: a move of an object that is gone, or of a
    /// token that has left the battlefield (111.8; a copy is cast from where it is, 707.12); 702.26b:
    /// anything to a phased-out permanent.
    fn impossible(&self, e: &Event, cause: Cause) -> bool {
        if let Event::Move { object, .. } = e {
            let Some(o) = self.state.object(*object) else { return true };
            if o.token && cause != Cause::Cast && !matches!(o.zone, Zone::Battlefield | Zone::Staging | Zone::Stack) {
                return true;
            }
        }
        if self.state.phased().is_empty() {
            return false;
        }
        match e {
            Event::Attach { object, to, .. } => self.state.phased_out(*object) || self.state.phased_out(*to),
            Event::Move { object, .. }
            | Event::Tap { object }
            | Event::Untap { object }
            | Event::Damage { to: DamageTarget::Object(object), .. }
            | Event::PutCounters { object, .. }
            | Event::RemoveCounters { object, .. }
            | Event::TurnFace { object, .. }
            | Event::Transform { object }
            | Event::AttachPlayer { object, .. }
            | Event::Unattach { object, .. }
            | Event::Designate { object, .. }
            | Event::Prepare { object, .. }
            | Event::Unprepare { object }
            | Event::Unlock { object, .. }
            | Event::Saddle { object, .. }
            | Event::RemovedFromCombat { object } => self.state.phased_out(*object),
            _ => false,
        }
    }

    /// 119.7, 119.8: a player's life total can't change.
    pub(crate) fn life_cant_change(&self, p: PlayerId) -> bool {
        self.legal_mods(crate::chars::Subject::Player(p)).iter().any(|(m, _)| *m == tcg_ir::Mod::LifeCantChange)
    }

    /// 119.4, 119.8, 118.3: whether `p` can't pay life as a cost (their life can't change, or a
    /// rule forbids paying life for costs, Angel of Jubilation).
    pub(crate) fn cant_pay_life(&self, p: PlayerId) -> bool {
        self.legal_mods(crate::chars::Subject::Player(p))
            .iter()
            .any(|(m, _)| matches!(m, tcg_ir::Mod::LifeCantChange | tcg_ir::Mod::CantPayLifeForCosts))
    }

    /// 118.3: whether `p` can't sacrifice `o` as a cost.
    pub(crate) fn sac_forbidden(&self, p: PlayerId, o: ObjectId) -> bool {
        self.legal_mods_env(crate::chars::Subject::Player(p))
            .iter()
            .any(|(m, ctx, env)| matches!(m, tcg_ir::Mod::CantSacrificeForCosts(q) if self.matches(*ctx, env, o, q)))
    }

    pub(crate) fn step_propose(&mut self, mut f: Box<ProposeFrame>) -> Next {
        loop {
            if self.state.outcome().is_some() {
                return Next::Pop;
            }
            if !f.after.is_empty() && !f.queue.iter().any(|p| matches!(p.event, Event::Damage { .. })) {
                let a = f.after.remove(0);
                let pf = self.additional_effect(a);
                return Next::Call(Frame::Propose(f), Frame::Program(Box::new(pf)));
            }
            if f.queue.is_empty() {
                let done = core::mem::take(&mut f.done);
                if !done.is_empty() {
                    self.apply_events(done.into_iter().map(|p| (p.cause, p.event, p.lineage)).collect());
                }
                // 605.4a: triggered mana abilities resolve immediately, where they triggered.
                if !self.immediate.is_empty() && self.state.outcome().is_none() {
                    let pf = self.immediate.remove(0);
                    return Next::Call(Frame::Propose(f), Frame::Program(Box::new(pf)));
                }
                // Step 4: 610.3 returns are proposed immediately, as their own batch.
                let follow = core::mem::take(&mut self.follow_up);
                if !follow.is_empty() && self.state.outcome().is_none() {
                    return Next::Then(propose(Cause::Procedure, follow));
                }
                return Next::Pop;
            }
            if self.impossible(&f.queue[0].event, f.queue[0].cause) {
                f.drop_first(self);
                continue;
            }
            // 303.4f: an Aura entering the battlefield other than by resolving as an Aura spell: the
            // player putting it there chooses what it will enchant (not targeted); 303.4g: with
            // nothing it could enchant, it stays where it is (found by XMage's AttachmentTest:
            // Replenish returned an Aura with nothing to enchant, and its enters trigger fired).
            if let Event::Move { object, to: Zone::Battlefield, controller, .. } = f.queue[0].event
                && !f.queue[0].aura_asked
                && let Some(o) = self.state.object(object).cloned()
                // (A resolving Aura spell attaches to its target, 303.4f's exception.)
                && !(o.zone == Zone::Stack && f.queue[0].cause == Cause::Resolve)
                && let card = self.face_card(object)
                && self.db.def(card).subtypes.iter().any(|s| s == "aura")
            {
                f.queue[0].aura_asked = true;
                let preset = f.queue.iter().chain(f.done.iter()).any(|p| {
                    matches!(p.event, Event::Attach { object: a, .. } | Event::AttachPlayer { object: a, .. } if a == object)
                });
                if let Some(t) = self.aura_targets(card).first() {
                    let you = controller.unwrap_or(o.owner);
                    let ctx = crate::interp::Ctx { this: object, you, it: None };
                    let cands: Vec<crate::protocol::TargetChoice> = {
                        use crate::protocol::TargetChoice;
                        let mut v = Vec::new();
                        match &t.from {
                            tcg_ir::Expr::PlayersOrObjects { players, objects } => {
                                if *players {
                                    v.extend(
                                        self.state
                                            .turn_order_from(self.state.active())
                                            .into_iter()
                                            .map(TargetChoice::Player),
                                    );
                                }
                                v.extend(self.eval(ctx, &[], objects).objects().into_iter().map(TargetChoice::Object));
                            }
                            e => match self.eval(ctx, &[], e) {
                                Value::Players(ps) => v.extend(ps.into_iter().map(TargetChoice::Player)),
                                x => v.extend(x.objects().into_iter().map(TargetChoice::Object)),
                            },
                        }
                        // 702.16c: not something with protection from it.
                        v.retain(|c| match c {
                            TargetChoice::Object(x) => !self
                                .legal_mods_env(crate::chars::Subject::Object(*x))
                                .iter()
                                .any(|(m, mctx, menv)| matches!(m, tcg_ir::Mod::Protection(p) if self.matches(*mctx, menv, object, p))),
                            TargetChoice::Player(_) => true,
                        });
                        v
                    };
                    let objs: Vec<ObjectId> = cands
                        .iter()
                        .filter_map(|c| match c {
                            crate::protocol::TargetChoice::Object(x) => Some(*x),
                            _ => None,
                        })
                        .collect();
                    let players: Vec<PlayerId> = cands
                        .iter()
                        .filter_map(|c| match c {
                            crate::protocol::TargetChoice::Player(p) => Some(*p),
                            _ => None,
                        })
                        .collect();
                    // 303.4i: put onto the battlefield attached to something it can't legally
                    // enchant, it doesn't enter: as with nothing to enchant (303.4g). (A target
                    // entering in the same event can't be judged yet: left to 704.5m.)
                    let preset_illegal = preset && {
                        let attached = f.queue.iter().chain(f.done.iter()).find_map(|p| match p.event {
                            Event::Attach { object: a, to, .. } if a == object => {
                                Some(crate::protocol::TargetChoice::Object(to))
                            }
                            Event::AttachPlayer { object: a, to } if a == object => {
                                Some(crate::protocol::TargetChoice::Player(to))
                            }
                            _ => None,
                        });
                        let entering = |x: ObjectId| {
                            f.queue.iter().chain(f.done.iter()).any(
                                |p| matches!(p.event, Event::Move { object: m, to: Zone::Battlefield, .. } if m == x),
                            )
                        };
                        attached.is_some_and(|a| {
                            !cands.contains(&a) && !matches!(a, crate::protocol::TargetChoice::Object(x) if entering(x))
                        })
                    };
                    if preset && !preset_illegal {
                        continue;
                    }
                    if preset_illegal {
                        f.queue.retain(|p| {
                            !matches!(p.event, Event::Attach { object: a, .. } | Event::AttachPlayer { object: a, .. } if a == object)
                        });
                        f.done.retain(|p| {
                            !matches!(p.event, Event::Attach { object: a, .. } | Event::AttachPlayer { object: a, .. } if a == object)
                        });
                    }
                    if preset_illegal || (objs.is_empty() && players.is_empty()) {
                        // 303.4g: it stays in its zone; from the stack it goes to its owner's
                        // graveyard instead; a token isn't created.
                        match o.zone {
                            Zone::Stack => {
                                if let Event::Move { to, .. } = &mut f.queue[0].event {
                                    *to = Zone::Graveyard;
                                }
                            }
                            Zone::Staging => f.queue[0].event = Event::CeaseToExist { object },
                            _ => f.drop_first(self),
                        }
                        continue;
                    }
                    // One possibility: no choice to make.
                    if objs.len() + players.len() == 1 {
                        let e = match (objs.first(), players.first()) {
                            (Some(&to), _) => Event::Attach { object, to, from: None },
                            (None, Some(&to)) => Event::AttachPlayer { object, to },
                            _ => unreachable!(),
                        };
                        let cause = f.queue[0].cause;
                        f.queue.insert(
                            1,
                            Pend {
                                event: e,
                                cause,
                                lineage: None,
                                applied: Vec::new(),
                                commander_asked: false,
                                aura_asked: false,
                            },
                        );
                        continue;
                    }
                    f.wait = Some(Wait::Aura(object));
                    let kind = if objs.is_empty() {
                        DecisionKind::ChoosePlayer { reason: Reason::Effect, among: players }
                    } else {
                        DecisionKind::ChooseObject { reason: Reason::Effect, from: objs, remaining: 1, can_stop: false }
                    };
                    return Next::Ask(Frame::Propose(f), you, kind);
                }
            }
            // 903.9b: a commander that would be put into its owner's hand or library may be put
            // into the command zone instead: its owner chooses (this may apply again to the same
            // event after other replacements, an exception to 614.5).
            if let Event::Move { object, to: Zone::Hand | Zone::Library, .. } = f.queue[0].event
                && !f.queue[0].commander_asked
                && let Some(owner) = self.state.commander_of(object)
                && self.state.object(object).is_some_and(|o| o.zone != Zone::Command)
            {
                f.queue[0].commander_asked = true;
                f.wait = Some(Wait::Commander);
                return Next::Ask(
                    Frame::Propose(f),
                    owner,
                    DecisionKind::YesNo { reason: Reason::CommandZone(object) },
                );
            }
            // 615.12: while "damage can't be prevented" applies, no prevention effect applies to it.
            if let Event::Damage { unpreventable, .. } = &mut f.queue[0].event
                && !*unpreventable
                && (0..self.state.players()).any(|p| {
                    self.legal_mods(crate::chars::Subject::Player(PlayerId(p)))
                        .iter()
                        .any(|(m, _)| *m == tcg_ir::Mod::DamageCantBePrevented)
                })
            {
                *unpreventable = true;
            }
            // 702.34a: a spell cast with flashback is exiled instead of going anywhere else.
            if let Event::Move { object, to, .. } = &mut f.queue[0].event
                && *to != Zone::Exile
                && self.state.object(*object).is_some_and(|o| o.zone == Zone::Stack)
                && self.state.stack_data(*object).is_some_and(|d| d.flashback)
            {
                *to = Zone::Exile;
            }
            // 702.16e: damage to a player with protection from everything, or to an object with
            // protection from its source, is prevented (unless it can't be, 615.12).
            if let Event::Damage { source, to, unpreventable: false, .. } = f.queue[0].event {
                let prevented = match to {
                    DamageTarget::Player(p) => self.protected(p),
                    DamageTarget::Object(o) => self.legal_mods_env(crate::chars::Subject::Object(o)).iter().any(
                        |(m, ctx, env)| matches!(m, tcg_ir::Mod::Protection(p) if self.matches(*ctx, env, source, p)),
                    ),
                };
                if prevented {
                    f.queue.remove(0);
                    continue;
                }
            }
            // 702.12b: an indestructible permanent isn't destroyed.
            if let Event::Move { object, .. } = f.queue[0].event
                && matches!(f.queue[0].cause, Cause::Destroy | Cause::DestroyNoRegen)
                && self.has_mod(object, &tcg_ir::Mod::Indestructible)
            {
                f.queue.remove(0);
                continue;
            }
            let pend = &f.queue[0];
            if self.forbidden(&pend.event, pend.cause) {
                f.drop_first(self);
                continue;
            }
            // 122.1d: a permanent with a stun counter that would become untapped has one stun
            // counter removed instead (after prohibitions: one that couldn't untap anyway keeps it).
            if let Event::Untap { object } = f.queue[0].event
                && self.state.object(object).is_some_and(|o| o.counters.iter().any(|(k, n)| k == "stun" && *n > 0))
            {
                f.queue[0].event =
                    Event::RemoveCounters { object, kind: alloc::string::String::from("stun"), amount: 1 };
            }
            let pend = &f.queue[0];
            let mut cands = self.replacements(pend, pend.cause);
            match cands.len() {
                0 => {
                    let p = f.queue.remove(0);
                    // 120.3: damage's results join the batch and go through this step too.
                    let mut results = self.damage_results(&p.event);
                    // 306.5b: a planeswalker enters with loyalty counters (a replaceable companion).
                    // 712.11a: entering transformed, the back face's (Grist; found by XMage: it read
                    // the front's, none, and the planeswalker died).
                    if let Event::Move { object, to: Zone::Battlefield, .. } = p.event
                        && let Some(loyalty) = self.state.object(object).and_then(|o| {
                            let face = if self.state.enters_transformed(object) {
                                self.db.back_of(o.card).unwrap_or(o.card)
                            } else {
                                o.card
                            };
                            self.db.def(face).loyalty
                        })
                        && loyalty > 0
                    {
                        results.push(Event::PutCounters {
                            object,
                            kind: alloc::string::String::from("loyalty"),
                            amount: loyalty as u32,
                        });
                    }
                    let cause = p.cause;
                    f.done.push(p);
                    for (i, r) in results.into_iter().enumerate() {
                        f.queue.insert(
                            i,
                            Pend {
                                event: r,
                                cause,
                                lineage: None,
                                applied: Vec::new(),
                                commander_asked: false,
                                aura_asked: false,
                            },
                        );
                    }
                }
                1 => {
                    let (rule, env) = cands.remove(0);
                    if let Some(n) = self.ask_may(&mut f, rule, env) {
                        return n;
                    }
                }
                _ => {
                    let decider = self.affected(&f.queue[0].event);
                    let sources: Vec<ObjectId> = cands.iter().map(|(r, _)| r.ctx.this).collect();
                    let max = cands.len() as u32 - 1;
                    f.wait = Some(Wait::Choose(cands));
                    let kind = DecisionKind::ChooseNumber { reason: Reason::Replacement { sources }, min: 0, max };
                    return Next::Ask(Frame::Propose(f), decider, kind);
                }
            }
        }
    }

    pub(crate) fn handle_propose(&mut self, mut f: Box<ProposeFrame>, r: Response) -> Next {
        match (f.wait.take(), r) {
            (Some(Wait::Choose(mut cands)), Response::Number(i)) => {
                let (rule, env) = cands.swap_remove(i as usize);
                self.ask_may(&mut f, rule, env).unwrap_or(Next::Keep(Frame::Propose(f)))
            }
            (Some(Wait::May(b)), Response::Bool(yes)) => {
                let (rule, env) = *b;
                if yes {
                    self.replace_first(&mut f, rule, env).unwrap_or(Next::Keep(Frame::Propose(f)))
                } else {
                    // Declined: it doesn't apply to this event again (614.5).
                    f.queue[0].applied.push(rule.key);
                    Next::Keep(Frame::Propose(f))
                }
            }
            (Some(Wait::Commander), Response::Bool(yes)) => {
                if yes && let Event::Move { to, position, .. } = &mut f.queue[0].event {
                    *to = Zone::Command;
                    *position = Position::Top;
                }
                Next::Keep(Frame::Propose(f))
            }
            // 303.4f: attached as it enters (a companion event after the move).
            (Some(Wait::Aura(object)), r) => {
                let e = match r {
                    Response::Object(to) => Event::Attach { object, to, from: None },
                    Response::Player(to) => Event::AttachPlayer { object, to },
                    r => unreachable!("an Aura's choice {r:?}"),
                };
                let cause = f.queue[0].cause;
                f.queue.insert(
                    1,
                    Pend {
                        event: e,
                        cause,
                        lineage: None,
                        applied: Vec::new(),
                        commander_asked: false,
                        aura_asked: false,
                    },
                );
                Next::Keep(Frame::Propose(f))
            }
            (w, r) => unreachable!("propose response {r:?} while waiting for {w:?}"),
        }
    }

    /// An optional replacement asks its player first; otherwise it applies now.
    fn ask_may(&mut self, f: &mut Box<ProposeFrame>, rule: EventRule, env: Vec<Value>) -> Option<Next> {
        if let Rule::Replace { optional: Some(who), .. } = &rule.rule {
            let who = self.eval(rule.ctx, &env, who).players().first().copied().unwrap_or(rule.ctx.you);
            f.wait = Some(Wait::May(Box::new((rule, env))));
            return Some(Next::Ask(Frame::Propose(f.clone()), who, DecisionKind::YesNo { reason: Reason::May }));
        }
        self.replace_first(f, rule, env)
    }

    /// Apply a replacement to the first queued event.
    fn replace_first(&mut self, f: &mut Box<ProposeFrame>, rule: EventRule, env: Vec<Value>) -> Option<Next> {
        let Rule::Replace { action, .. } = &rule.rule else { unreachable!("a replacement") };
        let next_time = rule.effect().and_then(|id| {
            self.state
                .effects()
                .iter()
                .find(|e| e.id == id && matches!(e.duration, tcg_ir::Duration::NextTime { .. }))
                .map(|e| (id, e.used))
        });
        // 615.7: "prevent the next N damage" is a shield used up across damage events.
        if let (Some((id, used)), ReplaceAction::Prevent(Some(n))) = (next_time, action)
            && !matches!(f.queue[0].event, Event::Damage { unpreventable: true, .. })
        {
            // 614.5: it applies once to this event.
            let lineage = f.queue[0].lineage.unwrap_or_else(|| self.state.new_lineage());
            f.queue[0].lineage = Some(lineage);
            f.queue[0].applied.push(rule.key);
            let n = self.eval(rule.ctx, &env, n).int().max(0) as u32;
            let left = n.saturating_sub(used);
            if let Event::Damage { amount, .. } = &mut f.queue[0].event {
                let prevented = left.min(*amount);
                *amount -= prevented;
                let mut events = vec![(Cause::Procedure, Event::ShieldUsed { id, amount: prevented }, None)];
                if prevented >= left {
                    events.push((Cause::Procedure, Event::EndEffect { id }, None));
                }
                self.apply_events(events);
            }
            if matches!(f.queue[0].event, Event::Damage { amount: 0, .. }) {
                f.queue.remove(0);
            }
            return None;
        }
        // A used-up effect ends as it applies (701.19a: a regeneration shield).
        if let Some((id, _)) = next_time {
            self.apply_events(vec![(Cause::Procedure, Event::EndEffect { id }, None)]);
        }
        let lineage = match f.queue[0].lineage {
            Some(l) => l,
            None => self.state.new_lineage(),
        };
        let pend = &mut f.queue[0];
        pend.lineage = Some(lineage);
        pend.applied.push(rule.key);
        match action {
            ReplaceAction::Modify(changes) => {
                for c in changes {
                    let amount = match c {
                        Change::Amount(e) | Change::WithCounters(_, e) => {
                            self.eval(rule.ctx, &env, e).int().max(0) as u32
                        }
                        _ => 0,
                    };
                    // 614.1: redirection.
                    if let Change::DamageToPlayer(e) = c {
                        let who = self.eval(rule.ctx, &env, e).players().first().copied();
                        if let (Event::Damage { to, .. }, Some(p)) = (&mut f.queue[0].event, who) {
                            *to = DamageTarget::Player(p);
                        }
                        continue;
                    }
                    // 723.3a: "enters prepared": a companion Prepare in the same batch (applied to the
                    // object it becomes, after the move).
                    if let (Event::Move { object, .. }, Change::Prepared) = (&f.queue[0].event, c) {
                        let face = self.state.object(*object).and_then(|o| self.db.prepare_of(o.card));
                        if let Some(face) = face {
                            let companion = Event::Prepare { object: *object, face, copy: None };
                            let cause = f.queue[0].cause;
                            f.queue.insert(
                                1,
                                Pend {
                                    event: companion,
                                    cause,
                                    lineage: None,
                                    applied: Vec::new(),
                                    commander_asked: false,
                                    aura_asked: false,
                                },
                            );
                        }
                        continue;
                    }
                    // 122.6, S5: a companion event in the same batch, through this step too.
                    if let (Event::Move { object, .. }, Change::WithCounters(kind, _)) = (&f.queue[0].event, c) {
                        if amount > 0 {
                            let companion = Event::PutCounters { object: *object, kind: kind.clone(), amount };
                            let cause = f.queue[0].cause;
                            f.queue.insert(
                                1,
                                Pend {
                                    event: companion,
                                    cause,
                                    lineage: None,
                                    applied: Vec::new(),
                                    commander_asked: false,
                                    aura_asked: false,
                                },
                            );
                        }
                        continue;
                    }
                    match (&mut f.queue[0].event, c) {
                        (Event::Move { to, position, .. }, Change::To(z, place)) => {
                            *to = zone_of(*z);
                            *position = if *place == tcg_ir::Place::Bottom { Position::Bottom } else { Position::Top };
                        }
                        (Event::Move { tapped, .. }, Change::Tapped) => *tapped = true,
                        (
                            Event::Damage { amount: a, .. }
                            | Event::LifeGain { amount: a, .. }
                            | Event::LifeLoss { amount: a, .. }
                            | Event::AddMana { amount: a, .. }
                            | Event::PutCounters { amount: a, .. }
                            | Event::PutPlayerCounters { amount: a, .. }
                            | Event::CreateTokens { count: a, .. },
                            Change::Amount(_),
                        ) => *a = amount,
                        _ => {}
                    }
                }
                // 120.8, 119.8 analog: nothing happens with an amount of zero.
                if matches!(
                    f.queue[0].event,
                    Event::Damage { amount: 0, .. }
                        | Event::LifeGain { amount: 0, .. }
                        | Event::LifeLoss { amount: 0, .. }
                        | Event::PutCounters { amount: 0, .. }
                        | Event::PutPlayerCounters { amount: 0, .. }
                        | Event::CreateTokens { count: 0, .. }
                ) {
                    f.queue.remove(0);
                }
                None
            }
            // 615.12: damage that can't be prevented.
            ReplaceAction::Prevent(_) if matches!(f.queue[0].event, Event::Damage { unpreventable: true, .. }) => None,
            // 615.5: the prevention, then the additional effect immediately afterward; 615.12:
            // with damage that can't be prevented, none is, but the additional effect happens.
            // It is run after the batch's last damage event, once (`Additional`).
            ReplaceAction::PreventThen(up_to, ..) => {
                let n = up_to.as_ref().map(|e| self.eval(rule.ctx, &env, e).int().max(0) as u32);
                let Event::Damage { source, to, amount, unpreventable, .. } = &mut f.queue[0].event else {
                    unreachable!("prevention of damage")
                };
                let (to, total) = (*to, *amount);
                let mut prevented = 0;
                if !*unpreventable {
                    let left = n.map_or(0, |n| total.saturating_sub(n));
                    prevented = total - left;
                    *amount = left;
                }
                let binds_source = matches!(&rule.rule, Rule::Replace { pattern, .. } if pattern.source.is_some());
                let source = binds_source.then_some(*source);
                if matches!(f.queue[0].event, Event::Damage { amount: 0, .. }) {
                    f.queue.remove(0);
                }
                match f.after.iter_mut().find(|a| a.rule.key == rule.key && a.to == to && a.source == source) {
                    Some(a) => {
                        a.prevented += prevented;
                        a.amount += total;
                    }
                    None => f.after.push(Additional { rule, to, source, env, prevented, amount: total }),
                }
                None
            }
            ReplaceAction::Prevent(up_to) => {
                let n = up_to.as_ref().map(|e| self.eval(rule.ctx, &env, e).int().max(0) as u32);
                if let Event::Damage { amount, .. } = &mut f.queue[0].event {
                    *amount = n.map_or(0, |n| amount.saturating_sub(n));
                }
                if matches!(f.queue[0].event, Event::Damage { amount: 0, .. }) {
                    f.queue.remove(0);
                }
                None
            }
            // 614.12a: the choices are made, then the permanent enters.
            ReplaceAction::AsEnters(program) => {
                let mut prog_env = env;
                prog_env.resize(program.binds.len().max(prog_env.len()), Value::None);
                let mut pf = ProgFrame::rule(Prog::Rule(program.clone()), rule.ctx, prog_env);
                if let Event::Move { object, .. } = f.queue[0].event {
                    pf.entering = Some(object);
                }
                Some(Next::Call(Frame::Propose(f.clone()), Frame::Program(Box::new(pf))))
            }
            ReplaceAction::Instead(program) => {
                let p = f.queue.remove(0);
                let inherit = Inherit { lineage, applied: p.applied, cause: p.cause };
                let mut prog_env = env;
                prog_env.resize(program.binds.len().max(prog_env.len()), Value::None);
                let pf = ProgFrame::with_inherit(Prog::Rule(program.clone()), rule.ctx, prog_env, inherit);
                Some(Next::Call(Frame::Propose(f.clone()), Frame::Program(Box::new(pf))))
            }
        }
    }

    /// 615.5: the program of a prevention's additional effect, with the totals bound.
    fn additional_effect(&self, a: Additional) -> ProgFrame {
        let Rule::Replace { pattern, action: ReplaceAction::PreventThen(_, program, pv), .. } = &a.rule.rule else {
            unreachable!("a prevention with an additional effect")
        };
        let mut env = a.env;
        env.resize(program.binds.len().max(env.len()).max(usize::from(pv.0) + 1), Value::None);
        env[usize::from(pv.0)] = Value::Int(i64::from(a.prevented));
        if let Some(b) = pattern.amount {
            env[usize::from(b.0)] = Value::Int(i64::from(a.amount));
        }
        ProgFrame::rule(Prog::Rule(program.clone()), a.rule.ctx, env)
    }

    /// 702.16j: a player with protection from everything.
    pub(crate) fn protected(&self, p: PlayerId) -> bool {
        self.legal_mods(crate::chars::Subject::Player(p))
            .iter()
            .any(|(m, _)| *m == tcg_ir::Mod::ProtectionFromEverything)
    }

    /// 101.2: a `Forbid` rule matches the event. A concession can't be forbidden (104.3a).
    pub(crate) fn forbidden(&self, e: &Event, cause: Cause) -> bool {
        if matches!(e, Event::LoseGame { reason: LossReason::Concession, .. }) {
            return false;
        }
        // 119.7, 119.8: a player whose life total can't change doesn't gain or lose life.
        if let Event::LifeGain { player, .. } | Event::LifeLoss { player, .. } = e
            && self.life_cant_change(*player)
        {
            return true;
        }
        // 119.7: a player who can't gain life doesn't.
        if let Event::LifeGain { player, .. } = e
            && self
                .legal_mods(crate::chars::Subject::Player(*player))
                .iter()
                .any(|(m, _)| *m == tcg_ir::Mod::CantGainLife)
        {
            return true;
        }
        self.event_rules().iter().any(|r| match &r.rule {
            Rule::Forbid(p) => self.pattern_env(p, r, e, cause).is_some(),
            _ => false,
        })
    }

    /// The replacement rules that would apply to this event now, with their bindings.
    fn replacements(&self, pend: &Pend, cause: Cause) -> Vec<(EventRule, Vec<Value>)> {
        // 614.12: replacements of how a permanent enters come from it as it would exist there.
        // The rules, and the characteristics the patterns are matched against: for a permanent
        // entering, both as it would exist on the battlefield (a face-down 2/2, a back face; audit
        // S2).
        let (rules, hyp) = match &pend.event {
            Event::Move { object, to: Zone::Battlefield, controller, .. } => match self.state.object(*object) {
                Some(o) => {
                    let mut p = self.project_hypothetical(*object, controller.unwrap_or(o.owner));
                    // And those of the spell it was, which function on the stack (702.109a dash,
                    // 702.152a blitz): what the permanent's abilities will be doesn't matter.
                    if o.zone == Zone::Stack {
                        self.with_projection(|now| {
                            let own = now.events.iter().filter(|r| r.ctx.this == *object);
                            let own: Vec<EventRule> =
                                own.filter(|r| p.events.iter().all(|h| h.key != r.key)).cloned().collect();
                            p.events.extend(own);
                        });
                    }
                    (p.events, Some(p.chars))
                }
                None => (Vec::new(), None),
            },
            _ => (self.event_rules(), None),
        };
        let mut out = Vec::new();
        for r in rules {
            let Rule::Replace { pattern, cond, .. } = &r.rule else { continue };
            if pend.applied.contains(&r.key) {
                continue;
            }
            let Some(env) = self.pattern_env_in(pattern, &r, &pend.event, cause, hyp.as_ref()) else { continue };
            if let Some(c) = cond
                && !self.eval(r.ctx, &env, c).truthy()
            {
                continue;
            }
            out.push((r, env));
        }
        out
    }

    /// Match a pattern against a proposed event; the bindings it makes, if it matches.
    fn pattern_env(&self, p: &EventPattern, r: &EventRule, e: &Event, cause: Cause) -> Option<Vec<Value>> {
        self.pattern_env_in(p, r, e, cause, None)
    }

    /// `pattern_env`, with object predicates read through `hyp` (a hypothetical projection's
    /// characteristics) where it has them.
    fn pattern_env_in(
        &self,
        p: &EventPattern,
        r: &EventRule,
        e: &Event,
        cause: Cause,
        hyp: Option<&alloc::collections::BTreeMap<ObjectId, crate::chars::Chars>>,
    ) -> Option<Vec<Value>> {
        let size = match &r.rule {
            Rule::Replace { binds, .. } => *binds as usize,
            _ => 0,
        };
        let mut env = r.env.clone();
        if env.len() < size {
            env.resize(size, Value::None);
        }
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
            Some(x) => self.eval(r.ctx, env, x).players().contains(&pl),
        };
        let object_ok = |env: &[Value], o: ObjectId, pred: &Option<tcg_ir::Pred>| match (pred, hyp) {
            (None, _) => true,
            (Some(q), Some(h)) => {
                self.matches_in(&|id| h.get(&id).cloned().or_else(|| self.chars(id)), r.ctx, env, o, q)
            }
            (Some(q), None) => self.matches(r.ctx, env, o, q),
        };
        match (p.kind, e) {
            // 106.12: "if you tap a permanent for mana" (not mana from a triggered ability).
            (EventKind::AddMana, Event::AddMana { player, amount, .. }) => {
                if p.cause == Some(PatCause::TapForMana) && cause != Cause::TapForMana {
                    return None;
                }
                set(&mut env, p.player, Value::Player(*player));
                set(&mut env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(&env, *player).then_some(env)
            }
            (EventKind::Draw, Event::Draw { player, .. }) | (EventKind::LoseGame, Event::LoseGame { player, .. }) => {
                set(&mut env, p.player, Value::Player(*player));
                player_ok(&env, *player).then_some(env)
            }
            (EventKind::LifeGain, Event::LifeGain { player, amount })
            | (EventKind::LifeLoss, Event::LifeLoss { player, amount }) => {
                set(&mut env, p.player, Value::Player(*player));
                set(&mut env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(&env, *player).then_some(env)
            }
            (EventKind::Move, Event::Move { object, to, .. }) => {
                let from = self.state.object(*object)?.zone;
                if p.from.is_some_and(|z| zone_of(z) != from) || p.to.is_some_and(|z| zone_of(z) != *to) {
                    return None;
                }
                match p.cause {
                    Some(PatCause::Discard) if !matches!(cause, Cause::Discard | Cause::Cycle) => return None,
                    Some(PatCause::Cycle) if cause != Cause::Cycle => return None,
                    Some(PatCause::Resolve) if cause != Cause::Resolve => return None,
                    // 701.19c: a destruction that can't be regenerated, or of something that can't be.
                    Some(PatCause::Destroy)
                        if cause != Cause::Destroy || self.has_mod(*object, &tcg_ir::Mod::CantBeRegenerated) =>
                    {
                        return None;
                    }
                    _ => {}
                }
                set(&mut env, p.object, Value::Object(*object));
                object_ok(&env, *object, &p.object_pred).then_some(env)
            }
            (EventKind::PutCounters, Event::PutCounters { object, kind, amount }) => {
                if p.counter.as_ref().is_some_and(|k| k != kind) {
                    return None;
                }
                set(&mut env, p.object, Value::Object(*object));
                set(&mut env, p.amount, Value::Int(i64::from(*amount)));
                object_ok(&env, *object, &p.object_pred).then_some(env)
            }
            (EventKind::CreateTokens, Event::CreateTokens { controller, count, .. }) => {
                set(&mut env, p.player, Value::Player(*controller));
                set(&mut env, p.amount, Value::Int(i64::from(*count)));
                player_ok(&env, *controller).then_some(env)
            }
            (EventKind::PutPlayerCounters, Event::PutPlayerCounters { player, kind, amount }) => {
                if p.counter.as_ref().is_some_and(|k| k != kind) {
                    return None;
                }
                set(&mut env, p.player, Value::Player(*player));
                set(&mut env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(&env, *player).then_some(env)
            }
            // 502.3 ("you may choose not to untap"): the untap step's untaps; "doesn't untap during
            // its controller's (your) untap step": the untap step of the permanent's controller.
            (EventKind::Untap, Event::Untap { object }) => {
                if p.cause == Some(PatCause::UntapStep)
                    && (self.state.step() != Some(crate::state::Step::Untap)
                        || self.state.object(*object).is_none_or(|o| o.controller != self.state.active()))
                {
                    return None;
                }
                set(&mut env, p.object, Value::Object(*object));
                object_ok(&env, *object, &p.object_pred).then_some(env)
            }
            (EventKind::Damage, Event::Damage { source, to, amount, combat, .. }) => {
                if (p.combat && !*combat) || (p.noncombat && *combat) {
                    return None;
                }
                set(&mut env, p.source, Value::Object(*source));
                set(&mut env, p.amount, Value::Int(i64::from(*amount)));
                if !object_ok(&env, *source, &p.source_pred) {
                    return None;
                }
                match to {
                    DamageTarget::Player(pl) => {
                        if p.players.is_none() && p.object_pred.is_some() {
                            return None;
                        }
                        set(&mut env, p.player, Value::Player(*pl));
                        player_ok(&env, *pl).then_some(env)
                    }
                    DamageTarget::Object(o) => {
                        if p.object_pred.is_none() && p.players.is_some() {
                            return None;
                        }
                        set(&mut env, p.object, Value::Object(*o));
                        object_ok(&env, *o, &p.object_pred).then_some(env)
                    }
                }
            }
            _ => None,
        }
    }

    /// 616.1: who chooses among replacements: the affected player, or the affected object's
    /// controller (its owner if it has none).
    fn affected(&self, e: &Event) -> PlayerId {
        let of = |o: ObjectId| self.chars(o).map(|c| c.controller).unwrap_or_else(|| self.controller(o));
        match e {
            Event::Draw { player, .. }
            | Event::PutPlayerCounters { player, .. }
            | Event::RemovePlayerCounters { player, .. }
            | Event::LifeGain { player, .. }
            | Event::LifeLoss { player, .. }
            | Event::LoseGame { player, .. } => *player,
            Event::Move { object, .. } | Event::PutCounters { object, .. } => of(*object),
            Event::CreateTokens { controller, .. } => *controller,
            Event::Damage { to: DamageTarget::Player(p), .. } => *p,
            Event::Damage { to: DamageTarget::Object(o), .. } => of(*o),
            _ => self.state.active(),
        }
    }

    /// 120.3: the results of a damage event, as events of the same batch.
    fn damage_results(&self, e: &Event) -> Vec<Event> {
        let Event::Damage { source, to, amount, combat, wither, infect, deathtouch, .. } = e else { return Vec::new() };
        let mut out = Vec::new();
        // 120.10: excess damage: beyond lethal damage to a creature (120.6, 702.2c: any from a
        // deathtouch source), beyond loyalty or defense; the greatest of those that apply.
        if let DamageTarget::Object(o) = to
            && let Some(c) = self.chars(*o)
            && let Some(obj) = self.state.object(*o)
        {
            let mut excess = 0u32;
            if c.is(tcg_ir::CardType::Creature) {
                let mut lethal = (i64::from(c.toughness.unwrap_or(0)) - i64::from(obj.damage)).max(0) as u32;
                if *deathtouch && lethal > 0 {
                    lethal = 1;
                }
                excess = excess.max(amount.saturating_sub(lethal));
            }
            if c.is(tcg_ir::CardType::Planeswalker) {
                excess = excess.max(amount.saturating_sub(self.counters_on(*o, "loyalty")));
            }
            if c.is(tcg_ir::CardType::Battle) {
                excess = excess.max(amount.saturating_sub(self.counters_on(*o, "defense")));
            }
            if excess > 0 {
                out.push(Event::ExcessDamage { object: *o, amount: excess });
            }
        }
        // 120.3a; 120.3b, 702.90b: from a source with infect, poison counters instead of life loss.
        if let DamageTarget::Player(p) = to {
            out.push(if *infect {
                Event::PutPlayerCounters { player: *p, kind: alloc::string::String::from("poison"), amount: *amount }
            } else {
                Event::LifeLoss { player: *p, amount: *amount }
            });
        }
        // 120.3g, 702.164c: combat damage to a player by a creature with toxic: also poison counters
        // equal to its total toxic value (702.164b).
        if let DamageTarget::Player(p) = to
            && *combat
        {
            let toxic: i64 = self
                .legal_mods_env(crate::chars::Subject::Object(*source))
                .iter()
                .map(|(m, ctx, env)| match m {
                    tcg_ir::Mod::Toxic(n) => self.eval(*ctx, env, n).int().max(0),
                    _ => 0,
                })
                .sum();
            if toxic > 0 {
                out.push(Event::PutPlayerCounters {
                    player: *p,
                    kind: alloc::string::String::from("poison"),
                    amount: toxic as u32,
                });
            }
        }
        // 120.3d, 702.90c: to a creature, from a source with wither or infect: -1/-1 counters.
        if let DamageTarget::Object(o) = to
            && (*wither || *infect)
            && self.chars(*o).is_some_and(|c| c.is(tcg_ir::CardType::Creature))
        {
            out.push(Event::PutCounters { object: *o, kind: alloc::string::String::from("-1/-1"), amount: *amount });
        }
        // 120.3c: damage to a planeswalker removes that many loyalty counters.
        if let DamageTarget::Object(o) = to
            && self.chars(*o).is_some_and(|c| c.is(tcg_ir::CardType::Planeswalker))
        {
            out.push(Event::RemoveCounters {
                object: *o,
                kind: alloc::string::String::from("loyalty"),
                amount: *amount,
            });
        }
        // 120.3f: damage from a source with lifelink causes its controller to gain that much life.
        // 608.2h: a source that left the battlefield is read as it last existed.
        let lifelink = self.chars_or_lki(*source).map(|c| (c.has("lifelink"), c.controller));
        if let Some((true, controller)) = lifelink {
            out.push(Event::LifeGain { player: controller, amount: *amount });
        }
        out
    }
}
