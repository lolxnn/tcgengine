//! Applying a replacement to an event: rewriting it, a shield's use (615.7), an `instead` program
//! and the events that join the replaced one's batch (614.1a, 614.5).

use super::*;
use crate::chars::EventRule;
use crate::events::{Cause, DamageTarget, Event, Position};
use crate::frames::{Frame, Next};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::interp::{Prog, ProgFrame, zone_of};
use crate::protocol::{DecisionKind, Reason};
use crate::state::Zone;
use crate::value::Value;
use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use tcg_ir::{Change, ReplaceAction, Rule};

impl Game {
    pub(super) fn replace_first(
        &mut self,
        f: &mut Box<ProposeFrame>,
        rule: EventRule,
        env: Vec<Value>,
    ) -> Option<Next> {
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
                Event::CreateTokens { count, plus, .. } => n.saturating_add(crate::events::token_count(*count, plus)),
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
                                n.saturating_add(crate::events::token_count(*count, plus))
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
    pub(super) fn apply_shield(&mut self, f: &mut Box<ProposeFrame>, rule: EventRule, env: Vec<Value>, n: u32) {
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

    /// 508.4: the permanent whose entering is first in the queue, to enter attacking: the player
    /// it enters under, and what they may choose. Nothing when it can't: not during combat, for a
    /// noncreature (506.3a), for another than the attacking player (506.3b), or when it enters
    /// attacking already.
    pub(super) fn enters_attacking(
        &self,
        f: &ProposeFrame,
    ) -> Option<(ObjectId, PlayerId, Vec<crate::protocol::TargetChoice>)> {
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
    pub(super) fn join_attack(&self, f: &mut ProposeFrame, object: ObjectId, t: crate::protocol::TargetChoice) {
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
    pub(super) fn additional_effect(&self, a: Additional) -> ProgFrame {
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
}
