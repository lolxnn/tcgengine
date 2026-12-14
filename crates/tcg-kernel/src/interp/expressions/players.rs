//! Expressions (arch: engine.interp.expressions): Players: who, their life, whose turn it is.

use super::*;

impl Game {
    /// The value of an expression of this subfamily (see `eval_in`).
    pub(super) fn eval_players(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        e: &Expr,
    ) -> Value {
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        match e {
            Expr::CommandersOf(p) => Value::Objects(self.state.commanders_of(&ev(p).players())),
            // 107.3: X of the spell (or of the spell an entering permanent was).
            Expr::ActivePlayer => Value::Player(self.state.active()),
            Expr::YourTurn => Value::Bool(self.state.active() == ctx.you),
            // 103.4, 103.4c: the variant's starting life, else 20 (the setup's life totals).
            Expr::StartingLife(p) => match ev(p) {
                Value::Player(_) => Value::Int(self.setup().options.commander.map_or(20, |c| c.starting_life)),
                _ => Value::None,
            },
            Expr::CostOpponent(o, label) => ev(o)
                .objects()
                .first()
                .and_then(|o| self.state.cost_opponent(*o, label))
                .map_or(Value::None, Value::Player),
            // 802.2a: the player that creature attacks, or was attacking before it was removed.
            Expr::DefendingPlayerOf(a) => {
                ev(a).objects().first().and_then(|&a| self.defender_of(a)).map_or(Value::None, Value::Player)
            }
            // 506.2, 802.2a: the player `this` attacks (or was attacking); otherwise the defending
            // player when there is only one (two players, attack left or right). Recorded bound:
            // with several defending players and `this` not attacking, the controller would
            // choose one (802.2a); the value is none.
            Expr::DefendingPlayers => Value::Players(self.defending_players()),
            Expr::DefendingPlayer => {
                let only = || match self.defending_players().as_slice() {
                    [one] => Some(*one),
                    _ => None,
                };
                self.defender_of(ctx.this).or_else(only).map_or(Value::None, Value::Player)
            }
            Expr::During(st) => Value::Bool(self.state.step().map(crate::triggers::step_name) == Some(*st)),
            // 800.4i: a player who has left the game is among them too, for what they did this turn
            // ("if an opponent lost life this turn", as the rulings on such cards say): the
            // condition holds for them only if it read turn history, never for what they are now.
            Expr::SomePlayer { bind, over, cond } => {
                let now = ev(over).players();
                let all = {
                    let _departed = self.with_departed();
                    ev(over).players()
                };
                Value::Bool(all.into_iter().any(|p| {
                    let mut e = env.to_vec();
                    if e.len() <= bind.0 as usize {
                        e.resize(bind.0 as usize + 1, Value::None);
                    }
                    e[bind.0 as usize] = Value::Player(p);
                    let read = self.history_read.replace(false);
                    let holds = self.eval_in(cv, ctx, &e, cond).truthy();
                    let history = self.history_read.get();
                    self.history_read.set(read || history);
                    holds && (now.contains(&p) || history)
                }))
            }
            Expr::EnchantedPlayer => {
                // 608.2h
                match self.state.object(ctx.this) {
                    Some(o) => o.attached_player,
                    None => self.state.lki(ctx.this).and_then(|l| l.attached_player),
                }
                .map_or(Value::None, Value::Player)
            }
            Expr::You => Value::Player(ctx.you),
            Expr::Players => Value::Players(self.players_now()),
            // 101.4: turn order, starting with that player.
            Expr::PlayersFrom(p) => {
                let mut all = self.players_now();
                if let Some(&first) = ev(p).players().first()
                    && let Some(i) = all.iter().position(|q| *q == first)
                {
                    all.rotate_left(i);
                }
                Value::Players(all)
            }
            Expr::Opponents(of) => {
                let me = ev(of).players();
                Value::Players(self.players_now().into_iter().filter(|p| !me.contains(p)).collect())
            }
            Expr::ControllerOf(o) => match ev(o) {
                Value::Player(p) => Value::Player(p),
                v => v.objects().first().map_or(Value::None, |&id| Value::Player(self.controller_or_lki(cv, id))),
            },
            Expr::OwnerOf(o) => ev(o).objects().first().map_or(Value::None, |&id| match self.state.object(id) {
                Some(x) => Value::Player(x.owner),
                None => self.state.lki(id).map_or(Value::None, |l| Value::Player(l.owner)),
            }),
            Expr::PlayersOrObjects { objects, .. } | Expr::PlayersAmongOr { objects, .. } => {
                // Only used as a target set; see `target_candidates`.
                ev(objects)
            }
            Expr::LifeCanChange(p) => Value::Bool(ev(p).players().first().is_some_and(|&p| {
                !self
                    .legal_mods(crate::chars::Subject::Player(p))
                    .iter()
                    .any(|(m, _)| *m == tcg_ir::Mod::LifeCantChange)
            })),
            // 119.7, 119.8, 701.12c: the gain or loss it takes isn't forbidden.
            Expr::LifeCanBecome(p, n) => Value::Bool(ev(p).players().first().is_some_and(|&p| {
                let d = ev(n).int() - self.state.player(p).life;
                let amount = d.unsigned_abs().min(u64::from(u32::MAX)) as u32;
                let e = match d.cmp(&0) {
                    core::cmp::Ordering::Equal => return true,
                    core::cmp::Ordering::Greater => crate::events::Event::LifeGain { player: p, amount },
                    core::cmp::Ordering::Less => crate::events::Event::LifeLoss { player: p, amount },
                };
                !self.forbidden(&e, crate::events::Cause::Effect)
            })),
            Expr::Life(p) => ev(p).players().first().map_or(Value::Int(0), |&p| Value::Int(self.state.player(p).life)),
            Expr::PlayersExcept(a, without) => {
                let without = ev(without).players();
                Value::Players(ev(a).players().into_iter().filter(|p| !without.contains(p)).collect())
            }
            _ => unreachable!("not an expression of players"),
        }
    }
}
