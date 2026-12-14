//! Expressions (arch: engine.interp.expressions): Objects and sets: which objects, whether they exist, how they were, what they are linked to.

use super::*;

impl Game {
    /// The value of an expression of this subfamily (see `eval_in`).
    pub(super) fn eval_objects(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        e: &Expr,
    ) -> Value {
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        match e {
            Expr::This => Value::Object(ctx.this),
            Expr::It => ctx.it.map_or(Value::None, Value::Object),
            // 702.167c
            Expr::UsedToCraft(o) => {
                Value::Objects(ev(o).objects().first().map(|o| self.state.used_to_craft(*o)).unwrap_or_default())
            }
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
            Expr::Linked => Value::Objects(
                self.state
                    .links()
                    .iter()
                    .filter(|l| l.0 == ctx.this && self.state.object(l.1).is_some())
                    .map(|l| l.1)
                    .collect(),
            ),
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
            // 608.2h: what it was attached to, if it has left.
            Expr::Enchanted => match self.state.object(ctx.this) {
                Some(o) => o.attached,
                None => self.state.lki(ctx.this).and_then(|l| l.attached_to),
            }
            .map_or(Value::None, Value::Object),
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
            Expr::TopOfLibrary(p, n) => {
                let lib = ev(p).players().first().map(|&p| self.state.player(p).library.clone()).unwrap_or_default();
                let n = ev(n).int().max(0) as usize;
                Value::Objects(lib.iter().rev().take(n).copied().collect())
            }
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
            Expr::Exists(s) => {
                let v = ev(s);
                // 702.26b: a phased-out permanent is treated as though it doesn't exist.
                Value::Bool(v.objects().iter().any(|&o| !self.state.phased_out(o)) || !v.players().is_empty())
            }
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
            Expr::Emblems(ps, name) => {
                let ps = ev(ps).players();
                let mine = |o: &ObjectId| {
                    self.state
                        .object(*o)
                        .is_some_and(|x| x.emblem && ps.contains(&x.controller) && self.db.def(x.card).name == *name)
                };
                Value::Objects(self.state.command().iter().copied().filter(mine).collect())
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
            _ => unreachable!("not an expression of objects"),
        }
    }
}
