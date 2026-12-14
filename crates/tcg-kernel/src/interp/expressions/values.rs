//! Expressions (arch: engine.interp.expressions): Values and arithmetic: literals, bindings, numbers, comparisons, connectives.

use super::*;

impl Game {
    /// The value of an expression of this subfamily (see `eval_in`).
    pub(super) fn eval_values(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        e: &Expr,
    ) -> Value {
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        match e {
            Expr::Int(n) => Value::Int(*n),
            Expr::Bool(b) => Value::Bool(*b),
            // Read later, among the keyword's own bindings: what it reads here is fixed now (a chosen
            // color), and the object the keyword is given to is then `this`.
            Expr::PredLit(p) => Value::Pred(alloc::sync::Arc::new(tcg_ir::normal::with_values(p, &|x| match x {
                Expr::Var(_) | Expr::Chosen => match ev(x) {
                    Value::Int(n) => Some(Expr::Int(n)),
                    Value::Pred(q) => Some(Expr::PredLit(Box::new((*q).clone()))),
                    _ => None,
                },
                Expr::It if ctx.it.is_some() => Some(Expr::This),
                _ => None,
            }))),
            Expr::CostLit(c) => Value::Cost(alloc::sync::Arc::new((**c).clone())),
            Expr::Mana(m) => Value::Mana(*m),
            Expr::ManaTimes(m, n) => {
                let k = ev(n).int().clamp(0, 1000) as u32;
                match ev(m) {
                    Value::Mana(c) => {
                        let mut t = c;
                        t.generic = c.generic * k;
                        t.x = c.x * k;
                        t.colorless = c.colorless * k;
                        t.snow = c.snow * k;
                        for i in 0..5 {
                            t.colored[i] = c.colored[i] * k;
                            t.phyrexian[i] = c.phyrexian[i] * k;
                            t.twobrid[i] = (u32::from(c.twobrid[i]) * k).min(255) as u8;
                        }
                        for i in 0..10 {
                            t.hybrid[i] = (u32::from(c.hybrid[i]) * k).min(255) as u8;
                        }
                        Value::Mana(t)
                    }
                    v => v,
                }
            }
            // 800.4i: over players, as `SomePlayer`: one who has left the game counts too, but only
            // for a value that read turn history ("for each opponent who lost life this turn").
            Expr::MaxOver { bind, over, value } | Expr::SumOver { bind, over, value } => {
                let o = ev(over);
                let now = o.players();
                let departed: Vec<PlayerId> = if !o.objects().is_empty() {
                    Vec::new()
                } else {
                    let _departed = self.with_departed();
                    ev(over).players().into_iter().filter(|p| !now.contains(p)).collect()
                };
                let items: Vec<(Value, bool)> = now
                    .iter()
                    .map(|&p| (Value::Player(p), false))
                    .chain(departed.into_iter().map(|p| (Value::Player(p), true)))
                    .chain(o.objects().into_iter().map(|x| (Value::Object(x), false)))
                    .collect();
                let vals = items.into_iter().filter_map(|(v, gone)| {
                    let mut e = env.to_vec();
                    if e.len() <= bind.0 as usize {
                        e.resize(bind.0 as usize + 1, Value::None);
                    }
                    e[bind.0 as usize] = v;
                    let read = self.history_read.replace(false);
                    let n = self.eval_in(cv, ctx, &e, value).int();
                    let history = self.history_read.get();
                    self.history_read.set(read || history);
                    (!gone || history).then_some(n)
                });
                Value::Int(if matches!(e, Expr::SumOver { .. }) { vals.sum() } else { vals.max().unwrap_or(0) })
            }
            // 107.3: the announced X of this spell; for an ability (whose `this` is its source),
            // of the ability resolving now, else of its topmost ability on the stack (the one
            // being activated, 601.2a: its targets may depend on X).
            Expr::X => {
                if let Some((o, x)) = self.x_probe.get()
                    && o == ctx.this
                {
                    return Value::Int(i64::from(x));
                }
                let resolving = self.frames.iter().rev().find_map(|f| match f {
                    crate::frames::Frame::Resolve { object, .. } => Some(*object),
                    _ => None,
                });
                let own_ability = || {
                    self.state.stack().iter().rev().copied().find(|&o| {
                        self.state.stack_data(o).is_some_and(|d| d.ability.is_some_and(|(src, _)| src == ctx.this))
                    })
                };
                let x = self
                    .state
                    .stack_data(ctx.this)
                    .map(|d| d.x)
                    .or_else(|| {
                        resolving
                            .filter(|&o| {
                                self.state.stack_data(o).is_some_and(|d| d.ability.is_some_and(|(s, _)| s == ctx.this))
                            })
                            .or_else(own_ability)
                            .and_then(|o| self.state.stack_data(o))
                            .map(|d| match d.ability {
                                // 107.3m: an enters-the-battlefield trigger referring to X uses
                                // the X of the spell that became the permanent (Verdeloth's
                                // "Kicker {X}"; found by XMage's RosheenMeandererManaXTest).
                                Some((src, i)) if self.enters_trigger(src, i) => self.cast_x(src).unwrap_or(d.x),
                                _ => d.x,
                            })
                    })
                    // 611.2d: an effect the spell or ability created keeps the X it had then.
                    .or_else(|| self.state.effects().iter().rev().find(|e| e.ctx.this == ctx.this).map(|e| e.x))
                    .unwrap_or(0);
                Value::Int(i64::from(x))
            }
            Expr::Var(b) => env.get(b.0 as usize).cloned().unwrap_or_default(),
            Expr::Add(a, b) => Value::Int(ev(a).int().saturating_add(ev(b).int())),
            Expr::Sub(a, b) => Value::Int(ev(a).int().saturating_sub(ev(b).int())),
            Expr::Mul(a, b) => Value::Int(ev(a).int().saturating_mul(ev(b).int())),
            Expr::Div(a, b) => Value::Int(ev(a).int().checked_div(ev(b).int()).unwrap_or(0)),
            Expr::Share { shares, target } => {
                let t = match ev(target) {
                    Value::Object(o) => Some(crate::protocol::TargetChoice::Object(o)),
                    Value::Player(p) => Some(crate::protocol::TargetChoice::Player(p)),
                    _ => None,
                };
                match env.get(shares.0 as usize) {
                    Some(Value::Shares(v)) => {
                        Value::Int(i64::from(v.iter().find(|x| Some(x.0) == t).map_or(0, |x| x.1)))
                    }
                    _ => Value::Int(0),
                }
            }
            Expr::Compare(op, a, b) => {
                let (x, y) = (ev(a), ev(b));
                // A count of the previous turn's events on the first turn (none): the comparison
                // is false whatever the operator.
                let no_last_turn = |e: &Expr, v: &Value| matches!(e, Expr::LastTurn(_)) && matches!(v, Value::None);
                Value::Bool(!no_last_turn(a, &x) && !no_last_turn(b, &y) && cmp(*op, x.int(), y.int()))
            }
            Expr::And(xs) => Value::Bool(xs.iter().all(|x| ev(x).truthy())),
            Expr::Or(xs) => Value::Bool(xs.iter().any(|x| ev(x).truthy())),
            Expr::Not(x) => Value::Bool(!ev(x).truthy()),
            Expr::When(c, set) => {
                if ev(c).truthy() {
                    ev(set)
                } else {
                    Value::None
                }
            }
            _ => unreachable!("not an expression of values"),
        }
    }
}
