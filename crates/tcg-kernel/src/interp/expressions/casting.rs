//! Expressions (arch: engine.interp.expressions): Casting and payment: the mana spent, the costs paid, kicker.

use super::*;

impl Game {
    /// The value of an expression of this subfamily (see `eval_in`).
    pub(super) fn eval_casting(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        e: &Expr,
    ) -> Value {
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        match e {
            Expr::Kicked => Value::Bool(self.kicked(ctx.this)),
            Expr::TimesKicked => Value::Int(self.times_kicked(ctx.this) as i64),
            Expr::ColorsSpent(x) => {
                let s = ev(x).objects().first().map(|&o| self.state.mana_spent(o)).unwrap_or_default();
                Value::Int(s[..5].iter().filter(|n| **n > 0).count() as i64)
            }
            Expr::PaidWith(o) => {
                Value::Objects(ev(o).objects().first().map(|o| self.state.paid_with(*o)).unwrap_or_default())
            }
            Expr::ManaPotential(p) => {
                let p = ev(p).players().first().copied().unwrap_or(ctx.you);
                Value::Int(i64::from(self.mana_potential(p)))
            }
            Expr::TimesPaid(o, label) => {
                Value::Int(ev(o).objects().first().map_or(0, |&o| self.state.times_paid(o, label)) as i64)
            }
            Expr::ManaSpent(x, color, Some(from)) => {
                let s = ev(x).objects().first().map(|&o| self.state.mana_spent_from(o)).unwrap_or_default();
                Value::Int(
                    s.iter()
                        .filter(|(c, src)| color.is_none_or(|k| *c == k) && crate::cast::source_from(src, from))
                        .count() as i64,
                )
            }
            Expr::ManaSpent(x, color, None) => {
                let s = ev(x).objects().first().map(|&o| self.state.mana_spent(o)).unwrap_or_default();
                Value::Int(match color {
                    Some(c) => i64::from(s[usize::from(*c).min(5)]),
                    None => s.iter().map(|&n| i64::from(n)).sum(),
                })
            }
            _ => unreachable!("not an expression of casting"),
        }
    }
}
