//! Expressions (arch: engine.interp.expressions): Characteristics and counters: power, mana value, colors, types, names, devotion.

use super::*;

impl Game {
    /// The value of an expression of this subfamily (see `eval_in`).
    pub(super) fn eval_characteristics(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        e: &Expr,
    ) -> Value {
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        match e {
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
            // 202.1: no mana cost is no value (a spell with none can't be cast for "its mana
            // cost", e.g. with a granted flashback).
            // A card that has since moved (exiled to pay a cost): the card it became (400.7j).
            Expr::ManaCostOf(o) => ev(o)
                .objects()
                .first()
                .and_then(|&o| cv(o).or_else(|| self.state.follow(o, Why::CostMoved).and_then(cv)))
                .and_then(|c| c.mana_cost)
                .map_or(Value::None, Value::Mana),
            Expr::Counters(o, k) => {
                let v = ev(o);
                let n = match v.players().first() {
                    Some(&p) if v.objects().is_empty() => self.player_counters(p, k),
                    _ => v.objects().first().map_or(0, |&id| self.counters_on(id, k)),
                };
                Value::Int(i64::from(n))
            }
            Expr::UnlockedDoors(x) => {
                Value::Int(ev(x).objects().iter().map(|&o| i64::from(self.state.unlocked(o).count_ones())).sum())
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
            Expr::ColorsAmong(set) => {
                let last = |x: ObjectId| cv(x).or_else(|| self.state.lki(x).map(|l| l.chars.clone()));
                let bits = ev(set).objects().into_iter().filter_map(last).fold(0u8, |m, c| m | (c.colors & 0x1f));
                Value::Int(i64::from(bits.count_ones()))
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
            _ => unreachable!("not an expression of characteristics"),
        }
    }
}
