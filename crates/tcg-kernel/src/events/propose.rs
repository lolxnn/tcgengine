//! The `Propose` frame: one batch of simultaneous events through the replacement step
//! (arch: engine.events.propose, step 1), then applied.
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
//! An `instead` program's move of the object whose move it replaces joins the replaced event's
//! batch, and the program goes on once that batch is applied (`join_replaced`). Deviation,
//! recorded: the other events it proposes are applied as their own batches, before the rest of
//! the replaced event's batch (arch: engine.events.batch keeps them in it).

use crate::chars::{EventRule, RuleKey};
use crate::events::{Cause, DamageTarget, Event, Position};
use crate::frames::{Frame, Next};
use crate::game::Game;
use crate::ids::{EventId, ObjectId, PlayerId};
use crate::interp::ProgFrame;
use crate::protocol::{DecisionKind, Reason, Response};
use crate::state::Zone;
use crate::value::Value;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use tcg_ir::{PatCause, ReplaceAction, Rule};

/// What a replacement program's events inherit from the event it replaced (614.5).
#[derive(Clone, Debug)]
pub(crate) struct Inherit {
    pub lineage: EventId,
    pub applied: Vec<RuleKey>,
    /// The replaced event's cause: a discard, cycling or sacrifice moved elsewhere instead is
    /// still that action (701.9a, 701.21a; census r3: a discard exiled instead triggered no
    /// "whenever you discard"). A destruction replaced isn't a destruction (701.8a).
    pub cause: Cause,
    /// The replaced event, if it was a move.
    pub moved: Option<Replaced>,
}
/// 614.6: a replaced move, what an `instead` program's move of the same object keeps of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Replaced {
    pub(super) object: ObjectId,
    pub(super) to: Zone,
    pub(super) tapped: bool,
    pub(super) controller: Option<PlayerId>,
    pub(super) cause: Cause,
}
/// A proposed event on its way through the replacement step.
#[derive(Clone, Debug)]
pub(super) struct Pend {
    pub(super) event: Event,
    pub(super) cause: Cause,
    /// `None`: the event is its own lineage.
    pub(super) lineage: Option<EventId>,
    pub(super) applied: Vec<RuleKey>,
    /// 903.9b: its owner has been asked about the command zone for this event.
    pub(super) commander_asked: bool,
    /// 303.4f: what this Aura will enchant has been settled for this event.
    pub(super) aura_asked: bool,
    /// 614.1c, 707.2: an as-enters replacement made it enter as a copy, so whether it enters as an
    /// Aura is judged by what it will be, not by its printed card (Estrid's Invocation).
    pub(super) copied: bool,
}
#[derive(Clone, Debug)]
pub(super) enum Wait {
    /// 616.1: the decider picks one of these for the first queued event.
    Choose(Vec<(EventRule, Vec<Value>)>),
    /// 614.1: whether to apply this optional replacement.
    May(Box<(EventRule, Vec<Value>)>),
    /// 903.9b: whether to put this commander into the command zone instead.
    Commander,
    /// 303.4f: what this Aura entering the battlefield will enchant.
    Aura(ObjectId),
    /// 615.7: how much of the first queued event's damage the shield prevents.
    Shield(Box<(EventRule, Vec<Value>)>),
    /// 508.4: what this permanent entering attacking attacks.
    Attacking(ObjectId),
}
#[derive(Clone, Debug)]
pub(crate) struct ProposeFrame {
    pub(super) queue: Vec<Pend>,
    pub(super) done: Vec<Pend>,
    pub(super) wait: Option<Wait>,
    /// 615.5: the additional effects of preventions applied to this batch, not yet run.
    pub(super) after: Vec<Additional>,
    /// The `instead` programs whose move is part of this batch, to go on once it is applied.
    pub(super) later: Vec<ProgFrame>,
    /// 702.15e: per source with lifelink, the life its damage of this batch gains: one event.
    pub(super) gains: Vec<(ObjectId, PlayerId, u32, Cause)>,
    /// 603.11: a draw of this batch was applied before the next, and what is done as it is drawn
    /// isn't finished.
    pub(super) between_draws: bool,
}
/// 615.5: one prevention effect's additional effect. The effect is applied once to all the
/// simultaneous damage it prevents (615.13; Phantom Wurm ruling), so it is run once, with the
/// batch's totals, after the batch's last damage event. Damage to another recipient, or from
/// another source where the pattern binds the source, is its own application.
#[derive(Clone, Debug)]
pub(super) struct Additional {
    pub(super) rule: EventRule,
    pub(super) to: DamageTarget,
    pub(super) source: Option<ObjectId>,
    pub(super) env: Vec<Value>,
    pub(super) prevented: u32,
    pub(super) amount: u32,
}
impl ProposeFrame {
    pub fn new(cause: Cause, events: Vec<Event>, inherit: Option<&Inherit>) -> ProposeFrame {
        ProposeFrame::mixed(events.into_iter().map(|e| (cause, e)).collect(), inherit)
    }

