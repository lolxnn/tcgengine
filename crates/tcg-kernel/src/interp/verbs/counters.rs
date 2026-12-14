//! Verbs (arch: engine.interp.verbs), counters (122).

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_counters(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            // 122.8: as many as there are, up to N.
            Verb::RemoveCounters { objs, kind, n } => {
                let n = ev(self, n).int().max(0) as u32;
                let mut e: Vec<Event> = live(self, objs)
                    .into_iter()
                    .filter_map(|o| {
                        let have = self.counters_on(o, kind);
                        (have > 0 && n > 0).then(|| Event::RemoveCounters {
                            object: o,
                            kind: kind.clone(),
                            amount: n.min(have),
                        })
                    })
                    .collect();
                // 122.1: from players ("removes one rad counter from themselves").
                e.extend(ev(self, objs).players().into_iter().filter_map(|player| {
                    let have = self.state.player(player).counters.iter().find(|(k, _)| k == kind).map_or(0, |c| c.1);
                    (have > 0 && n > 0).then(|| Event::RemovePlayerCounters {
                        player,
                        kind: kind.clone(),
                        amount: n.min(have),
                    })
                }));
                (Cause::Effect, e, Capture::Moved)
            }
            // 122.5: moving counters removes them and puts them onto the other object; if either
            // isn't possible (the same object, gone, nothing of that kind), nothing moves.
            Verb::MoveCounters { from, to, n, kind, kind_index } => {
                let src = ev(self, from).objects().first().copied();
                let dst = ev(self, to).objects().first().copied();
                let mut e = Vec::new();
                if let (Some(s), Some(t)) = (src, dst)
                    && s != t
                    && on(self, s, Zone::Battlefield)
                    && on(self, t, Zone::Battlefield)
                {
                    let mut kinds: Vec<(alloc::string::String, u32)> = self
                        .state
                        .object(s)
                        .map(|o| o.counters.iter().filter(|(_, n)| *n > 0).cloned().collect())
                        .unwrap_or_default();
                    kinds.sort();
                    let moves: Vec<(alloc::string::String, u32)> = match (n, kind, kind_index) {
                        (None, _, _) => kinds,
                        (Some(n), Some(k), _) => {
                            let have = self.counters_on(s, k);
                            alloc::vec![(k.clone(), (ev(self, n).int().max(0) as u32).min(have))]
                        }
                        (Some(n), None, Some(i)) => {
                            let i = ev(self, i).int().max(0) as usize;
                            kinds
                                .get(i)
                                .map(|(k, have)| (k.clone(), (ev(self, n).int().max(0) as u32).min(*have)))
                                .into_iter()
                                .collect()
                        }
                        _ => Vec::new(),
                    };
                    // 122.5: each counter that can be removed here and put there.
                    let mods = self.legal_mods(crate::chars::Subject::Object(t));
                    for (k, amount) in moves.into_iter().filter(|m| m.1 > 0) {
                        let put = Event::PutCounters { object: t, kind: k.clone(), amount, by: Some(f.ctx.you) };
                        if mods.iter().any(|(m, _)| {
                            matches!(m, tcg_ir::Mod::CantHaveCounters(x) if x.as_ref().is_none_or(|x| *x == k))
                        }) || self.forbidden(&put, Cause::Effect)
                        {
                            continue;
                        }
                        e.push(Event::RemoveCounters { object: s, kind: k, amount });
                        e.push(put);
                    }
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 122.1
            Verb::PutCounters { objs, kind, n, by } => {
                let by = by.as_ref().and_then(|p| ev(self, p).players().first().copied()).or(Some(f.ctx.you));
                let n = ev(self, n).int().max(0) as u32;
                let mut e: Vec<Event> = live(self, objs)
                    .into_iter()
                    .filter(|_| n > 0)
                    .map(|object| Event::PutCounters { object, kind: kind.clone(), amount: n, by })
                    .collect();
                if n > 0 {
                    e.extend(ev(self, objs).players().into_iter().map(|player| Event::PutPlayerCounters {
                        player,
                        kind: kind.clone(),
                        amount: n,
                        by,
                    }));
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 701.34a: one more of each kind already there, on each permanent and player.
            Verb::AddCounterOfEachKind(targets, by) => {
                let by = by.as_ref().and_then(|p| ev(self, p).players().first().copied()).or(Some(f.ctx.you));
                let mut e: Vec<Event> = Vec::new();
                for object in live(self, targets) {
                    let kinds: Vec<alloc::string::String> = self
                        .state
                        .object(object)
                        .map(|o| o.counters.iter().filter(|c| c.1 > 0).map(|c| c.0.clone()).collect())
                        .unwrap_or_default();
                    e.extend(kinds.into_iter().map(|kind| Event::PutCounters { object, kind, amount: 1, by }));
                }
                for player in ev(self, targets).players() {
                    let kinds: Vec<alloc::string::String> =
                        self.state.player(player).counters.iter().filter(|c| c.1 > 0).map(|c| c.0.clone()).collect();
                    e.extend(kinds.into_iter().map(|kind| Event::PutPlayerCounters { player, kind, amount: 1, by }));
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 122.8, 608.2h
            Verb::PutCountersOf { of, onto } => {
                let had = ev(self, of).objects().first().map(|&o| match self.state.object(o) {
                    Some(x) => x.counters.clone(),
                    None => self.state.lki(o).map(|l| l.counters.clone()).unwrap_or_default(),
                });
                let mut e = Vec::new();
                for object in live(self, onto) {
                    for (kind, amount) in had.iter().flatten().filter(|c| c.1 > 0).cloned() {
                        e.push(Event::PutCounters { object, kind, amount, by: Some(f.ctx.you) });
                    }
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 701.10e: put as many more as it has.
            Verb::DoubleCounters { objs, kind } => {
                let mut e = Vec::new();
                for object in live(self, objs) {
                    for (k, amount) in self.state.object(object).map(|o| o.counters.clone()).unwrap_or_default() {
                        if amount > 0 && (kind == "any" || *kind == k) {
                            e.push(Event::PutCounters { object, kind: k, amount, by: Some(f.ctx.you) });
                        }
                    }
                }
                (Cause::Effect, e, Capture::Moved)
            }
            _ => unreachable!("not a verb of counters"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
