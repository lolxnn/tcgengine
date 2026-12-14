//! Verbs (arch: engine.interp.verbs), mana (106).

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_mana(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            Verb::AddMana { who, mana, times, only, rider, until, when_spent } => {
                let until = *until;
                let p = player(self, who)?;
                let k = times.as_ref().map_or(1, |t| ev(self, t).int().max(0) as u32);
                // (A rider or a when-spent ability alone is a restriction to anything, carrying it.)
                let only = match (only, rider.is_some() || when_spent.is_some()) {
                    (None, true) => Some(tcg_ir::Pred::Any),
                    (o, _) => o.clone(),
                };
                let restriction = only.as_ref().map(|o| crate::state::Restriction {
                    only: o.clone(),
                    this: ctx.this,
                    you: ctx.you,
                    rider: rider.clone(),
                    when_spent: when_spent.clone().map(|w| (w, env.clone())),
                });
                match mana {
                    ManaSpec::Exactly(c) => {
                        // 106.3: tagged with what produced it; 106.6: restricted when the ability says.
                        let source = self.mana_source(ctx.this);
                        let only = restriction.clone();
                        let add = |color: u8, amount: u32| Event::AddMana {
                            player: p,
                            color,
                            amount,
                            source: source.clone(),
                            only: only.clone(),
                            until,
                        };
                        let mut e: Vec<Event> = c
                            .colored
                            .iter()
                            .enumerate()
                            .filter(|(_, n)| **n * k > 0)
                            .map(|(i, n)| add(i as u8, *n * k))
                            .collect();
                        if c.generic > 0 && k > 0 {
                            e.push(add(5, c.generic * k));
                        }
                        (f.mana_cause.unwrap_or(Cause::Effect), e, Capture::Moved)
                    }
                    // "Add N mana of any one color": one color chosen, all N of it (none for 0).
                    ManaSpec::OneOf(_) if k == 0 => (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved),
                    ManaSpec::OneOf(colors) => {
                        f.wait =
                            Some(Wait::Color { who: p, colors: colors.clone(), amount: k, only: restriction, until });
                        return Some(self.ask_wait(f));
                    }
                    // 106.7: a type that one of them could produce; none if there is none (106.5).
                    ManaSpec::CouldProduce { of, colors } => {
                        let mask = self.could_produce(&ev(self, of).objects(), *colors);
                        let colors: Vec<u8> = (0..6u8).filter(|c| mask & (1 << c) != 0).collect();
                        if colors.is_empty() || k == 0 {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                    // "Of any color among [objects]": a color they have; none if they have none.
                    ManaSpec::ColorsOf(of) => {
                        let mask = self.colors_of_mask(ctx, &env, of);
                        let colors: Vec<u8> = (0..5u8).filter(|c| mask & (1 << c) != 0).collect();
                        if colors.is_empty() || k == 0 {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                    // One mana of a color among these (a symbol's, or an index computed).
                    ManaSpec::Colors(args) => {
                        let mut colors: Vec<u8> = args
                            .iter()
                            .filter_map(|a| match ev(self, a) {
                                Value::Int(i) if (0..6).contains(&i) => Some(i as u8),
                                Value::Mana(m) => (0..5u8)
                                    .find(|&c| m.colored[c as usize] > 0)
                                    .or_else(|| (m.generic > 0 || m.colorless > 0).then_some(5)),
                                _ => None,
                            })
                            .collect();
                        colors.sort();
                        colors.dedup();
                        if colors.is_empty() || k == 0 {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else if let [c] = colors[..] {
                            let source = self.mana_source(ctx.this);
                            let e = alloc::vec![Event::AddMana {
                                player: p,
                                color: c,
                                amount: k,
                                source,
                                only: restriction,
                                until,
                            }];
                            (f.mana_cause.unwrap_or(Cause::Effect), e, Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                    // "Any type that land produced": what its latest tap for mana added (the mana
                    // ability's own mana, not triggered mana; 106.1b: colorless is a type).
                    ManaSpec::TappedFor(of) => {
                        let colors = ev(self, of).objects().first().map_or(Vec::new(), |&o| self.tapped_for(o));
                        if colors.is_empty() || k == 0 {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                    // 903.4, 903.4f: a color of the commanders' identity; none without one.
                    ManaSpec::Identity(_) if k == 0 => {
                        (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                    }
                    ManaSpec::Identity(who) => {
                        let bits = self.commander_identity(&ev(self, who).players());
                        let colors: Vec<u8> = (0..5u8).filter(|c| bits & (1 << c) != 0).collect();
                        if colors.is_empty() {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                }
            }
            _ => unreachable!("not a verb of mana"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