    /// A batch whose events have different causes (state-based actions, 704.3; `together`).
    pub fn mixed(events: Vec<(Cause, Event)>, inherit: Option<&Inherit>) -> ProposeFrame {
        let queue = events
            .into_iter()
            .map(|(cause, event)| Pend {
                event,
                cause,
                lineage: inherit.map(|i| i.lineage),
                applied: inherit.map(|i| i.applied.clone()).unwrap_or_default(),
                commander_asked: false,
                aura_asked: false,
                copied: false,
            })
            .collect();
        ProposeFrame {
            queue,
            done: Vec::new(),
            wait: None,
            after: Vec::new(),
            later: Vec::new(),
            gains: Vec::new(),
            between_draws: false,
        }
    }
}

impl Pend {
    pub(super) fn new(cause: Cause, event: Event) -> Pend {
        Pend {
            event,
            cause,
            lineage: None,
            applied: Vec::new(),
            commander_asked: false,
            aura_asked: false,
            copied: false,
        }
    }
}

impl ProposeFrame {
    /// 615.13: one additional effect for all the simultaneous damage its effect prevents.
    pub(super) fn additional(&mut self, a: Additional) {
        match self.after.iter_mut().find(|x| x.rule.key == a.rule.key && x.to == a.to && x.source == a.source) {
            Some(x) => {
                x.prevented += a.prevented;
                x.amount += a.amount;
            }
            None => self.after.push(a),
        }
    }

    /// 614.12a: the permanent whose entering is first in the queue enters tapped.
    pub(crate) fn enter_tapped(&mut self, entering: ObjectId) -> bool {
        match self.queue.first_mut().map(|p| &mut p.event) {
            Some(Event::Move { object, tapped, .. }) if *object == entering => {
                *tapped = true;
                true
            }
            _ => false,
        }
    }

    /// What was to happen to a permanent as it entered doesn't: it no longer enters.
    pub(super) fn drop_companions(&mut self, entering: ObjectId) {
        self.queue.retain(|p| match &p.event {
            Event::PutCounters { object, .. }
            | Event::JoinCombat { object, .. }
            | Event::Attach { object, .. }
            | Event::AttachPlayer { object, .. }
            | Event::Prepare { object, .. } => *object != entering,
            _ => true,
        });
    }
}

