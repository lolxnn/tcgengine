//! Evaluating expressions and predicates (ir-v2 §7): values, object sets, counts, characteristics
//! (projected, or last known information, 608.2h), and whether an object matches a predicate.

use super::*;
use crate::invariants::Why;

/// 701.38: whether a vote (an option's number, an object, a player) is for `x`.
fn vote_matches(vote: &Value, x: &Value) -> bool {
    match vote {
        Value::Int(n) => matches!(x, Value::Int(m) if m == n),
        Value::Object(o) => x.objects().contains(o),
        Value::Player(p) => x.players().contains(p),
        _ => false,
    }
}

impl Game {
    pub(crate) fn eval(&self, ctx: Ctx, env: &[Value], e: &Expr) -> Value {
        self.eval_in(&|id| self.chars(id), ctx, env, e)
    }

    /// Evaluate against a characteristics view: the projection, or inside the layer loop the
    /// partial projection (v0.5 §5.4.4).
    pub(crate) fn eval_in(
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
            Expr::CommandersOf(p) => Value::Objects(self.state.commanders_of(&ev(p).players())),
            Expr::CommanderCasts(x) => match ev(x) {
                v @ (Value::Object(_) | Value::Objects(_)) => {
                    Value::Int(v.objects().iter().map(|&o| i64::from(self.state.commander_casts(o))).sum())
                }
                v => Value::Int(i64::from(self.state.commander_casts_by(&v.players()))),
            },
            Expr::This => Value::Object(ctx.this),
            Expr::It => ctx.it.map_or(Value::None, Value::Object),
            // 107.3: X of the spell (or of the spell an entering permanent was).
            Expr::ActivePlayer => Value::Player(self.state.active()),
            Expr::YourTurn => Value::Bool(self.state.active() == ctx.you),
            Expr::Kicked => Value::Bool(self.kicked(ctx.this)),
            Expr::CountersOfKind(o, i) => {
                let i = ev(i).int();
                // 608.2h: a departed object's counters as it last existed.
                let mut kinds: Vec<(alloc::string::String, u32)> = ev(o)
                    .objects()
                    .first()
                    .and_then(|&o| match self.state.object(o) {
                        Some(x) => Some(&x.counters),
                        None => self.state.lki(o).map(|l| &l.counters),
                    })
                    .map(|c| c.iter().filter(|c| c.1 > 0).cloned().collect())
                    .unwrap_or_default();
                kinds.sort();
                Value::Int(usize::try_from(i).ok().and_then(|i| kinds.get(i)).map_or(0, |k| i64::from(k.1)))
            }
            Expr::TimesKicked => Value::Int(self.times_kicked(ctx.this) as i64),
            Expr::TimesResolvedThisTurn => Value::Int(self.times_resolved_this_turn(ctx.this) as i64),
            // 103.4, 103.4c: the variant's starting life, else 20 (the setup's life totals).
            Expr::StartingLife(p) => match ev(p) {
                Value::Player(_) => Value::Int(self.setup().options.commander.map_or(20, |c| c.starting_life)),
                _ => Value::None,
            },
            Expr::ColorsSpent(x) => {
                let s = ev(x).objects().first().map(|&o| self.state.mana_spent(o)).unwrap_or_default();
                Value::Int(s[..5].iter().filter(|n| **n > 0).count() as i64)
            }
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
            Expr::PaidWith(o) => {
                Value::Objects(ev(o).objects().first().map(|o| self.state.paid_with(*o)).unwrap_or_default())
            }
            // 702.167c
            Expr::UsedToCraft(o) => {
                Value::Objects(ev(o).objects().first().map(|o| self.state.used_to_craft(*o)).unwrap_or_default())
            }
            Expr::HasCityBlessing(p) => Value::Bool(ev(p).players().first().is_some_and(|p| self.state.blessed(*p))),
            Expr::CostOpponent(o, label) => ev(o)
                .objects()
                .first()
                .and_then(|o| self.state.cost_opponent(*o, label))
                .map_or(Value::None, Value::Player),
            // 732.1
            Expr::IsDayNight(night) => Value::Bool(
                self.state.day_night()
                    == Some(if *night { crate::state::DayNight::Night } else { crate::state::DayNight::Day }),
            ),
            Expr::IsMonarch(p) => {
                Value::Bool(ev(p).players().first().is_some_and(|p| self.state.monarch() == Some(*p)))
            }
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
            // 202.1: no mana cost is no value (a spell with none can't be cast for "its mana
            // cost", e.g. with a granted flashback).
            // A card that has since moved (exiled to pay a cost): the card it became (400.7j).
            Expr::ManaCostOf(o) => ev(o)
                .objects()
                .first()
                .and_then(|&o| cv(o).or_else(|| self.state.follow(o, Why::CostMoved).and_then(cv)))
                .and_then(|c| c.mana_cost)
                .map_or(Value::None, Value::Mana),
            Expr::CanSearch(p) => Value::Players(
                ev(p)
                    .players()
                    .into_iter()
                    .filter(|&q| {
                        !self
                            .legal_mods(crate::chars::Subject::Player(q))
                            .iter()
                            .any(|(m, _)| *m == tcg_ir::Mod::CantSearch)
                    })
                    .collect(),
            ),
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
            Expr::LibraryUntil(p, q) => {
                let Some(&pl) = ev(p).players().first() else { return Value::Objects(Vec::new()) };
                let mut out = Vec::new();
                // The top of a library is its last element.
                for &o in self.state.player(pl).library.iter().rev() {
                    out.push(o);
                    if self.matches(ctx, env, o, q) {
                        break;
                    }
                }
                Value::Objects(out)
            }
            // "Until you exile cards with total mana value N or greater": the top cards down to the
            // one that brings their total to N (a card's mana value in the library, {X} as 0, 202.3e).
            Expr::LibraryUntilTotal(p, n) => {
                let Some(&pl) = ev(p).players().first() else { return Value::Objects(Vec::new()) };
                let n = ev(n).int();
                let mut out = Vec::new();
                let mut total = 0i64;
                for &o in self.state.player(pl).library.iter().rev() {
                    out.push(o);
                    total += i64::from(cv(o).map_or(0, |c| c.mana_value));
                    if total >= n {
                        break;
                    }
                }
                Value::Objects(out)
            }
            Expr::AttackTarget(o) => {
                let combat = self.state.combat();
                let attacking = |a: &ObjectId| {
                    combat.is_some_and(|c| {
                        c.attackers.iter().any(|x| x.0 == *a) || c.at_planeswalker.iter().any(|x| x.0 == *a)
                    })
                };
                let Some(a) = ev(o).objects().into_iter().find(attacking) else { return Value::None };
                match combat.and_then(|c| c.at_planeswalker.iter().find(|x| x.0 == a).map(|x| x.1)) {
                    // 506.4c: one removed from combat isn't attacked any more.
                    Some(pw)
                        if combat.is_some_and(|c| c.lost_targets.contains(&pw))
                            || !self.state.battlefield().contains(&pw)
                            || !cv(pw).is_some_and(|c| c.is(tcg_ir::CardType::Planeswalker)) =>
                    {
                        Value::None
                    }
                    Some(pw) => Value::Object(pw),
                    None => combat
                        .and_then(|c| c.attackers.iter().find(|x| x.0 == a).map(|x| x.1))
                        .map_or(Value::None, Value::Player),
                }
            }
            Expr::ManaPotential(p) => {
                let p = ev(p).players().first().copied().unwrap_or(ctx.you);
                Value::Int(i64::from(self.mana_potential(p)))
            }
            Expr::During(st) => Value::Bool(self.state.step().map(crate::triggers::step_name) == Some(*st)),
            Expr::Linked => Value::Objects(
                self.state
                    .links()
                    .iter()
                    .filter(|l| l.0 == ctx.this && self.state.object(l.1).is_some())
                    .map(|l| l.1)
                    .collect(),
            ),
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
            // 608.2h: of a permanent that left, what it last remembered.
            Expr::Chosen => self
                .state
                .memory(ctx.this)
                .or_else(|| self.state.lki(ctx.this).and_then(|l| l.memory.as_ref()))
                .cloned()
                .unwrap_or_default(),
            // 607.2, 608.2h: the same for objects, read as they last existed.
            Expr::RememberedObjects(o) => Value::Objects(
                ev(o)
                    .objects()
                    .first()
                    .and_then(|&o| {
                        self.state.memory(o).or_else(|| self.state.lki(o).and_then(|l| l.memory.as_ref())).cloned()
                    })
                    .filter(|v| matches!(v, Value::Objects(_)))
                    .map(|v| v.objects())
                    .unwrap_or_default(),
            ),
            Expr::TimesPaid(o, label) => {
                Value::Int(ev(o).objects().first().map_or(0, |&o| self.state.times_paid(o, label)) as i64)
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
            Expr::Counters(o, k) => {
                let v = ev(o);
                let n = match v.players().first() {
                    Some(&p) if v.objects().is_empty() => self.player_counters(p, k),
                    _ => v.objects().first().map_or(0, |&id| self.counters_on(id, k)),
                };
                Value::Int(i64::from(n))
            }
            // 608.2h: what it was attached to, if it has left.
            Expr::Enchanted => match self.state.object(ctx.this) {
                Some(o) => o.attached,
                None => self.state.lki(ctx.this).and_then(|l| l.attached_to),
            }
            .map_or(Value::None, Value::Object),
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
            Expr::UnlockedDoors(x) => {
                Value::Int(ev(x).objects().iter().map(|&o| i64::from(self.state.unlocked(o).count_ones())).sum())
            }
            Expr::Saddlers(o) => {
                Value::Objects(ev(o).objects().first().map(|&x| self.state.saddlers(x)).unwrap_or_default())
            }
            Expr::PairedWith(o) => {
                Value::Objects(ev(o).objects().first().and_then(|&x| self.paired_with_by(x, &cv)).into_iter().collect())
            }
            // 702.99b-c
            Expr::EncodedOn(c) => {
                Value::Objects(ev(c).objects().first().and_then(|&x| self.state.encoded_on(x)).into_iter().collect())
            }
            Expr::EnchantedPlayer => {
                // 608.2h
                match self.state.object(ctx.this) {
                    Some(o) => o.attached_player,
                    None => self.state.lki(ctx.this).and_then(|l| l.attached_player),
                }
                .map_or(Value::None, Value::Player)
            }
            // 400.7e, 400.7f, 400.7j: found only in a public zone.
            Expr::NewObject(o) => ev(o)
                .objects()
                .first()
                .and_then(|&id| self.state.follow(id, Why::NewObjectForm))
                .filter(|&n| self.state.object(n).is_some_and(|x| x.zone.is_public()))
                .map_or(Value::None, Value::Object),
            Expr::Was(o, p) => Value::Bool(ev(o).objects().first().is_some_and(|&id| {
                let last = |x: ObjectId| cv(x).or_else(|| self.state.lki(x).map(|l| l.chars.clone()));
                self.matches_in(&last, ctx, env, id, p)
            })),
            Expr::Holds(o, p) => Value::Bool(
                ev(o)
                    .objects()
                    .first()
                    .is_some_and(|&id| self.state.object(id).is_some() && self.matches_in(cv, ctx, env, id, p)),
            ),
            Expr::You => Value::Player(ctx.you),
            Expr::Var(b) => env.get(b.0 as usize).cloned().unwrap_or_default(),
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
            Expr::Objects { zones, owner, pred } => {
                let owners = match owner {
                    Some(o) => ev(o).players(),
                    None => self.state.turn_order_from(self.state.active()),
                };
                let mut out = Vec::new();
                for z in zones {
                    let ids: Vec<ObjectId> = match z {
                        // 614.12: a hypothetical projection sees the entering object there.
                        ZoneName::Battlefield => {
                            let mut v = self.state.battlefield().to_vec();
                            v.extend(self.hypothetical.get().filter(|h| !v.contains(h)));
                            v
                        }
                        ZoneName::Stack => self
                            .state
                            .stack()
                            .iter()
                            .rev()
                            .copied()
                            .filter(|&o| self.state.object(o).is_some_and(|x| x.instance != NO_INSTANCE))
                            .collect(),
                        ZoneName::Exile => self.state.exile().to_vec(),
                        // 408: cards in the command zone (not emblems: they aren't cards, 114.5).
                        ZoneName::Command => self
                            .state
                            .command()
                            .iter()
                            .copied()
                            .filter(|&o| self.state.object(o).is_some_and(|x| !x.emblem))
                            .collect(),
                        ZoneName::Hand => owners.iter().flat_map(|&p| self.state.player(p).hand.clone()).collect(),
                        ZoneName::Library => owners
                            .iter()
                            .flat_map(|&p| self.state.player(p).library.iter().rev().copied().collect::<Vec<_>>())
                            .collect(),
                        ZoneName::Graveyard => {
                            owners.iter().flat_map(|&p| self.state.player(p).graveyard.clone()).collect()
                        }
                    };
                    let owned = |id: ObjectId| {
                        owner.is_none() || self.state.object(id).is_some_and(|o| owners.contains(&o.owner))
                    };
                    out.extend(ids.into_iter().filter(|&id| owned(id) && self.matches_in(cv, ctx, env, id, pred)));
                }
                Value::Objects(out)
            }
            Expr::PlayersOrObjects { objects, .. } | Expr::PlayersAmongOr { objects, .. } => {
                // Only used as a target set; see `target_candidates`.
                ev(objects)
            }
            Expr::TopOfLibrary(p, n) => {
                let lib = ev(p).players().first().map(|&p| self.state.player(p).library.clone()).unwrap_or_default();
                let n = ev(n).int().max(0) as usize;
                Value::Objects(lib.iter().rev().take(n).copied().collect())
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
            // The library's first element is its bottom.
            Expr::BottomOfLibrary(p, n) => {
                let lib = ev(p).players().first().map(|&p| self.state.player(p).library.clone()).unwrap_or_default();
                let n = ev(n).int().max(0) as usize;
                Value::Objects(lib.iter().take(n).copied().collect())
            }
            Expr::Count(s) => {
                let v = ev(s);
                Value::Int((v.objects().len() + v.players().len()) as i64)
            }
            Expr::Power(o) => {
                ev(o).objects().first().map_or(Value::Int(0), |&id| Value::Int(i64::from(self.power_or_lki(cv, id))))
            }
            Expr::Toughness(o) => ev(o).objects().first().map_or(Value::Int(0), |&id| {
                let t = cv(id).and_then(|c| c.toughness).or_else(|| self.state.lki(id).and_then(|l| l.toughness));
                Value::Int(i64::from(t.unwrap_or(0)))
            }),
            Expr::ManaValue(o) => ev(o).objects().first().map_or(Value::Int(0), |&id| {
                let mv = cv(id).map(|c| c.mana_value).or_else(|| self.state.lki(id).map(|l| l.mana_value));
                Value::Int(i64::from(mv.unwrap_or(0)))
            }),
            Expr::Life(p) => ev(p).players().first().map_or(Value::Int(0), |&p| Value::Int(self.state.player(p).life)),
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
            Expr::Exists(s) => {
                let v = ev(s);
                // 702.26b: a phased-out permanent is treated as though it doesn't exist.
                Value::Bool(v.objects().iter().any(|&o| !self.state.phased_out(o)) || !v.players().is_empty())
            }
            Expr::And(xs) => Value::Bool(xs.iter().all(|x| ev(x).truthy())),
            Expr::Or(xs) => Value::Bool(xs.iter().any(|x| ev(x).truthy())),
            Expr::Not(x) => Value::Bool(!ev(x).truthy()),
            // A union is a set: an object in more than one part is in it once ("target permanent
            // and all other permanents with that name", where the second part includes the first:
            // moved twice, it panicked; found by random games with Echoing Truth).
            Expr::Union(xs) => {
                let mut out: Vec<ObjectId> = Vec::new();
                for o in xs.iter().flat_map(|x| ev(x).objects()) {
                    if !out.contains(&o) {
                        out.push(o);
                    }
                }
                Value::Objects(out)
            }
            Expr::ColorsAmong(set) => {
                let last = |x: ObjectId| cv(x).or_else(|| self.state.lki(x).map(|l| l.chars.clone()));
                let bits = ev(set).objects().into_iter().filter_map(last).fold(0u8, |m, c| m | (c.colors & 0x1f));
                Value::Int(i64::from(bits.count_ones()))
            }
            Expr::DesignationValue(o, n) => {
                let id = ev(o).objects().first().copied();
                Value::Int(id.and_then(|i| self.state.designation(i, n)).unwrap_or(0))
            }
            Expr::Emblems(ps, name) => {
                let ps = ev(ps).players();
                let mine = |o: &ObjectId| {
                    self.state
                        .object(*o)
                        .is_some_and(|x| x.emblem && ps.contains(&x.controller) && self.db.def(x.card).name == *name)
                };
                Value::Objects(self.state.command().iter().copied().filter(mine).collect())
            }
            Expr::CounterKinds(o) => {
                let id = ev(o).objects().first().copied();
                // 608.2h
                let kinds = |c: &[(alloc::string::String, u32)]| c.iter().filter(|(_, n)| *n > 0).count();
                let n = id.map_or(0, |i| match self.state.object(i) {
                    Some(x) => kinds(&x.counters),
                    None => self.state.lki(i).map_or(0, |l| kinds(&l.counters)),
                });
                Value::Int(n as i64)
            }
            Expr::NamesAmong(set) => {
                // 201.2a, 709.4a: a split card or a fully unlocked Room has two names.
                let mut seen: Vec<alloc::string::String> = Vec::new();
                for o in ev(set).objects() {
                    // 608.2h
                    if let Some(c) = cv(o).or_else(|| self.state.lki(o).map(|l| l.chars.clone())) {
                        for n in names_of(&c.name) {
                            if !seen.iter().any(|s| s == n) {
                                seen.push(n.into());
                            }
                        }
                    }
                }
                Value::Int(seen.len() as i64)
            }
            Expr::CardTypesAmong(set) => {
                let mut seen: Vec<tcg_ir::CardType> = Vec::new();
                for o in ev(set).objects() {
                    // 608.2h
                    if let Some(c) = cv(o).or_else(|| self.state.lki(o).map(|l| l.chars.clone())) {
                        for t in &c.types {
                            if !seen.contains(t) {
                                seen.push(*t);
                            }
                        }
                    }
                }
                Value::Int(seen.len() as i64)
            }
            // 700.5, 700.5a: read through `cv` (control and copy effects applied, not type
            // changes: a God's "isn't a creature" doesn't change its own mana cost).
            Expr::Devotion(ps, mask) => {
                let players = ev(ps).players();
                let mut n = 0i64;
                for &o in self.state.battlefield() {
                    let Some(c) = cv(o) else { continue };
                    if !players.contains(&c.controller) {
                        continue;
                    }
                    let Some(m) = &c.mana_cost else { continue };
                    for i in 0..5 {
                        if mask & (1 << i) != 0 {
                            n += i64::from(m.colored[i] + m.phyrexian[i] + u32::from(m.twobrid[i]));
                        }
                    }
                    for (k, &(a, bb)) in tcg_ir::HYBRID_PAIRS.iter().enumerate() {
                        if mask & ((1 << a) | (1 << bb)) != 0 {
                            n += i64::from(m.hybrid[k]);
                        }
                    }
                }
                Value::Int(n)
            }
            Expr::PartySize(ps) => {
                const ROLES: [&str; 4] = ["cleric", "rogue", "warrior", "wizard"];
                let mut total = 0i64;
                for p in ev(ps).players() {
                    // The role sets reachable by assigning creatures one at a time (a creature
                    // fills at most one free role): the party is the largest of them.
                    let mut reach: u16 = 1; // bit s: role set s (4 bits) is reachable
                    for &o in self.state.battlefield() {
                        let Some(c) = cv(o) else { continue };
                        if !c.is(tcg_ir::CardType::Creature) || c.controller != p {
                            continue;
                        }
                        let roles: u8 = ROLES
                            .iter()
                            .enumerate()
                            .filter(|(_, r)| c.subtypes.iter().any(|t| t == *r))
                            .fold(0, |m, (i, _)| m | (1 << i));
                        let mut next = reach;
                        for s in 0..16u8 {
                            if reach & (1 << s) == 0 {
                                continue;
                            }
                            for i in 0..4 {
                                if roles & (1 << i) != 0 && s & (1 << i) == 0 {
                                    next |= 1 << (s | (1 << i));
                                }
                            }
                        }
                        reach = next;
                    }
                    total +=
                        (0..16u16).filter(|s| reach & (1 << s) != 0).map(|s| s.count_ones()).max().unwrap_or(0) as i64;
                }
                Value::Int(total)
            }
            Expr::When(c, set) => {
                if ev(c).truthy() {
                    ev(set)
                } else {
                    Value::None
                }
            }
            Expr::PlayersExcept(a, without) => {
                let without = ev(without).players();
                Value::Players(ev(a).players().into_iter().filter(|p| !without.contains(p)).collect())
            }
            Expr::StackAbilities(k, pred) => Value::Objects(
                self.state
                    .stack()
                    .iter()
                    .rev()
                    .copied()
                    .filter(|&o| {
                        let Some(d) = self.state.stack_data(o) else { return false };
                        let Some((_, i)) = d.ability else { return false };
                        let triggered = d.program.is_some()
                            || self.state.object(o).is_some_and(|x| {
                                matches!(
                                    self.db.def(x.card).abilities.get(i as usize).map(|a| a.unhidden()),
                                    Some(tcg_ir::Ability::Triggered { .. })
                                )
                            });
                        (match k {
                            1 => !triggered,
                            2 => triggered,
                            _ => true,
                        }) && self.matches_in(cv, ctx, env, o, pred)
                    })
                    .collect(),
            ),
        }
    }

    /// 122.1: counters of a kind on an object.
    /// 701.3b, 301.5c, 303.4: whether `what` can be attached to `to` (on the battlefield): an
    /// Equipment only to a creature; an Aura only to what its enchant ability allows; neither to
    /// a permanent with protection from it (702.16c).
    pub(crate) fn attachment_legal(&self, what: ObjectId, to: ObjectId) -> bool {
        let on_field = |o: ObjectId| self.state.object(o).is_some_and(|x| x.zone == Zone::Battlefield);
        if what == to || !on_field(to) {
            return false;
        }
        let (Some(w), Some(t)) = (self.chars(what), self.chars(to)) else { return false };
        if w.subtypes.iter().any(|s| s == "equipment") && !t.is(tcg_ir::CardType::Creature) {
            return false;
        }
        // 301.5c, 303.4d: what is also a creature can't be attached (an Equipment with reconfigure can).
        if w.is(tcg_ir::CardType::Creature) && !w.has("reconfigure") {
            return false;
        }
        if let Some(pred) = self.db.def(self.copied_card(what)).abilities.iter().find_map(|a| match a {
            tcg_ir::Ability::Enchant(p) => Some(p),
            _ => None,
        }) {
            let ctx = Ctx { this: what, you: w.controller, it: None };
            if !self.matches(ctx, &[], to, pred) {
                return false;
            }
        }
        !self
            .legal_mods_env(crate::chars::Subject::Object(to))
            .iter()
            .any(|(m, ctx, env)| matches!(m, tcg_ir::Mod::Protection(p) if self.matches(*ctx, env, what, p)))
    }

    /// The counters of `kind` on an object; `any` counts every kind (122.1).
    pub(crate) fn counters_on(&self, id: ObjectId, kind: &str) -> u32 {
        match self.state.object(id) {
            Some(o) => count_kind(&o.counters, kind),
            // 608.2h: a departed object's counters as it last existed, for a resolving spell or
            // ability. A continuous effect computed now reads the object as it is: gone, with no
            // counters (Gutter Grime's Oozes become 0/0 when it leaves, ruling 2011-09-22).
            None if self.projecting.get() => 0,
            None => self.state.lki(id).map_or(0, |l| count_kind(&l.counters, kind)),
        }
    }

    pub(crate) fn player_counters(&self, p: PlayerId, kind: &str) -> u32 {
        count_kind(&self.state.player(p).counters, kind)
    }

    /// Whether ability `i` of `src`'s card is a triggered ability on its own entering the
    /// battlefield (107.3m).
    fn enters_trigger(&self, src: ObjectId, i: u16) -> bool {
        // (608.2h: it may have left before its trigger resolves.)
        let card = self.state.object(src).map(|o| o.card).or_else(|| self.state.lki(src).map(|l| l.card));
        let Some(card) = card else { return false };
        matches!(self.db.def(card).abilities.get(i as usize).map(|a| a.unhidden()),
            Some(tcg_ir::Ability::Triggered { pattern, .. })
                if pattern.kind == tcg_ir::EventKind::Move && pattern.to == Some(tcg_ir::ZoneName::Battlefield))
    }

    /// 107.3m: the X chosen for the spell that became this permanent, if it was one.
    pub(crate) fn cast_x(&self, permanent: ObjectId) -> Option<u32> {
        let spell = self.state.log().iter().rev().find_map(|e| match e.env.event {
            crate::events::Event::Move { object, new: Some(n), from: Zone::Stack, .. } if n == permanent => {
                Some(object)
            }
            _ => None,
        })?;
        self.state.stack_data(spell).map(|d| d.x).or_else(|| self.state.lki(spell)?.spell.as_ref().map(|s| s.1.x))
    }

    /// 120.10: where in the log the damage dealt "this way" starts: where the resolving spell or
    /// ability began to. 0 (all of it) for a triggered ability on damage, which reads the damage it
    /// triggered on, and outside a resolution (a trigger's condition).
    fn dealt_this_way_from(&self) -> usize {
        let resolving = self.frames.iter().rev().find_map(|f| match f {
            crate::frames::Frame::Resolve { object, began, .. } => Some((*object, *began)),
            _ => None,
        });
        let Some((object, began)) = resolving else { return 0 };
        let on_damage = self.state.stack_data(object).is_some_and(|d| {
            d.program.is_none()
                && d.ability.is_some_and(|(_, i)| {
                    self.state.object(object).is_some_and(|o| {
                        matches!(self.db.def(o.card).abilities.get(usize::from(i)).map(|a| a.unhidden()),
                            Some(tcg_ir::Ability::Triggered { pattern, .. }) if pattern.kind == tcg_ir::EventKind::Damage)
                    })
                })
        });
        if on_damage { 0 } else { began }
    }

    /// 608.2: how many times the ability of `this` now resolving has resolved this turn, this
    /// resolution included: the resolutions recorded this turn (`ability_resolved`) of an ability
    /// put on the stack from the same source, card and ability. 0 outside its resolution.
    fn times_resolved_this_turn(&self, this: ObjectId) -> usize {
        let resolving = self.frames.iter().rev().find_map(|f| match f {
            crate::frames::Frame::Resolve { object, .. }
                if self.state.stack_data(*object).is_some_and(|d| d.ability.is_some_and(|(s, _)| s == this)) =>
            {
                Some(*object)
            }
            _ => None,
        });
        let Some(now) = resolving else { return 0 };
        let log = self.state.log();
        // The ability a stack object was, from the latest event that put it on the stack before `at`.
        let ability_of = |o: ObjectId, at: usize| {
            log[..at].iter().rev().filter(|e| !e.undone).find_map(|e| match &e.env.event {
                Event::AbilityOnStack { source, card, ability, object: Some(x), .. } if *x == o => {
                    Some((*source, *card, *ability))
                }
                _ => None,
            })
        };
        let Some(me) = ability_of(now, log.len()) else { return 0 };
        let start = log.iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
        (start..log.len())
            .filter(|&i| {
                let e = &log[i];
                !e.undone
                    && matches!(&e.env.event, Event::KeywordAction { action, object: Some(o), .. }
                        if action == crate::cast::ABILITY_RESOLVED && ability_of(*o, i) == Some(me))
            })
            .count()
    }

    /// A spell or ability's decisions on the stack, or, once it left, as it last existed there (608.2h).
    pub(super) fn stack_data_or_lki(&self, id: ObjectId) -> Option<&crate::state::StackData> {
        self.state.stack_data(id).or_else(|| {
            self.state.object(id).is_none().then(|| self.state.lki(id)?.spell.as_ref().map(|s| &s.1)).flatten()
        })
    }

    pub(crate) fn power_or_lki(&self, cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>, id: ObjectId) -> i32 {
        cv(id).and_then(|c| c.power).or_else(|| self.state.lki(id).and_then(|l| l.power)).unwrap_or(0)
    }

    pub(super) fn controller_or_lki(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        id: ObjectId,
    ) -> PlayerId {
        match cv(id) {
            Some(c) => c.controller,
            None => self.state.lki(id).map_or(self.state.active(), |l| l.controller),
        }
    }
}

impl Game {
    /// 800.4i: while turn history is asked ("if an opponent lost life this turn"), `players` and
    /// `opponents` include those who have left the game: what they did is found.
    pub(crate) fn with_departed(&self) -> Departed<'_> {
        self.history_read.set(true);
        Departed(&self.departed, self.departed.replace(true))
    }

    /// The players an expression ranges over, in turn order: also those who have left, while turn
    /// history is asked (800.4i: see `with_departed`), and those who lost in the event, while a
    /// "loses the game" pattern looks back (603.10f).
    fn players_now(&self) -> Vec<PlayerId> {
        let from = self.state.active();
        let (departed, losers) = (self.departed.get(), self.losers_are_players.get());
        if !departed && !losers {
            return self.state.turn_order_from(from);
        }
        let n = self.state.players();
        (0..n)
            .map(|i| PlayerId((from.0 + i) % n))
            .filter(|p| departed || self.state.player(*p).lost.is_none() || !self.state.player(*p).left)
            .collect()
    }
}

/// Resets `Game::departed` when dropped.
pub(crate) struct Departed<'a>(&'a core::cell::Cell<bool>, bool);

impl Drop for Departed<'_> {
    fn drop(&mut self) {
        self.0.set(self.1);
    }
}

/// 201.2a, 709.4a: an object's names: a split card's (or a Room's) "A // B" is two; no name is
/// none.
pub(crate) fn names_of(name: &str) -> impl Iterator<Item = &str> {
    name.split(" // ").filter(|n| !n.is_empty())
}
