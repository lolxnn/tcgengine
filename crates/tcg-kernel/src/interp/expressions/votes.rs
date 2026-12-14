//! Expressions (arch: engine.interp.expressions): Votes and designations: votes, the monarch, the city's blessing, day and night.

use super::*;

impl Game {
    /// The value of an expression of this subfamily (see `eval_in`).
    pub(super) fn eval_votes(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        e: &Expr,
    ) -> Value {
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        match e {
            // 701.38d: the votes a player casts, and those they may.
            Expr::VotesCast(p, optional) => {
                let Some(&p) = ev(p).players().first() else { return Value::Int(0) };
                let extra: u32 = self
                    .legal_mods_env(crate::chars::Subject::Player(p))
                    .iter()
                    .filter_map(|(m, ..)| match m {
                        tcg_ir::Mod::ExtraVote { n, optional: o } if o == optional => Some(*n),
                        _ => None,
                    })
                    .sum();
                Value::Int(i64::from(extra) + i64::from(!*optional))
            }
            // 701.38: the votes for a choice, cast by a player.
            Expr::VotesFor { votes, choice, by } => {
                let Value::Votes(v) = ev(votes) else { return Value::Int(0) };
                let choice = choice.as_ref().map(|c| ev(c));
                let by = by.as_ref().map(|b| ev(b).players());
                let n = v
                    .iter()
                    .filter(|(p, c)| {
                        choice.as_ref().is_none_or(|x| vote_matches(c, x)) && by.as_ref().is_none_or(|b| b.contains(p))
                    })
                    .count();
                Value::Int(n as i64)
            }
            // 701.38: what got the most votes, or tied for the most.
            Expr::MostVoted(votes) => {
                let Value::Votes(v) = ev(votes) else { return Value::None };
                let mut tally: Vec<(Value, usize)> = Vec::new();
                for (_, c) in &v {
                    match tally.iter_mut().find(|(x, _)| x == c) {
                        Some((_, n)) => *n += 1,
                        None => tally.push((c.clone(), 1)),
                    }
                }
                let most = tally.iter().map(|(_, n)| *n).max().unwrap_or(0);
                let top = tally.into_iter().filter(|(_, n)| *n == most).map(|(c, _)| c);
                if v.iter().any(|(_, c)| matches!(c, Value::Player(_))) {
                    Value::Players(top.flat_map(|c| c.players()).collect())
                } else {
                    Value::Objects(top.flat_map(|c| c.objects()).collect())
                }
            }
            Expr::HasCityBlessing(p) => Value::Bool(ev(p).players().first().is_some_and(|p| self.state.blessed(*p))),
            // 732.1
            Expr::IsDayNight(night) => Value::Bool(
                self.state.day_night()
                    == Some(if *night { crate::state::DayNight::Night } else { crate::state::DayNight::Day }),
            ),
            Expr::IsMonarch(p) => {
                Value::Bool(ev(p).players().first().is_some_and(|p| self.state.monarch() == Some(*p)))
            }
            Expr::DesignationValue(o, n) => {
                let id = ev(o).objects().first().copied();
                Value::Int(id.and_then(|i| self.state.designation(i, n)).unwrap_or(0))
            }
            _ => unreachable!("not an expression of votes"),
        }
    }
}
