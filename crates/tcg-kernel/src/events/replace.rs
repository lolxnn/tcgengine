//! Finding the replacement and prevention rules that apply to a proposed event (614, 615), and
//! the `Forbid` rules that drop it (101.2).

use super::*;
use crate::chars::EventRule;
use crate::events::{Cause, DamageTarget, Event, LossReason};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::interp::zone_of;
use crate::state::Zone;
use crate::value::Value;
use alloc::vec::Vec;
use tcg_ir::{EventKind, EventPattern, PatCause, Rule};

impl Game {
    /// Whether a replacement or prevention rule would apply to a queued event.
    pub(super) fn rule_applies(&self, r: &EventRule, p: &Pend) -> bool {
        let Rule::Replace { pattern, cond, .. } = &r.rule else { return false };
        self.pattern_env(pattern, r, &p.event, p.cause)
            .is_some_and(|env| cond.as_ref().is_none_or(|c| self.eval(r.ctx, &env, c).truthy()))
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
    pub(super) fn replacements(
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
    pub(super) fn matching_replacements(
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
    pub(super) fn pattern_env(&self, p: &EventPattern, r: &EventRule, e: &Event, cause: Cause) -> Option<Vec<Value>> {
        self.pattern_env_in(p, r, e, cause, None)
    }

    /// `pattern_env`, with object predicates read through `hyp` (a hypothetical projection's
    /// characteristics) where it has them.
    pub(super) fn pattern_env_in(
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
                set(&mut env, p.amount, Value::Int(i64::from(crate::events::token_count(*count, plus))));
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
    pub(super) fn affected(&self, e: &Event) -> PlayerId {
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
}
