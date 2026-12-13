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
    fn stack_data_or_lki(&self, id: ObjectId) -> Option<&crate::state::StackData> {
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

    pub(crate) fn matches(&self, ctx: Ctx, env: &[Value], id: ObjectId, p: &Pred) -> bool {
        self.matches_in(&|o| self.chars(o), ctx, env, id, p)
    }

    pub(crate) fn matches_in(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        id: ObjectId,
        p: &Pred,
    ) -> bool {
        let Some(c) = cv(id) else { return false };
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        // A comparison's number: `it` is the object checked, unless an `affect` has set it ("toughness greater than
        // its power"; the compiler reads it by the same rule).
        let of_it = |x: &Expr| self.eval_in(cv, Ctx { it: ctx.it.or(Some(id)), ..ctx }, env, x).int();
        // 608.2h: an object that left, as it last existed.
        let last = |x: ObjectId| cv(x).or_else(|| self.state.lki(x).map(|l| l.chars.clone()));
        match p {
            Pred::Any => true,
            // 903.3: the designation is the card's, so a permanent that has left (sacrificed, "if
            // the sacrificed permanent was a commander") is read through the card it became
            // (census c6: Tevesh Szat).
            Pred::Commander => {
                let mut o = Some(id);
                let mut hops = 0;
                while let Some(x) = o {
                    if self.state.commander_of(x).is_some() {
                        break;
                    }
                    o = if self.state.object(x).is_none() && hops < 4 {
                        self.state.follow(x, Why::CardIdentity)
                    } else {
                        None
                    };
                    hops += 1;
                }
                o.is_some()
            }
            Pred::ArrivedThisTurn { from, discarded } => {
                let log = self.state.log();
                let start =
                    log.iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
                log[start..].iter().filter(|e| !e.undone).any(|e| match &e.env.event {
                    Event::Move { new: Some(n), from: z, .. } if *n == id => {
                        from.is_none_or(|f| crate::interp::zone_of(f) == *z) && (!discarded || e.env.cause.is_discard())
                    }
                    // 111.1: a token created this turn entered the battlefield from no zone.
                    Event::CreateTokens { created, .. } => from.is_none() && !discarded && created.contains(&id),
                    _ => false,
                })
            }
            Pred::Param(x) => match ev(x) {
                Value::Pred(q) => self.matches_in(cv, ctx, env, id, &q),
                _ => false,
            },
            Pred::Type(t) => c.is(*t),
            Pred::Supertype(s) => c.supertypes.contains(s),
            Pred::Subtype(s) => c.subtypes.contains(s),
            Pred::ControlledBy(pl) => ev(pl).players().contains(&c.controller),
            // 301.5a; for an object that left the battlefield, what was attached to it then
            // (608.2h).
            // An attachment that left, what it was attached to then (608.2h).
            Pred::AttachedTo(o) if matches!(ev(o), Value::Player(_) | Value::Players(_)) => {
                let ps = ev(o).players();
                match self.state.object(id) {
                    Some(x) => x.attached_player,
                    None => self.state.lki(id).and_then(|l| l.attached_player),
                }
                .is_some_and(|p| ps.contains(&p))
            }
            Pred::AttachedTo(o) => ev(o).objects().into_iter().any(|a| {
                let gone = self.state.object(a).is_none_or(|x| x.zone != Zone::Battlefield);
                if gone {
                    self.state.lki(a).is_some_and(|l| l.attachments.contains(&id))
                } else {
                    match self.state.object(id) {
                        Some(x) => x.attached == Some(a),
                        None => self.state.lki(id).is_some_and(|l| l.attached_to == Some(a)),
                    }
                }
            }),
            // 608.2h: an object that left is read as it last existed (its LKI): "whenever a
            // nontoken creature you own dies" (firing coverage found these read only the live
            // object, so they were false, or for `token` wrongly true, for anything that left).
            Pred::OwnedBy(pl) => {
                let owner = match self.state.object(id) {
                    Some(o) => Some(o.owner),
                    None => self.state.lki(id).map(|l| l.owner).or_else(|| self.state.witnessed(id).map(|w| w.owner)),
                };
                owner.is_some_and(|o| ev(pl).players().contains(&o))
            }
            Pred::Tapped => match self.state.object(id) {
                Some(o) => o.tapped,
                None => self.state.lki(id).is_some_and(|l| l.tapped),
            },
            Pred::FaceDown => match self.state.object(id) {
                // (Or about to be cast face down: the cost of the spell it would be, 601.2f.)
                Some(o) => o.face_down || (self.casting_probe.get() == Some(id) && self.probe_down.get().is_some()),
                None => self.state.lki(id).is_some_and(|l| l.face_down),
            },
            Pred::PhyrexianMana => cv(id).and_then(|c| c.mana_cost).is_some_and(|m| m.phyrexian != [0; 5]),
            // 111.1; a token that left the battlefield is still an object (in its new zone) until
            // 704.5d makes it cease to exist, which is when leave triggers have been matched.
            Pred::Token => match self.state.object(id) {
                Some(o) => o.token,
                None => match self.state.lki(id) {
                    Some(l) => l.token,
                    None => self.state.witnessed(id).is_some_and(|w| w.token),
                },
            },
            // 701.27h: a permanent with its back face up; one that left, as it last existed there (608.2h).
            Pred::Transformed => match self.state.object(id) {
                // (614.12: one entering is judged as on the battlefield.)
                Some(o) => o.transformed && (o.zone == Zone::Battlefield || self.hypothetical.get() == Some(id)),
                None => self.state.lki(id).is_some_and(|l| l.transformed && l.zone == Zone::Battlefield),
            },
            Pred::Prepared => self.state.prepared(id),
            Pred::Paired => self.paired_with_by(id, &cv).is_some(),
            Pred::Saddled => self.state.saddled(id),
            Pred::ControlSinceLastUpkeep(pl) => match ev(pl).players().first() {
                Some(&p) => c.controller == p && self.state.came_under_control_since_last_upkeep(id, p),
                None => false,
            },
            Pred::Plotted => self.state.plotted(id).is_some(),
            Pred::Warped => self.state.warped(id).is_some(),
            Pred::Designated(n) => self.state.designation(id, n).is_some(),
            Pred::Foretold => self.state.foretold(id).is_some(),
            Pred::CastVia(l) => {
                self.state.cast_via(id) == Some(l.as_str())
                    || self.state.paid_optional(id, l)
                    || self.state.cast_under(id, l)
                    || self.optional_probe.borrow().as_ref().is_some_and(|(o, ls)| *o == id && ls.contains(l))
            }
            // A card judged as the spell it would become (the casting probe) would be cast from
            // the zone it is in (Savvy Trader's "spells you cast from anywhere other than your
            // hand" isn't a reduction for a card in hand).
            Pred::CastFrom(z) => {
                let zone = self.cast_zone(id).or_else(|| {
                    (self.casting_probe.get() == Some(id)).then(|| self.state.object(id).map(|o| o.zone)).flatten()
                });
                zone == Some(crate::interp::zone_of(*z))
            }
            Pred::Untapped => match self.state.object(id) {
                Some(o) => !o.tapped,
                None => self.state.lki(id).is_some_and(|l| !l.tapped),
            },
            Pred::Other => id != ctx.this,
            Pred::Is(x) => ev(x).objects().contains(&id),
            // 201.2: the names as they are now (a copy has the copied name, 707.2), or as the
            // object last existed; an object with no name (face down, 708.2) shares none.
            Pred::SameNameAs(x) => ev(x).objects().iter().any(|&o| {
                // (Through `cv`, as the layer pass sees it, 611.3: in a static ability's set.)
                // 201.2a: at least one name in common.
                last(o).is_some_and(|x| names_of(&x.name).any(|a| names_of(&c.name).any(|b| a == b)))
            }),
            Pred::Power(op, x) => c.power.is_some_and(|v| cmp(*op, i64::from(v), of_it(x))),
            Pred::Toughness(op, x) => c.toughness.is_some_and(|v| cmp(*op, i64::from(v), of_it(x))),
            Pred::ManaValue(op, x) => cmp(*op, i64::from(c.mana_value), of_it(x)),
            Pred::Has(k) => c.has(k),
            Pred::Color(i) => c.colors & (1 << i) != 0,
            Pred::ManaCostIs(m) => c.mana_cost == Some(**m),
            Pred::ColorCount(lo, hi) => (*lo..=*hi).contains(&((c.colors & 0x1f).count_ones() as u8)),
            Pred::DrawnThisTurn => self.state.drawn_this_turn(id),
            Pred::NameIs(n) => names_of(&c.name).any(|x| x == n) || c.name == *n,
            // (With nothing chosen, nothing matches: 607.2d.)
            Pred::TypeValue(v) => {
                let Value::Int(i) = ev(v) else { return false };
                i >= 0 && tcg_ir::PERMANENT_TYPES.get(i as usize).is_some_and(|t| c.is(*t))
            }
            Pred::SubtypeValue(v) => {
                let Value::Int(i) = ev(v) else { return false };
                i >= 0 && self.db.creature_types().get(i as usize).is_some_and(|t| c.subtypes.contains(t))
            }
            Pred::DamagedThisTurn => self.state.damaged_object_this_turn(id),
            Pred::DealtDamageBy(o) => ev(o).objects().first().is_some_and(|&src| self.state.dealt_damage(src, id)),
            // 614.12: the object of a hypothetical projection is judged as being on the battlefield.
            Pred::InZone(z) if self.hypothetical.get() == Some(id) => zone_of(*z) == Zone::Battlefield,
            Pred::InZone(z) => self.state.object(id).is_some_and(|x| x.zone == zone_of(*z)),
            // 608.2h: a spell that left the stack, as it last existed there.
            Pred::Spell => {
                self.casting_probe.get() == Some(id)
                    || match self.state.object(id) {
                        Some(x) => x.zone == Zone::Stack && x.instance != NO_INSTANCE,
                        None => self
                            .state
                            .lki(id)
                            .and_then(|l| l.spell.as_ref())
                            .is_some_and(|s| s.0.instance != NO_INSTANCE),
                    }
            }
            Pred::TargetsOnly(q) => self.stack_data_or_lki(id).is_some_and(|d| {
                let mut ts: Vec<crate::protocol::TargetChoice> = d.targets.iter().flatten().copied().collect();
                ts.sort();
                ts.dedup();
                matches!(ts[..], [crate::protocol::TargetChoice::Object(o)] if self.matches_in(cv, ctx, env, o, q))
            }),
            Pred::AsSpell(q) => self
                .free_faces(id)
                .into_iter()
                .any(|f| self.judged_as(ctx.you, id, f, || self.matches(ctx, env, id, q))),
            Pred::CouldTarget(s) => ev(s).objects().first().is_some_and(|&spell| {
                // 608.2h: a spell that has left the stack can still be copied, as it last existed there.
                let you = match self.state.object(spell) {
                    Some(o) if o.zone == Zone::Stack => o.controller,
                    Some(_) => return false,
                    None => match self.state.lki(spell) {
                        Some(l) if l.spell.is_some() => l.controller,
                        _ => return false,
                    },
                };
                let data = self.stack_data_or_lki(spell).cloned().unwrap_or_default();
                let sctx = Ctx { this: spell, you, it: None };
                // 707.10d: legal for each instance of the word "target" (so never for "another target").
                let slots = self.spell_targets(spell);
                !slots.is_empty()
                    && slots.iter().all(|t| {
                        t.other_than.is_empty()
                            && target_candidates(self, sctx, &data.env, &t.from)
                                .contains(&crate::protocol::TargetChoice::Object(id))
                    })
            }),
            // 601.2c, 601.2f: a card not yet cast, priced for the best targets it could have.
            Pred::Targets(q) if self.target_probe.get() && self.casting_probe.get() == Some(id) => {
                let Some(you) = self.target_pricing.get() else { return false };
                self.could_target_matching(id, you, &|o| self.matches_in(cv, ctx, env, o, q))
            }
            Pred::Targets(q) => self.stack_data_or_lki(id).is_some_and(|d| {
                d.targets.iter().flatten().any(|t| match t {
                    crate::protocol::TargetChoice::Object(o) => self.matches_in(cv, ctx, env, *o, q),
                    crate::protocol::TargetChoice::Player(_) => false,
                })
            }),
            Pred::SharesTypeWith(o) => ev(o)
                .objects()
                .iter()
                .filter_map(|&x| last(x))
                .any(|other| other.types.iter().any(|t| c.types.contains(t))),
            Pred::SharesCreatureTypeWith(o) => ev(o)
                .objects()
                .iter()
                .filter_map(|&x| last(x))
                .any(|other| c.subtypes.iter().any(|t| other.subtypes.contains(t) && self.db.is_creature_type(t))),
            Pred::SharesColorWith(o) => {
                // (Colorless isn't a color, 105.2c.)
                ev(o).objects().first().and_then(|&x| last(x)).is_some_and(|other| other.colors & c.colors & 0x1f != 0)
            }
            // 303.4b: what an Aura is attached to is enchanted; an Equipment doesn't enchant
            // (it used to count: Thran Golem got its bonus from an Equipment).
            Pred::Enchanted => {
                let aura = |a: ObjectId| last(a).is_some_and(|ac| ac.subtypes.iter().any(|s| s == "aura"));
                match self.state.object(id) {
                    // 608.2h
                    None => self.state.lki(id).is_some_and(|l| l.attachments.iter().any(|&a| aura(a))),
                    Some(_) => self
                        .state
                        .battlefield()
                        .iter()
                        .any(|&a| self.state.object(a).is_some_and(|x| x.attached == Some(id)) && aura(a)),
                }
            }
            Pred::Modified => {
                // Characteristics through `cv`, as the layer pass sees them (a control change
                // on the Aura counts, 613.1b).
                // A permanent that left: what was attached to it then (608.2h).
                let gone = self.state.object(id).is_none_or(|x| x.zone != Zone::Battlefield);
                let counts = |ac: &Chars| {
                    ac.subtypes.iter().any(|s| s == "equipment")
                        || (ac.subtypes.iter().any(|s| s == "aura") && ac.controller == c.controller)
                };
                self.counters_on(id, "any") > 0
                    || if gone {
                        // What was attached as it left, each as it last existed: an Aura put into a
                        // graveyard with it (704.5m) still counted then (608.2h, 603.10a).
                        self.state.lki(id).is_some_and(|l| {
                            l.attachments.iter().any(|&a| cv(a).or_else(|| last(a)).is_some_and(|ac| counts(&ac)))
                        })
                    } else {
                        self.state.battlefield().iter().any(|&a| {
                            self.state.object(a).is_some_and(|x| x.attached == Some(id))
                                && cv(a).is_some_and(|ac| counts(&ac))
                        })
                    }
            }
            Pred::Unblocked => {
                let declared = matches!(
                    self.state.step(),
                    Some(crate::Step::DeclareBlockers | crate::Step::CombatDamage | crate::Step::EndOfCombat)
                );
                declared
                    && self
                        .state
                        .combat()
                        .is_some_and(|k| k.attackers.iter().any(|a| a.0 == id) && !k.blocked.contains(&id))
            }
            Pred::Attacking => self.state.combat().is_some_and(|k| k.attackers.iter().any(|a| a.0 == id)),
            Pred::Blocking => self.state.combat().is_some_and(|k| k.blocks.iter().any(|b| b.0 == id)),
            // 508.1b, 506.4: attacking one of these players, not a planeswalker or battle.
            Pred::AttackingPlayers(ps) => self.state.combat().is_some_and(|k| {
                !k.at_planeswalker.iter().any(|x| x.0 == id)
                    && k.attackers.iter().find(|a| a.0 == id).is_some_and(|a| ev(ps).players().contains(&a.1))
            }),
            // 509.1g: (blocker, attacker) pairs.
            Pred::BlockingAny(xs) => {
                let xs = ev(xs).objects();
                self.state.combat().is_some_and(|k| k.blocks.iter().any(|b| b.0 == id && xs.contains(&b.1)))
            }
            Pred::BlockedBy(xs) => {
                let xs = ev(xs).objects();
                self.state.combat().is_some_and(|k| k.blocks.iter().any(|b| b.1 == id && xs.contains(&b.0)))
            }
            // 301.5a: an Equipment attached to it (608.2h: to one that left, what was attached then).
            Pred::Equipped => {
                let equipment = |a: ObjectId| last(a).is_some_and(|ac| ac.subtypes.iter().any(|s| s == "equipment"));
                match self.state.object(id) {
                    Some(x) if x.zone == Zone::Battlefield => self
                        .state
                        .battlefield()
                        .iter()
                        .any(|&a| self.state.object(a).is_some_and(|y| y.attached == Some(id)) && equipment(a)),
                    Some(_) => false,
                    None => self.state.lki(id).is_some_and(|l| l.attachments.iter().any(|&a| equipment(a))),
                }
            }
            // 115.9b: a target player still in the game.
            Pred::TargetsPlayer(ps) => {
                let ps = ev(ps).players();
                self.stack_data_or_lki(id).is_some_and(|d| {
                    d.targets.iter().flatten().any(|t| {
                        matches!(t, crate::protocol::TargetChoice::Player(p)
                            if ps.contains(p) && self.state.player(*p).lost.is_none())
                    })
                })
            }
            // 202.3: zero is even.
            Pred::ManaValueEven(even) => (c.mana_value % 2 == 0) == *even,
            // 107.3, 202.1
            Pred::XInManaCost => c.mana_cost.is_some_and(|m| m.x > 0),
            Pred::ColorIs(v) => match ev(v) {
                Value::Int(i @ 0..=4) => c.colors & (1 << i) != 0,
                _ => false,
            },
            Pred::Named(v) => match ev(v) {
                // 709.4a: an object has the chosen name if one of its names is it.
                Value::Int(i) if i >= 0 => self
                    .db
                    .get(crate::db::CardId(i as u32))
                    .is_some_and(|d| names_of(&d.name).any(|a| names_of(&c.name).any(|b| a == b))),
                _ => false,
            },
            Pred::Counters(k, op, n) => cmp(*op, i64::from(self.counters_on(id, k)), ev(n).int()),
            Pred::And(ps) => ps.iter().all(|q| self.matches_in(cv, ctx, env, id, q)),
            Pred::Or(ps) => ps.iter().any(|q| self.matches_in(cv, ctx, env, id, q)),
            Pred::Not(q) => !self.matches_in(cv, ctx, env, id, q),
        }
    }
}

