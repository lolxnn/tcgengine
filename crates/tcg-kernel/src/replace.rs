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
//! An `instead` program's move of the object whose move it replaces joins the replaced event's
//! batch, and the program goes on once that batch is applied (`join_replaced`). Deviation,
//! recorded: the other events it proposes are applied as their own batches, before the rest of
//! the replaced event's batch (v0.5 §5.3.2 keeps them in it).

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
    /// The replaced event, if it was a move.
    pub moved: Option<Replaced>,
}

/// 614.6: a replaced move, what an `instead` program's move of the same object keeps of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Replaced {
    object: ObjectId,
    to: Zone,
    tapped: bool,
    controller: Option<PlayerId>,
    cause: Cause,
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
    /// 614.1c, 707.2: an as-enters replacement made it enter as a copy, so whether it enters as an
    /// Aura is judged by what it will be, not by its printed card (Estrid's Invocation).
    copied: bool,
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
    /// 615.7: how much of the first queued event's damage the shield prevents.
    Shield(Box<(EventRule, Vec<Value>)>),
    /// 508.4: what this permanent entering attacking attacks.
    Attacking(ObjectId),
}

#[derive(Clone, Debug)]
pub(crate) struct ProposeFrame {
    queue: Vec<Pend>,
    done: Vec<Pend>,
    wait: Option<Wait>,
    /// 615.5: the additional effects of preventions applied to this batch, not yet run.
    after: Vec<Additional>,
    /// The `instead` programs whose move is part of this batch, to go on once it is applied.
    later: Vec<ProgFrame>,
    /// 702.15e: per source with lifelink, the life its damage of this batch gains: one event.
    gains: Vec<(ObjectId, PlayerId, u32, Cause)>,
    /// 603.11: a draw of this batch was applied before the next, and what is done as it is drawn
    /// isn't finished.
    between_draws: bool,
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
    fn new(cause: Cause, event: Event) -> Pend {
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
    fn additional(&mut self, a: Additional) {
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
    fn drop_companions(&mut self, entering: ObjectId) {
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
fn only_this(p: &tcg_ir::Pred) -> bool {
    match p {
        tcg_ir::Pred::Is(e) => **e == tcg_ir::Expr::This,
        tcg_ir::Pred::And(ps) => ps.iter().any(only_this),
        _ => false,
    }
}

/// 701.19a, 702.89a: whether a replacement replaces a destruction (which contains its move, 701.8a).
fn replaces_destruction(r: &Rule) -> bool {
    matches!(r, Rule::Replace { pattern, .. }
        if matches!(pattern.cause, Some(PatCause::Destroy | PatCause::Regenerable | PatCause::DestroyByEffect)))
}

/// 616.1c: whether a replacement makes an object enter as a copy of another.
fn enters_as_copy(r: &Rule) -> bool {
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
    fn source_matches(&self, ctx: crate::interp::Ctx, env: &[Value], source: ObjectId, q: &tcg_ir::Pred) -> bool {
        self.matches_in(&|o| self.chars_or_lki(o), ctx, env, source, q)
    }

    /// 603.11: whether something may be done as `p` draws a card: by a card they could draw or hold,
    /// or by a permanent (with its abilities as they are now). Not while the game is being set up.
    fn draw_watched(&self, p: PlayerId) -> bool {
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
    fn end_unentered(&mut self) {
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
    fn ask_may(&mut self, f: &mut Box<ProposeFrame>, rule: EventRule, env: Vec<Value>) -> Option<Next> {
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
    fn token_group(&self, f: &ProposeFrame, rule: &EventRule) -> Vec<usize> {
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

    fn replace_first(&mut self, f: &mut Box<ProposeFrame>, rule: EventRule, env: Vec<Value>) -> Option<Next> {
        let Rule::Replace { action, .. } = &rule.rule else { unreachable!("a replacement") };
        let next_time = rule.effect().and_then(|id| {
            self.state
                .effects()
                .iter()
                .find(|e| e.id == id && matches!(e.duration, tcg_ir::Duration::NextTime { .. }))
                .map(|e| (id, e.used))
        });
        // 615.12: damage that can't be prevented doesn't reduce a shield, nor use up "the next time"
        // (615.8: that is the next damage prevented); additional effects take place.
        let prevents = matches!(action, ReplaceAction::Prevent(_) | ReplaceAction::PreventThen(..));
        let unpreventable = matches!(f.queue[0].event, Event::Damage { unpreventable: true, .. });
        // 615.7: "prevent the next N damage" is a shield used up across damage events.
        if let (Some((_, used)), ReplaceAction::Prevent(Some(n)) | ReplaceAction::PreventThen(Some(n), ..)) =
            (next_time, action)
            && !unpreventable
            && let Event::Damage { source, to, amount, .. } = f.queue[0].event
        {
            // Other damage dealt at the same time that it could prevent: the player or the
            // permanent's controller chooses which it prevents, the whole shield being used.
            let left = (self.eval(rule.ctx, &env, n).int().max(0) as u32).saturating_sub(used);
            let others: u32 = f.queue[1..]
                .iter()
                .filter_map(|p| match p.event {
                    Event::Damage { amount, unpreventable: false, .. }
                        if !p.applied.contains(&rule.key) && self.rule_applies(&rule, p) =>
                    {
                        Some(amount)
                    }
                    _ => None,
                })
                .fold(0, u32::saturating_add);
            let max = left.min(amount);
            let min = left.saturating_sub(others).min(max);
            if min < max {
                let to = match to {
                    DamageTarget::Object(o) => crate::protocol::TargetChoice::Object(o),
                    DamageTarget::Player(p) => crate::protocol::TargetChoice::Player(p),
                };
                let decider = self.affected(&f.queue[0].event);
                f.wait = Some(Wait::Shield(Box::new((rule, env))));
                let kind = DecisionKind::ChooseNumber { reason: Reason::Prevent { source, to }, min, max };
                return Some(Next::Ask(Frame::Propose(f.clone()), decider, kind));
            }
            self.apply_shield(f, rule, env, max);
            return None;
        }
        // A used-up effect ends as it applies (701.19a: a regeneration shield).
        if let Some((id, _)) = next_time
            && !(prevents && unpreventable)
        {
            self.apply_events(vec![(Cause::Procedure, Event::EndEffect { id }, None)]);
        }
        let lineage = match f.queue[0].lineage {
            Some(l) => l,
            None => self.state.new_lineage(),
        };
        let pend = &mut f.queue[0];
        pend.lineage = Some(lineage);
        pend.applied.push(rule.key);
        let mut env = env;
        // 614.16: "if an effect would create one or more tokens": the tokens an effect creates at once
        // (one batch, one controller: March of Progress's copies) are one creation; the rule applies to
        // all of them once, and N is all they create.
        let group = self.token_group(f, &rule);
        if !group.is_empty() {
            let total = group.iter().fold(0u32, |n, &i| match &f.queue[i].event {
                Event::CreateTokens { count, plus, .. } => n.saturating_add(crate::event::token_count(*count, plus)),
                _ => n,
            });
            if let Rule::Replace { pattern, .. } = &rule.rule
                && let Some(b) = pattern.amount
                && let Some(slot) = env.get_mut(b.0 as usize)
            {
                *slot = Value::Int(i64::from(total));
            }
            for &i in &group[1..] {
                f.queue[i].applied.push(rule.key);
            }
        }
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
                    // 614.1a, 614.5: "those tokens plus N TOKEN": created by the same event (the
                    // replacements still to apply see them as part of it).
                    if let (Event::CreateTokens { plus, .. }, Change::PlusTokens(n, def)) = (&mut f.queue[0].event, c) {
                        let n = self.eval(rule.ctx, &env, n).int().max(0) as u32;
                        if let Some(card) = self.db.token_id(def)
                            && n > 0
                        {
                            match plus.iter_mut().find(|(c, _)| *c == card) {
                                Some((_, k)) => *k += n,
                                None => plus.push((card, n)),
                            }
                        }
                        continue;
                    }
                    // 614.1a: "twice that many of those tokens": N is all the creation makes, each of its
                    // kinds multiplied alike. (Bound: an amount that isn't a multiple of N changes the
                    // first kind's.)
                    if let Change::Amount(_) = c
                        && !group.is_empty()
                    {
                        let total = group.iter().fold(0u32, |n, &i| match &f.queue[i].event {
                            Event::CreateTokens { count, plus, .. } => {
                                n.saturating_add(crate::event::token_count(*count, plus))
                            }
                            _ => n,
                        });
                        let exact = total > 0 && amount % total == 0;
                        for &i in &group {
                            if let Event::CreateTokens { count, plus, .. } = &mut f.queue[i].event {
                                if exact {
                                    let m = amount / total;
                                    *count *= m;
                                    plus.iter_mut().for_each(|(_, k)| *k *= m);
                                } else if i == 0 {
                                    *count = (*count + amount).saturating_sub(total);
                                }
                            }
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
                            f.queue.insert(1, Pend::new(cause, companion));
                        }
                        continue;
                    }
                    // 122.6, S5: a companion event in the same batch, through this step too.
                    // 122.6a: its controller puts them.
                    if let (Event::Move { object, controller, .. }, Change::WithCounters(kind, _)) =
                        (&f.queue[0].event, c)
                    {
                        if amount > 0 {
                            let by = controller.or_else(|| self.state.object(*object).map(|o| o.owner));
                            let companion = Event::PutCounters { object: *object, kind: kind.clone(), amount, by };
                            let cause = f.queue[0].cause;
                            f.queue.insert(1, Pend::new(cause, companion));
                        }
                        continue;
                    }
                    // It no longer enters: nor what was to happen to it as it entered.
                    if let (Event::Move { object, to: Zone::Battlefield, .. }, Change::To(z, _)) =
                        (&f.queue[0].event, c)
                        && zone_of(*z) != Zone::Battlefield
                    {
                        let object = *object;
                        f.drop_companions(object);
                    }
                    match (&mut f.queue[0].event, c) {
                        (Event::Move { to, position, .. }, Change::To(z, place)) => {
                            *to = zone_of(*z);
                            *position = Position::of(*place);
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
                // 508.4: it enters attacking, once the other changes are made.
                if changes.contains(&Change::Attacking)
                    && let Some((object, by, among)) = self.enters_attacking(f)
                {
                    if among.len() > 1 {
                        f.wait = Some(Wait::Attacking(object));
                        let kind = DecisionKind::Attacking { among, remaining: 1 };
                        return Some(Next::Ask(Frame::Propose(f.clone()), by, kind));
                    }
                    self.join_attack(f, object, among[0]);
                }
                // 508.4: attacking what the effect specifies; 508.4a: not attacking when that can't be
                // attacked now.
                for c in changes {
                    if let Change::Attacks(e) = c
                        && let Some((object, _, among)) = self.enters_attacking(f)
                    {
                        let t = match self.eval(rule.ctx, &env, e) {
                            Value::Player(p) => Some(crate::protocol::TargetChoice::Player(p)),
                            Value::Object(o) => Some(crate::protocol::TargetChoice::Object(o)),
                            _ => None,
                        };
                        if let Some(t) = t.filter(|t| among.contains(t)) {
                            self.join_attack(f, object, t);
                        }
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
                ) || matches!(&f.queue[0].event, Event::CreateTokens { count: 0, plus, .. } if plus.iter().all(|(_, k)| *k == 0))
                {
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
                f.additional(Additional { rule, to, source, env, prevented, amount: total });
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
                // 303.4f: entering as a copy, it may now enter as an Aura: asked again once the
                // choices are made (the copy effect exists then).
                if enters_as_copy(&rule.rule) {
                    f.queue[0].copied = true;
                    f.queue[0].aura_asked = false;
                }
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
                let moved = match p.event {
                    Event::Move { object, to, tapped, controller, .. } => {
                        Some(Replaced { object, to, tapped, controller, cause: p.cause })
                    }
                    _ => None,
                };
                let inherit = Inherit { lineage, applied: p.applied, cause: p.cause, moved };
                let mut prog_env = env;
                prog_env.resize(program.binds.len().max(prog_env.len()), Value::None);
                let pf = ProgFrame::with_inherit(Prog::Rule(program.clone()), rule.ctx, prog_env, inherit);
                Some(Next::Call(Frame::Propose(f.clone()), Frame::Program(Box::new(pf))))
            }
        }
    }

    /// 615.7: a "prevent the next N damage" shield prevents `n` of the first queued event's damage.
    fn apply_shield(&mut self, f: &mut Box<ProposeFrame>, rule: EventRule, env: Vec<Value>, n: u32) {
        let Rule::Replace {
            pattern,
            action: ReplaceAction::Prevent(Some(size)) | ReplaceAction::PreventThen(Some(size), ..),
            ..
        } = &rule.rule
        else {
            unreachable!("a shield")
        };
        let id = rule.effect().expect("a recorded effect");
        let used = self.state.effects().iter().find(|e| e.id == id).map_or(0, |e| e.used);
        let left = (self.eval(rule.ctx, &env, size).int().max(0) as u32).saturating_sub(used);
        // 614.5: it applies once to this event.
        let lineage = f.queue[0].lineage.unwrap_or_else(|| self.state.new_lineage());
        f.queue[0].lineage = Some(lineage);
        f.queue[0].applied.push(rule.key);
        let Event::Damage { source, to, amount, .. } = &mut f.queue[0].event else {
            unreachable!("prevention of damage")
        };
        let (from, to, total) = (*source, *to, *amount);
        let n = n.min(total);
        *amount -= n;
        if total == n {
            f.queue.remove(0);
        }
        if n == 0 {
            return;
        }
        let mut events = vec![(Cause::Procedure, Event::ShieldUsed { id, amount: n }, None)];
        if n >= left {
            events.push((Cause::Procedure, Event::EndEffect { id }, None));
        }
        self.apply_events(events);
        // 615.5
        if matches!(&rule.rule, Rule::Replace { action: ReplaceAction::PreventThen(..), .. }) {
            let source = pattern.source.map(|_| from);
            f.additional(Additional { rule, to, source, env, prevented: n, amount: total });
        }
    }

    /// Whether a replacement or prevention rule would apply to a queued event.
    fn rule_applies(&self, r: &EventRule, p: &Pend) -> bool {
        let Rule::Replace { pattern, cond, .. } = &r.rule else { return false };
        self.pattern_env(pattern, r, &p.event, p.cause)
            .is_some_and(|env| cond.as_ref().is_none_or(|c| self.eval(r.ctx, &env, c).truthy()))
    }

    /// 508.4: the permanent whose entering is first in the queue, to enter attacking: the player
    /// it enters under, and what they may choose. Nothing when it can't: not during combat, for a
    /// noncreature (506.3a), for another than the attacking player (506.3b), or when it enters
    /// attacking already.
    fn enters_attacking(&self, f: &ProposeFrame) -> Option<(ObjectId, PlayerId, Vec<crate::protocol::TargetChoice>)> {
        let Event::Move { object, to: Zone::Battlefield, controller, .. } = f.queue[0].event else { return None };
        let by = controller.or_else(|| self.state.object(object).map(|o| o.owner))?;
        let joins = |p: &Pend| matches!(p.event, Event::JoinCombat { object: o, .. } if o == object);
        if !self.state.in_combat_phase() || f.queue.iter().chain(&f.done).any(joins) || by != self.state.active() {
            return None;
        }
        let p = self.project_hypothetical(object, by);
        if !p.chars.get(&object).is_some_and(|c| c.is(tcg_ir::CardType::Creature)) {
            return None;
        }
        let among = self.attackable();
        (!among.is_empty()).then_some((object, by, among))
    }

    /// 508.4: the entering permanent attacks this (a companion event after its move).
    fn join_attack(&self, f: &mut ProposeFrame, object: ObjectId, t: crate::protocol::TargetChoice) {
        let (player, walker) = match t {
            crate::protocol::TargetChoice::Player(p) => (p, None),
            crate::protocol::TargetChoice::Object(w) => (self.controller(w), Some(w)),
        };
        let cause = f.queue[0].cause;
        f.queue.insert(1, Pend::new(cause, Event::JoinCombat { object, player, walker }));
    }

    /// 614.6: an `instead` program that moves the object whose move it replaces: that modified move
    /// takes the replaced event's place in its batch (it happens at the same time as the rest),
    /// with its cause where it is still that action (701.9a, 701.21a, 608.2n) and, for a permanent
    /// still entering, the player it enters under and whether it enters tapped. The program goes
    /// on once the batch is applied.
    pub(crate) fn join_replaced(&mut self, next: Next) -> Next {
        let Next::Call(Frame::Program(mut pf), Frame::Propose(mut child)) = next else { return next };
        let was = match pf.replaced() {
            Some(was)
                if matches!(self.frames.last(), Some(Frame::Propose(_)))
                    && child
                        .queue
                        .iter()
                        .any(|p| matches!(p.event, Event::Move { object, .. } if object == was.object)) =>
            {
                was
            }
            _ => return Next::Call(Frame::Program(pf), Frame::Propose(child)),
        };
        let Some(Frame::Propose(f)) = self.frames.last_mut() else { unreachable!("checked") };
        let mut still_enters = false;
        for p in &mut child.queue {
            if let Event::Move { object, to, tapped, controller, .. } = &mut p.event
                && *object == was.object
            {
                if was.cause.is_discard() || matches!(was.cause, Cause::Sacrifice | Cause::Resolve) {
                    p.cause = was.cause;
                }
                if *to == Zone::Battlefield && was.to == Zone::Battlefield {
                    still_enters = true;
                    p.cause = was.cause;
                    *controller = controller.or(was.controller);
                    *tapped |= was.tapped;
                }
            }
        }
        if was.to == Zone::Battlefield && !still_enters {
            f.drop_companions(was.object);
        }
        f.queue.splice(0..0, child.queue);
        pf.joined();
        f.later.push(*pf);
        Next::Pop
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
    /// `entering`: the event puts counters on an object entering the battlefield in this batch,
    /// under that controller (122.6).
    fn replacements(
        &self,
        pend: &Pend,
        cause: Cause,
        entering: Option<(ObjectId, PlayerId)>,
    ) -> Vec<(EventRule, Vec<Value>)> {
        // 122.6, 614.12: the counters an object enters with go on the permanent as it would exist
        // on the battlefield; it is matched there (`in-zone battlefield`, its characteristics).
        if let Some((object, controller)) = entering {
            let hyp = self.project_hypothetical(object, controller).chars;
            self.hypothetical.set(Some(object));
            let out = self.matching_replacements(pend, cause, self.event_rules(), Some(&hyp));
            self.hypothetical.set(None);
            return out;
        }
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
        self.matching_replacements(pend, cause, rules, hyp.as_ref())
    }

    /// Of `rules`, the replacements whose pattern and condition match the event, with bindings;
    /// object predicates read through `hyp` where it has them.
    fn matching_replacements(
        &self,
        pend: &Pend,
        cause: Cause,
        rules: Vec<EventRule>,
        hyp: Option<&alloc::collections::BTreeMap<ObjectId, alloc::sync::Arc<crate::chars::Chars>>>,
    ) -> Vec<(EventRule, Vec<Value>)> {
        let mut out = Vec::new();
        for r in rules {
            let Rule::Replace { pattern, cond, .. } = &r.rule else { continue };
            if pend.applied.contains(&r.key) {
                continue;
            }
            // 614.12: of the entering permanent's own static abilities, only those that affect just
            // that permanent, not a general set that includes it (Orb of Dreams).
            if let Event::Move { object, to: Zone::Battlefield, .. } = pend.event
                && r.ctx.this == object
                && r.effect().is_none()
                && !pattern.object_pred.as_ref().is_some_and(only_this)
            {
                continue;
            }
            let Some(env) = self.pattern_env_in(pattern, &r, &pend.event, cause, hyp) else { continue };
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
        hyp: Option<&alloc::collections::BTreeMap<ObjectId, alloc::sync::Arc<crate::chars::Chars>>>,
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
            // 504.1: "a card except the first one they draw in each of their draw steps".
            (EventKind::Draw, Event::Draw { player, .. })
                if p.cause == Some(PatCause::NotFirstInDrawStep) && self.first_in_draw_step(*player, None) =>
            {
                None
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
                // 603.6: from (to) one of a set of zones, or none of them.
                if !crate::triggers::zone_in_set(p.from_set.as_deref(), from)
                    || !crate::triggers::zone_in_set(p.to_set.as_deref(), *to)
                {
                    return None;
                }
                match p.cause {
                    Some(PatCause::Discard) if !cause.is_discard() => return None,
                    Some(PatCause::DiscardByEffect) if cause != Cause::Discard => return None,
                    Some(PatCause::Cycle) if cause != Cause::Cycle => return None,
                    Some(PatCause::Resolve) if cause != Cause::Resolve => return None,
                    // 701.8a: every destruction, to forbid it or to replace it (umbra armor, 702.89a,
                    // which isn't regeneration).
                    Some(PatCause::Destroy) if !cause.is_destruction() => return None,
                    // 122.1c: not by a state-based action.
                    Some(PatCause::DestroyByEffect) if !matches!(cause, Cause::Destroy | Cause::DestroyNoRegen) => {
                        return None;
                    }
                    // 701.19c: a regeneration doesn't apply to a destruction that can't be
                    // regenerated, or to something that can't be.
                    Some(PatCause::Regenerable)
                        if !matches!(cause, Cause::Destroy | Cause::DestroyForDamage)
                            || self.has_mod(*object, &tcg_ir::Mod::CantBeRegenerated) =>
                    {
                        return None;
                    }
                    _ => {}
                }
                set(&mut env, p.object, Value::Object(*object));
                object_ok(&env, *object, &p.object_pred).then_some(env)
            }
            (EventKind::PutCounters, Event::PutCounters { object, kind, amount, by }) => {
                if p.counter.as_ref().is_some_and(|k| k != kind) {
                    return None;
                }
                if !self.put_by(p, r.ctx, &env, *by) {
                    return None;
                }
                // 122.6: counters put on a permanent, or on an object as it enters (read through
                // `hyp`): not on a card in exile or on its way there (suspend's time counters).
                if hyp.is_none() && self.state.object(*object).is_some_and(|o| o.zone != Zone::Battlefield) {
                    return None;
                }
                set(&mut env, p.object, Value::Object(*object));
                set(&mut env, p.amount, Value::Int(i64::from(*amount)));
                object_ok(&env, *object, &p.object_pred).then_some(env)
            }
            (EventKind::CreateTokens, Event::CreateTokens { card, controller, count, copy, plus, .. }) => {
                set(&mut env, p.player, Value::Player(*controller));
                set(&mut env, p.amount, Value::Int(i64::from(crate::event::token_count(*count, plus))));
                // `:of`: what the event would create (614.1a), any of its kinds.
                let of = p.object_pred.as_ref().is_none_or(|q| {
                    (*count > 0 && self.token_def_matches(r.ctx, &env, *card, *controller, copy.as_deref(), q))
                        || plus
                            .iter()
                            .any(|(c, k)| *k > 0 && self.token_def_matches(r.ctx, &env, *c, *controller, None, q))
                });
                (of && player_ok(&env, *controller)).then_some(env)
            }
            (EventKind::PutPlayerCounters, Event::PutPlayerCounters { player, kind, amount, by }) => {
                if p.counter.as_ref().is_some_and(|k| k != kind) {
                    return None;
                }
                if !self.put_by(p, r.ctx, &env, *by) {
                    return None;
                }
                set(&mut env, p.player, Value::Player(*player));
                set(&mut env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(&env, *player).then_some(env)
            }
            // 502.3 ("you may choose not to untap"): the untap step's untaps; "doesn't untap during
            // its controller's (your) untap step": the untap step of the permanent's controller; with
            // players (`:untap-step-of`), the untap step of one of them, whoever controls it.
            (EventKind::Untap, Event::Untap { object }) => {
                if p.cause == Some(PatCause::UntapStep) {
                    let active = self.state.active();
                    let whose = match &p.players {
                        Some(ps) => self.eval(r.ctx, &env, ps).players().contains(&active),
                        None => self.controller(*object) == active,
                    };
                    if self.state.step() != Some(crate::state::Step::Untap) || !whose {
                        return None;
                    }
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
                if !p.source_pred.as_ref().is_none_or(|q| self.source_matches(r.ctx, &env, *source, q)) {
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
            | Event::AddMana { player, .. }
            | Event::LoseGame { player, .. } => *player,
            Event::Move { object, .. } | Event::PutCounters { object, .. } | Event::Untap { object } => of(*object),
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
        // 120.3b, d, g: the source's controller puts the counters.
        let dealer = self.chars_or_lki(*source).map(|c| c.controller);
        // 120.3a; 120.3b, 702.90b: from a source with infect, poison counters instead of life loss.
        if let DamageTarget::Player(p) = to {
            out.push(if *infect {
                Event::PutPlayerCounters {
                    player: *p,
                    kind: alloc::string::String::from("poison"),
                    amount: *amount,
                    by: dealer,
                }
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
                    by: dealer,
                });
            }
        }
        // 120.3d, 702.90c: to a creature, from a source with wither or infect: -1/-1 counters.
        if let DamageTarget::Object(o) = to
            && (*wither || *infect)
            && self.chars(*o).is_some_and(|c| c.is(tcg_ir::CardType::Creature))
        {
            out.push(Event::PutCounters {
                object: *o,
                kind: alloc::string::String::from("-1/-1"),
                amount: *amount,
                by: dealer,
            });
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
        // (Lifelink's gain, 120.3f: `step_propose`, once for the batch.)
        out
    }
}
