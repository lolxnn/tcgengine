//! Finding the replacement and prevention rules that apply to a proposed event (614, 615), and
//! the `Forbid` rules that drop it (101.2).

use super::*;
use crate::chars::EventRule;
use crate::events::{Cause, DamageTarget, Event, LossReason};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::state::Zone;
use crate::value::Value;
use alloc::vec::Vec;
use tcg_ir::{EventPattern, Rule};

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
        hyp: Option<&crate::chars::CharsMap>,
    ) -> Option<Vec<Value>> {
        let size = match &r.rule {
            Rule::Replace { binds, .. } => *binds as usize,
            _ => 0,
        };
        let mut env = r.env.clone();
        if env.len() < size {
            env.resize(size, Value::None);
        }
        self.pattern_matches(p, r.ctx, &mut env, cause, e, crate::patterns::View::Proposed(hyp)).then_some(env)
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