impl Game {
    /// How many log events in `start..end` match a trigger pattern, reading an object that has
    /// since changed zones as it last existed (608.2h): `this-turn`, `last-turn`, and `:nth`.
    pub(crate) fn count_turn_matches(
        &self,
        p: &tcg_ir::EventPattern,
        ctx: Ctx,
        env: &[Value],
        start: usize,
        end: usize,
    ) -> usize {
        self.turn_matches(p, ctx, env, start, end).len()
    }

    /// The events of the log between `start` and `end` that match the pattern: for each, the
    /// environment with the pattern's bindings, and the objects as the event found them (608.2i)
    /// where they differ from now.
    pub(crate) fn turn_matches(
        &self,
        p: &tcg_ir::EventPattern,
        ctx: Ctx,
        env: &[Value],
        start: usize,
        end: usize,
    ) -> Vec<(Vec<Value>, crate::chars::CharsMap)> {
        let full = self.state.log();
        let log = &full[..end];
        // An object that has since changed zones is read as the card it became (a stand-in
        // for its last known characteristics, 608.2h, which aren't kept for history): a
        // permanent that left the battlefield, a spell that was cast and resolved.
        let stand_in = |mut o: ObjectId| {
            // 608.2h: its last known information, kept for the turn.
            if let Some(l) = self.state.lki(o) {
                return Some(l.chars.clone());
            }
            for _ in 0..8 {
                if self.state.object(o).is_some() {
                    // Printed characteristics, never the projection: turn history is read
                    // while the projection is computed (a static's condition, Foggy Swamp
                    // Hunters); re-entering it would recurse forever.
                    return self.base_chars(o).map(alloc::sync::Arc::new);
                }
                o = full.iter().find_map(|e| match e.env.event {
                    Event::Move { object, new: Some(n), .. } if object == o => Some(n),
                    _ => None,
                })?;
            }
            None
        };
        log[start..]
            .iter()
            .filter(|e| !e.undone)
            .filter_map(|e| {
                let mut env2 = env.to_vec();
                // 608.2i: the event's objects as they were when it happened.
                let seen = self.state.witnesses(e.env.id.0);
                if !seen.is_empty() {
                    let then = seen.iter().map(|w| (w.id, w.chars.clone())).collect();
                    return self
                        .trigger_matches(
                            p,
                            ctx,
                            &mut env2,
                            e.env.cause,
                            &e.env.event,
                            crate::triggers::Seen::History(&then),
                        )
                        .then_some((env2, then));
                }
                // The turn the event was in, for "your upkeep".
                if let Event::StepBegan { step } = e.env.event {
                    let of = full.iter().rev().skip_while(|x| x.env.id != e.env.id || x.undone).find_map(|x| {
                        match x.env.event {
                            Event::TurnBegan { player, .. } => Some(player),
                            _ => None,
                        }
                    });
                    return (p.kind == tcg_ir::EventKind::StepBegan
                        // (Which added phase it was in isn't kept.)
                        && p.phase.is_none()
                        && p.step.is_none_or(|s| s == crate::triggers::step_name(step))
                        && match (&p.players, of) {
                            (Some(x), Some(of)) => self.eval(ctx, &env2, x).players().contains(&of),
                            (Some(_), None) => false,
                            (None, _) => true,
                        })
                    .then(|| (env2, alloc::collections::BTreeMap::new()));
                }
                let mut before = alloc::collections::BTreeMap::new();
                // 608.2h: a permanent that left is read as it last existed (its LKI, kept
                // for the turn), else as the card it became.
                match e.env.event {
                    Event::Move { object, new: Some(_), from: Zone::Battlefield, .. } => {
                        if let Some(c) = stand_in(object) {
                            before.insert(object, c);
                        }
                    }
                    Event::LeftGame { object, from: Zone::Battlefield, .. } => {
                        if let Some(l) = self.state.lki(object) {
                            before.insert(object, l.chars.clone());
                        }
                    }
                    _ => {}
                }
                // A permanent that entered and has since left (a Black Lotus sacrificed for
                // mana, a creature that died): read as it last existed (608.2h; Armory Mice's
                // ruling: they "don't need to remain on the battlefield").
                // As it entered, recorded after its batch (608.2h: the event as it happened, a
                // creature Ashaya made a land is a land); else, if it has left, its stand-in.
                if let Event::Move { new: Some(n), to: Zone::Battlefield, .. } = e.env.event {
                    if let Some(c) = self.state.entered_as(n) {
                        before.insert(n, c.clone());
                    } else if !self.state.object(n).is_some_and(|o| o.zone == Zone::Battlefield)
                        && let Some(c) = stand_in(n)
                    {
                        before.insert(n, c);
                    }
                }
                if let Event::Cast { spell } = e.env.event
                    && self.state.object(spell).is_none()
                    && let Some(c) = stand_in(spell)
                {
                    before.insert(spell, c);
                }
                // A damage event's source or object that has since left (a resolved Shock):
                // found by XMage's Hercules test (":nth 1" didn't count the first damage).
                if let Event::Damage { source, to, .. } = &e.env.event {
                    let mut ids = alloc::vec![*source];
                    if let crate::events::DamageTarget::Object(o) = to {
                        ids.push(*o);
                    }
                    for id in ids {
                        if self.state.object(id).is_none()
                            && let Some(c) = stand_in(id)
                        {
                            before.insert(id, c);
                        }
                    }
                }
                self.trigger_matches(
                    p,
                    ctx,
                    &mut env2,
                    e.env.cause,
                    &e.env.event,
                    crate::triggers::Seen::History(&before),
                )
                .then_some((env2, before))
            })
            .collect()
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