/// 614.12: whether a pattern's predicate matches only the object the rule is of.
pub(super) fn only_this(p: &tcg_ir::Pred) -> bool {
    match p {
        tcg_ir::Pred::Is(e) => **e == tcg_ir::Expr::This,
        tcg_ir::Pred::And(ps) => ps.iter().any(only_this),
        _ => false,
    }
}
/// 701.19a, 702.89a: whether a replacement replaces a destruction (which contains its move, 701.8a).
pub(super) fn replaces_destruction(r: &Rule) -> bool {
    matches!(r, Rule::Replace { pattern, .. }
        if matches!(pattern.cause, Some(PatCause::Destroy | PatCause::Regenerable | PatCause::DestroyByEffect)))
}
/// 616.1c: whether a replacement makes an object enter as a copy of another.
pub(super) fn enters_as_copy(r: &Rule) -> bool {
    use tcg_ir::Stmt;
    fn copies(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|s| match s {
            Stmt::Effect { rules, .. } => rules.iter().any(|r| {
                matches!(r, Rule::Affect { mods, .. }
                    if mods.iter().any(|m| matches!(m, tcg_ir::Mod::CopyOf(..))))
            }),
            Stmt::As { stmt, .. } => copies(core::slice::from_ref(stmt)),
            Stmt::May { body, .. } | Stmt::ForEach { body, .. } | Stmt::Together(body) => copies(body),
            Stmt::If { then, otherwise, .. } => copies(then) || copies(otherwise),
            _ => false,
        })
    }
    matches!(r, Rule::Replace { action: ReplaceAction::AsEnters(p), .. } if copies(&p.body))
}
impl ProposeFrame {
    /// The first event doesn't happen; nor do the companions of a move onto the battlefield (its
    /// counters, what it would be attached to, its attack: 122.6, 303.4f, 508.4).
    pub(super) fn drop_first(&mut self, g: &Game) {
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
    pub(super) fn impossible(&self, e: &Event, cause: Cause) -> bool {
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

    /// 119.4, 119.8, 118.3: whether `p` can't pay life as a cost. Any cost (118.12: one paid as a
    /// spell or ability resolves too) while their life can't change or they can't lose life (paying
    /// life is losing it, 119.4, and a player who can't lose life can't pay it, 119.8; Everybody
    /// Lives!). A rule forbidding paying life "to cast spells or activate abilities" (Angel of
    /// Jubilation) only when `spell_or_ability`: the cost is a spell's or an activated ability's
    /// (a mana ability's included), not an "unless pays" or "you may pay" while something resolves.
    pub(crate) fn cant_pay_life(&self, p: PlayerId, spell_or_ability: bool) -> bool {
        self.legal_mods(crate::chars::Subject::Player(p)).iter().any(|(m, _)| {
            *m == tcg_ir::Mod::LifeCantChange || spell_or_ability && *m == tcg_ir::Mod::CantPayLifeForCosts
        }) || self.forbidden(&Event::LifeLoss { player: p, amount: 1 }, Cause::Cost)
    }

    /// 118.3: whether `p` can't sacrifice `o` as a cost: only a spell's or an activated ability's
    /// (`spell_or_ability`, as `cant_pay_life`) is restricted by a rule forbidding it.
    pub(crate) fn sac_forbidden(&self, p: PlayerId, o: ObjectId, spell_or_ability: bool) -> bool {
        spell_or_ability
            && self.legal_mods_env(crate::chars::Subject::Player(p)).iter().any(
                |(m, ctx, env)| matches!(m, tcg_ir::Mod::CantSacrificeForCosts(q) if self.matches(*ctx, env, o, q)),
            )
    }

    /// 122.1: whether counters of `kind` can't be put on permanent `o` (it "can't have" them, or the
    /// event is forbidden); 701.68b: such a creature can't be chosen to blight.
    pub(crate) fn counters_barred(&self, o: ObjectId, kind: &str, by: PlayerId) -> bool {
        self.legal_mods(crate::chars::Subject::Object(o))
            .iter()
            .any(|(m, _)| matches!(m, tcg_ir::Mod::CantHaveCounters(k) if k.as_deref().is_none_or(|k| k == kind)))
            || self
                .forbidden(&Event::PutCounters { object: o, kind: kind.into(), amount: 1, by: Some(by) }, Cause::Cost)
    }

    /// 122.1, 122.6: whether `o`, entering the battlefield under `controller`, can't have counters of `kind`:
    /// judged on the permanent it will be (a creature you control: Melira).
    pub(crate) fn entering_counters_barred(&self, o: ObjectId, controller: PlayerId, kind: &str) -> bool {
        let p = self.project_hypothetical(o, controller);
        p.legal
            .iter()
            .filter(|l| l.subject == crate::chars::Subject::Object(o))
            .any(|l| matches!(&l.rule, tcg_ir::Mod::CantHaveCounters(k) if k.as_deref().is_none_or(|k| k == kind)))
    }

    /// A predicate of a damage source: one that has left is read as it last existed (113.7a, 608.2h).
    pub(super) fn source_matches(
        &self,
        ctx: crate::interp::Ctx,
        env: &[Value],
        source: ObjectId,
        q: &tcg_ir::Pred,
    ) -> bool {
        self.matches_in(&|o| self.chars_or_lki(o), ctx, env, source, q)
    }

    /// 603.11: whether something may be done as `p` draws a card: by a card they could draw or hold,
    /// or by a permanent (with its abilities as they are now). Not while the game is being set up.
    pub(super) fn draw_watched(&self, p: PlayerId) -> bool {
        use crate::chars::AbilityRef;
        let card = |o: &ObjectId| self.state.object(*o).is_some_and(|x| self.db.draw_abilities(x.card));
        let player = self.state.player(p);
        self.state.turn_number() > 0
            && (player.library.iter().any(card)
                || self.state.battlefield().iter().any(|&o| {
                    card(&o)
                        || self.chars(o).is_some_and(|c| {
                            c.abilities
                                .iter()
                                .any(|a| matches!(a.def, AbilityRef::Card { card, .. } if self.db.draw_abilities(card)))
                        })
                }))
    }

    /// 614.12a, 122.6: the permanent whose entering is being replaced enters with these counters too,
    /// put on it by the player it enters under (122.6a). That player, if the permanent is entering.
    pub(crate) fn enter_with_counters(&mut self, entering: ObjectId, kind: &str, amount: u32) -> Option<PlayerId> {
        let owner = self.state.object(entering).map(|o| o.owner);
        for frame in self.frames.iter_mut().rev() {
            let Frame::Propose(p) = frame else { continue };
            let Some(Pend { event: Event::Move { object, controller, .. }, cause, .. }) = p.queue.first() else {
                continue;
            };
            if *object != entering {
                continue;
            }
            let by = controller.or(owner);
            let companion = Event::PutCounters { object: entering, kind: kind.into(), amount, by };
            let cause = *cause;
            p.queue.insert(1, Pend::new(cause, companion));
            return by;
        }
        None
    }

    /// 611.2e, 614.12a: an effect that was to begin as an object entered ends when that object didn't
    /// enter after all (it can't, or it went elsewhere instead): another time, it enters without it.
    pub(super) fn end_unentered(&mut self) {
        let gone = |o: ObjectId| self.state.object(o).is_none_or(|x| x.zone != Zone::Battlefield);
        let waiting: Vec<(u32, ObjectId)> = self
            .state
            .effects()
            .iter()
            .filter_map(|e| Some((e.id, e.follows.filter(|&o| self.state.object(o).is_some() && gone(o))?)))
            .collect();
        for (id, o) in waiting {
            // Still to be judged: its move is proposed by a frame below this one.
            let enters = |e: &Event| matches!(e, Event::Move { object, .. } if *object == o);
            let pending = self.frames.iter().any(|f| match f {
                Frame::Propose(p) => p.queue.iter().chain(&p.done).any(|p| enters(&p.event)),
                Frame::Program(p) => p.entering == Some(o) || p.gathered(enters),
                _ => false,
            });
            if !pending {
                self.apply_events(vec![(Cause::Procedure, Event::EndEffect { id }, None)]);
            }
        }
    }

    pub(crate) fn step_propose(&mut self, mut f: Box<ProposeFrame>) -> Next {
        loop {
            if self.state.outcome().is_some() {
                return Next::Pop;
            }
            // 120.3f, 702.15e: once all the batch's damage is settled, what each source with lifelink
            // gains (to its blocker and the player it tramples over: one event, 119.9).
            if !f.gains.is_empty() && !f.queue.iter().any(|p| matches!(p.event, Event::Damage { .. })) {
                for (_, player, amount, cause) in core::mem::take(&mut f.gains) {
                    f.queue.push(Pend::new(cause, Event::LifeGain { player, amount }));
                }
            }
            if !f.after.is_empty() && !f.queue.iter().any(|p| matches!(p.event, Event::Damage { .. })) {
                let a = f.after.remove(0);
                let pf = self.additional_effect(a);
                return Next::Call(Frame::Propose(f), Frame::Program(Box::new(pf)));
            }
            // 121.2, 603.11: cards are drawn one at a time: with an ability done as a card is drawn
            // around (miracle), each draw is a batch of its own, and what it does follows before the
            // next draw.
            if let Some(Event::Draw { player, .. }) = f.queue.first().map(|p| &p.event) {
                let player = *player;
                if f.done.iter().any(|p| matches!(p.event, Event::Draw { .. })) && self.draw_watched(player) {
                    let done = core::mem::take(&mut f.done);
                    self.apply_events(done.into_iter().map(|p| (p.cause, p.event, p.lineage)).collect());
                    f.between_draws = true;
                }
                if f.between_draws && f.done.is_empty() {
                    if self.state.outcome().is_some() {
                        return Next::Pop;
                    }
                    if !self.immediate.is_empty() && self.mana_activations == 0 {
                        let pf = self.immediate.remove(0);
                        return Next::Call(Frame::Propose(f), Frame::Program(Box::new(pf)));
                    }
                    f.between_draws = false;
                }
            }
            if f.queue.is_empty() {
                let done = core::mem::take(&mut f.done);
                if !done.is_empty() {
                    self.apply_events(done.into_iter().map(|p| (p.cause, p.event, p.lineage)).collect());
                }
                self.end_unentered();
                // 605.4a: triggered mana abilities resolve immediately, where they triggered.
                if !self.immediate.is_empty() && self.mana_activations == 0 && self.state.outcome().is_none() {
                    let pf = self.immediate.remove(0);
                    return Next::Call(Frame::Propose(f), Frame::Program(Box::new(pf)));
                }
                // Step 4: 610.3 returns are proposed immediately, as their own batch.
                let follow = core::mem::take(&mut self.follow_up);
                if !follow.is_empty() && self.state.outcome().is_none() {
                    let follow = propose(Cause::Procedure, follow);
                    return if f.later.is_empty() { Next::Then(follow) } else { Next::Call(Frame::Propose(f), follow) };
                }
                if !f.later.is_empty() && self.state.outcome().is_none() {
                    let pf = Box::new(f.later.remove(0));
                    return Next::Call(Frame::Propose(f), Frame::Program(pf));
                }
                return Next::Pop;
            }
            if self.impossible(&f.queue[0].event, f.queue[0].cause) {
                f.drop_first(self);
                continue;
            }
            // 702.145b: a daybound double-faced card enters transformed at night; marked before the
            // replacements of how it enters are applied, so they see its back face (614.12).
            if let Event::Move { object, to: Zone::Battlefield, .. } = f.queue[0].event
                && self.enters_at_night(object)
            {
                let batch = self.state.new_batch();
                let env = self.state.envelope(batch, Cause::Procedure, Event::WillEnterTransformed { object });
                if let Err(limit) = self.state.apply(&self.db, env) {
                    self.state.end_on_limit(limit);
                    return Next::Pop;
                }
            }
            // 303.4f: an Aura entering the battlefield other than by resolving as an Aura spell: the
            // player putting it there chooses what it will enchant (not targeted); 303.4g: with
            // nothing it could enchant, it stays where it is (found by XMage's AttachmentTest:
            // Replenish returned an Aura with nothing to enchant, and its enters trigger fired).
            if let Event::Move { object, to: Zone::Battlefield, controller, .. } = f.queue[0].event
                && !f.queue[0].aura_asked
                && let Some(o) = self.state.object(object).cloned()
                // 708.2a: entering face down (manifested, cloaked) it is a 2/2 with no subtypes,
                // never an Aura.
                && !o.face_down
                && let printed = self.face_card(object)
                && let printed_aura = self.db.def(printed).subtypes.iter().any(|s| s == "aura")
                // (A resolving Aura spell attaches to its target, 303.4f's exception. A spell that
                // wasn't one but enters as a copy of an Aura isn't excepted: Estrid's Invocation.)
                && !(o.zone == Zone::Stack && f.queue[0].cause == Cause::Resolve && printed_aura)
                // What it enters as: its printed card, or, entering as a copy, the card it copies
                // (707.2: the copiable values, its enchant ability among them).
                && let Some(card) = if f.queue[0].copied {
                    self.project_hypothetical(object, controller.unwrap_or(o.owner))
                        .chars
                        .get(&object)
                        .filter(|c| c.subtypes.iter().any(|s| s == "aura"))
                        .map(|c| c.card)
                } else {
                    printed_aura.then_some(printed)
                }
            {
                f.queue[0].aura_asked = true;
                let preset = f.queue.iter().chain(f.done.iter()).any(|p| {
                    matches!(p.event, Event::Attach { object: a, .. } | Event::AttachPlayer { object: a, .. } if a == object)
                });
                if let Some(t) = self.aura_targets(card).first() {
                    let you = controller.unwrap_or(o.owner);
                    let ctx = crate::interp::Ctx { this: object, you, it: None };
                    // 303.4d: an Aura that would also be a creature can't enchant anything (Astral
                    // Dragon's copies of an Aura; found by a conversion agent).
                    let creature = self
                        .project_hypothetical(object, you)
                        .chars
                        .get(&object)
                        .is_some_and(|c| c.is(tcg_ir::CardType::Creature));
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
                            // 702.16j: a player with protection from everything can't be enchanted.
                            TargetChoice::Player(p) => !self.protected(*p),
                        });
                        if creature {
                            v.clear();
                        }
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
                        f.queue.insert(1, Pend::new(cause, e));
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
            // 615.12: while "damage can't be prevented" applies, no prevention effect applies to it
            // (combat damage only, or that of a matching source, when it says so).
            if let Event::Damage { source, combat, unpreventable: false, .. } = f.queue[0].event
                && (0..self.state.players()).any(|p| {
                    self.legal_mods_env(crate::chars::Subject::Player(PlayerId(p))).iter().any(|(m, ctx, env)| {
                        matches!(m, tcg_ir::Mod::DamageCantBePrevented { combat: c, source: s }
                            if (combat || !c) && s.as_ref().is_none_or(|q| self.source_matches(*ctx, env, source, q)))
                    })
                })
                && let Event::Damage { unpreventable, .. } = &mut f.queue[0].event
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
                        |(m, ctx, env)| matches!(m, tcg_ir::Mod::Protection(p) if self.source_matches(*ctx, env, source, p)),
                    ),
                };
                if prevented {
                    f.queue.remove(0);
                    continue;
                }
            }
            // 702.12b: an indestructible permanent isn't destroyed.
            if let Event::Move { object, .. } = f.queue[0].event
                && f.queue[0].cause.is_destruction()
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
            // 122.6: counters an object is given as it enters are put on the permanent it becomes,
            // so what replaces putting counters on a permanent sees it there (Vorinclex).
            let entering = match pend.event {
                Event::PutCounters { object, .. }
                    if self.state.object(object).is_some_and(|o| o.zone != Zone::Battlefield) =>
                {
                    f.done.iter().find_map(|p| match p.event {
                        Event::Move { object: o, to: Zone::Battlefield, controller, .. } if o == object => {
                            Some((object, controller.or_else(|| self.state.object(object).map(|x| x.owner))?))
                        }
                        _ => None,
                    })
                }
                _ => None,
            };
            let mut cands = self.replacements(pend, pend.cause, entering);
            // 616.1c: an effect that makes it enter as a copy is chosen before the others.
            if cands.len() > 1 && cands.iter().any(|(r, _)| enters_as_copy(&r.rule)) {
                cands.retain(|(r, _)| enters_as_copy(&r.rule));
            }
            // 616.1g: what replaces the destruction is chosen before what replaces the move it
            // contains (regeneration, then Rest in Peace).
            if cands.len() > 1 && cands.iter().any(|(r, _)| replaces_destruction(&r.rule)) {
                cands.retain(|(r, _)| replaces_destruction(&r.rule));
            }
            match cands.len() {
                0 => {
                    let p = f.queue.remove(0);
                    // 120.3: damage's results join the batch and go through this step too.
                    let mut results = self.damage_results(&p.event);
                    // 120.3f: damage from a source with lifelink causes its controller to gain that
                    // much life. 608.2h: a source that left is read as it last existed.
                    if let Event::Damage { source, amount, .. } = p.event
                        && let Some(c) = self.chars_or_lki(source)
                        && c.has("lifelink")
                    {
                        match f.gains.iter_mut().find(|g| g.0 == source) {
                            Some(g) => g.2 += amount,
                            None => f.gains.push((source, c.controller, amount, p.cause)),
                        }
                    }
                    // 306.5b: a planeswalker enters with loyalty counters (a replaceable companion).
                    // 712.11a: entering transformed, the back face's (Grist; found by XMage: it read
                    // the front's, none, and the planeswalker died). A copy has what it copies' (707.2).
                    if let Event::Move { object, to: Zone::Battlefield, controller, .. } = p.event
                        && let Some((effect, rule)) = self.last_copy_effect(object)
                        && let Some(o) = self.state.object(object)
                    {
                        let hyp = self.project_hypothetical(object, controller.unwrap_or(o.owner)).chars;
                        let cv = |id: ObjectId| hyp.get(&id).cloned();
                        if let Some(n) = cv(object).and_then(|c| self.db.def(c.card).loyalty).filter(|n| *n > 0) {
                            let kind = alloc::string::String::from("loyalty");
                            let by = Some(controller.unwrap_or(o.owner));
                            results.push(Event::PutCounters { object, kind, amount: n as u32, by });
                        }
                        // 707.9e: the additional effects of the copy effect applied last only.
                        let e = self.state.effects().iter().find(|e| e.id == effect);
                        if let Some((e, Rule::Affect { mods, .. })) = e.and_then(|e| Some((e, e.rules.get(rule)?))) {
                            let ctx = crate::interp::Ctx { it: Some(object), ..e.ctx };
                            for m in mods {
                                if let tcg_ir::Mod::CopyEntersWith(kind, n, when) = m
                                    && when.as_ref().is_none_or(|p| self.matches_in(&cv, ctx, &e.env, object, p))
                                {
                                    let amount = self.eval(ctx, &e.env, n).int().max(0) as u32;
                                    if amount > 0 {
                                        let by = Some(controller.unwrap_or(o.owner));
                                        results.push(Event::PutCounters { object, kind: kind.clone(), amount, by });
                                    }
                                }
                            }
                        }
                    } else if let Event::Move { object, to: Zone::Battlefield, controller, .. } = p.event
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
                            by: controller.or_else(|| self.state.object(object).map(|o| o.owner)),
                        });
                    }
                    let cause = p.cause;
                    f.done.push(p);
                    for (i, r) in results.into_iter().enumerate() {
                        f.queue.insert(i, Pend::new(cause, r));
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
                f.queue.insert(1, Pend::new(cause, e));
                Next::Keep(Frame::Propose(f))
            }
            // 615.7
            (Some(Wait::Shield(b)), Response::Number(n)) => {
                let (rule, env) = *b;
                self.apply_shield(&mut f, rule, env, n);
                Next::Keep(Frame::Propose(f))
            }
            (Some(Wait::Attacking(object)), Response::Target(t)) => {
                self.join_attack(&mut f, object, t);
                Next::Keep(Frame::Propose(f))
            }
            (w, r) => unreachable!("propose response {r:?} while waiting for {w:?}"),
        }
    }

    /// An optional replacement asks its player first; otherwise it applies now.
    pub(super) fn ask_may(&mut self, f: &mut Box<ProposeFrame>, rule: EventRule, env: Vec<Value>) -> Option<Next> {
        if let Rule::Replace { optional: Some(who), .. } = &rule.rule {
            let who = self.eval(rule.ctx, &env, who).players().first().copied().unwrap_or(rule.ctx.you);
            f.wait = Some(Wait::May(Box::new((rule, env))));
            return Some(Next::Ask(Frame::Propose(f.clone()), who, DecisionKind::YesNo { reason: Reason::May }));
        }
        self.replace_first(f, rule, env)
    }

    /// Apply a replacement to the first queued event.
    /// 614.16: when a token replacement applies to the first event of the batch, the token creations it
    /// applies to with it: the first, then the batch's other `CreateTokens` under the same player that
    /// it matches and hasn't modified (the tokens one effect creates at once). Empty for other events.
    pub(super) fn token_group(&self, f: &ProposeFrame, rule: &EventRule) -> Vec<usize> {
        let Event::CreateTokens { controller, .. } = f.queue[0].event else { return Vec::new() };
        let Rule::Replace { pattern, .. } = &rule.rule else { return Vec::new() };
        if pattern.kind != tcg_ir::EventKind::CreateTokens {
            return Vec::new();
        }
        core::iter::once(0)
            .chain((1..f.queue.len()).filter(|&i| {
                let p = &f.queue[i];
                matches!(p.event, Event::CreateTokens { controller: c, .. } if c == controller)
                    && !p.applied.contains(&rule.key)
                    && self.pattern_env(pattern, rule, &p.event, p.cause).is_some()
            }))
            .collect()
    }
}
