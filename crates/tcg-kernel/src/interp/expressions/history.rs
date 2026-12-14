//! Expressions (arch: engine.interp.expressions): History: what happened this turn and this game.

use super::*;

impl Game {
    /// The value of an expression of this subfamily (see `eval_in`).
    pub(super) fn eval_history(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        e: &Expr,
    ) -> Value {
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        match e {
            Expr::CommanderCasts(x) => match ev(x) {
                v @ (Value::Object(_) | Value::Objects(_)) => {
                    Value::Int(v.objects().iter().map(|&o| i64::from(self.state.commander_casts(o))).sum())
                }
                v => Value::Int(i64::from(self.state.commander_casts_by(&v.players()))),
            },
            Expr::TimesResolvedThisTurn => Value::Int(self.times_resolved_this_turn(ctx.this) as i64),
            Expr::ActionTimes(p, action) => {
                let mods = ev(p).players().first().map(|&p| self.legal_mods(crate::chars::Subject::Player(p)));
                Value::Int(
                    mods.unwrap_or_default()
                        .iter()
                        .map(|(m, _)| match m {
                            tcg_ir::Mod::RepeatAction(a, n) if a == action => i64::from(*n),
                            _ => 1,
                        })
                        .product(),
                )
            }
            Expr::AttackedThisCombat(p) => {
                let log = self.state.log();
                let began = log
                    .iter()
                    .rposition(|e| {
                        matches!(e.env.event, Event::StepBegan { step: crate::state::Step::BeginningOfCombat })
                    })
                    .unwrap_or(log.len());
                let by = ev(p).players();
                let mut out = Vec::new();
                for e in log[began..].iter().filter(|e| !e.undone) {
                    // 508.1: only the active player declares attackers.
                    if let Event::AttackerDeclared { defender: d, planeswalker: None, .. } = e.env.event
                        && by.contains(&self.state.active())
                        && !out.contains(&d)
                    {
                        out.push(d);
                    }
                }
                Value::Players(out)
            }
            Expr::ThisTurn(p) | Expr::LastTurn(p) | Expr::ThisGame(p) => {
                let _departed = self.with_departed();
                let log = self.state.log();
                let began =
                    |before: usize| log[..before].iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. }));
                let (start, end) = match e {
                    Expr::ThisTurn(_) => (began(log.len()).map_or(0, |i| i + 1), log.len()),
                    Expr::ThisGame(_) => (0, log.len()),
                    // The previous turn: between the last two turn beginnings (none on turn 1).
                    // On the first turn there is no previous turn: the value is none, and a
                    // comparison with it is false ("if no spells were cast last turn" doesn't hold
                    // on turn 1; owner decision 2026-11-23, the CR doesn't say).
                    _ => match began(log.len()).and_then(|this| began(this).map(|i| (i + 1, this))) {
                        Some(range) => range,
                        None => return Value::None,
                    },
                };
                let n = self.count_turn_matches(p, ctx, env, start, end);
                Value::Int(n as i64)
            }
            // 608.2i: the sum over this turn's matching events, each object read as the event
            // found it (a spell's mana value with its {X} as chosen, 202.3e), else as it is now.
            Expr::ThisTurnTotal(p, x) => {
                let _departed = self.with_departed();
                let log = self.state.log();
                let start =
                    log.iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
                let matched = self.turn_matches(p, ctx, env, start, log.len());
                let total: i64 = matched
                    .iter()
                    .map(|(env2, then)| {
                        let cv = |id: ObjectId| then.get(&id).cloned().or_else(|| cv(id));
                        self.eval_in(&cv, ctx, env2, x).int()
                    })
                    .sum();
                Value::Int(total)
            }
            Expr::LifeThisTurn(ps, gained) => {
                let ps = {
                    let _departed = self.with_departed();
                    ev(ps).players()
                };
                let log = self.state.log();
                let start =
                    log.iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
                let n: u64 = log[start..]
                    .iter()
                    .filter(|e| !e.undone)
                    .map(|e| match (&e.env.event, gained) {
                        (Event::LifeGain { player, amount }, true) | (Event::LifeLoss { player, amount }, false)
                            if ps.contains(player) =>
                        {
                            u64::from(*amount)
                        }
                        _ => 0,
                    })
                    .sum();
                Value::Int(n as i64)
            }
            Expr::DealtDamageThisTurn(ps) => {
                let _departed = self.with_departed();
                Value::Bool(ev(ps).players().iter().any(|p| self.state.damaged_this_turn(*p)))
            }
            Expr::ExcessDamage(x) => {
                let t = ev(x).objects().first().copied();
                // 120.10: the excess of the most recent damage dealt to it; a damage event with none
                // (no `ExcessDamage` result follows it) is 0, not an earlier one's; "dealt this way" is
                // what the resolving spell or ability dealt, nothing if it dealt it no damage.
                let from = self.dealt_this_way_from();
                let n = t.and_then(|t| {
                    self.state.log()[from..].iter().rev().filter(|e| !e.undone).find_map(|e| match e.env.event {
                        Event::ExcessDamage { object, amount } if object == t => Some(amount),
                        Event::Damage { to: crate::events::DamageTarget::Object(o), .. } if o == t => Some(0),
                        _ => None,
                    })
                });
                Value::Int(i64::from(n.unwrap_or(0)))
            }
            Expr::CastBefore(x) => {
                let log = self.state.log();
                let spell = ev(x).objects().first().copied();
                let at = spell.and_then(|s| {
                    log.iter().rposition(|e| !e.undone && matches!(e.env.event, Event::Cast { spell: t } if t == s))
                });
                match at {
                    Some(at) => {
                        let start = log[..at]
                            .iter()
                            .rposition(|e| matches!(e.env.event, Event::TurnBegan { .. }))
                            .map_or(0, |i| i + 1);
                        Value::Int(
                            log[start..at]
                                .iter()
                                .filter(|e| !e.undone && matches!(e.env.event, Event::Cast { .. }))
                                .count() as i64,
                        )
                    }
                    None => Value::Int(0),
                }
            }
            _ => unreachable!("not an expression of history"),
        }
    }
}
