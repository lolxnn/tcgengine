//! Verbs (arch: engine.interp.verbs), tokens and copies (111, 707).

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_tokens(
        &mut self,
        f: &mut Box<ProgFrame>,
        v: &Verb,
        capture: Option<u16>,
        enter_counters: Option<(alloc::string::String, u32)>,
    ) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            // 610.3: exile until this leaves; if it already has, the exile doesn't happen.
            // 111.1
            Verb::CreateTokens { def, count, under, tapped, attacking, attacks, pt } => {
                let n = ev(self, count).int().max(0) as u32;
                let pt = pt.as_ref().map(|(p, t)| (ev(self, p).int() as i32, ev(self, t).int() as i32));
                let card = self.db.token_id(def);
                // 800.4b, 800.4d: no token is created under the control of a player who left.
                let under = player(self, under).filter(|p| self.state.player(*p).lost.is_none());
                let fixed = attacks.as_ref().map(|a| ev(self, a));
                let attacks = match self.token_attacks(f, under, *attacking, n, fixed.as_ref()) {
                    Ok(a) => a,
                    Err(next) => return Some(*next),
                };
                let e = match (card, under, n) {
                    (Some(card), Some(controller), 1..) => vec![Event::CreateTokens {
                        card,
                        controller,
                        count: n,
                        tapped: *tapped,
                        attacking: attacks,
                        pt,
                        counters: enter_counters.clone().filter(|(_, n)| *n > 0),
                        created: Vec::new(),
                        copy: None,
                        plus: Vec::new(),
                    }],
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 114.1
            Verb::CreateEmblem { def, under } => {
                let e = match (self.db.token_id(def), player(self, under)) {
                    // 800.4d: not for a player who left.
                    (Some(card), Some(controller)) if self.state.player(controller).lost.is_none() => {
                        vec![Event::CreateEmblem { card, controller, created: Vec::new() }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 707.2, 111.10: tokens that are copies of an object: created from its copiable values.
            Verb::CreateTokenCopy { of, count, under, except, tapped, attacking, attacks } => {
                let n = ev(self, count).int().max(0) as u32;
                let source = ev(self, of).objects().first().copied().and_then(|o| self.copy_source(o));
                // 800.4b, 800.4d: not under the control of a player who left.
                let under = player(self, under).filter(|p| self.state.player(*p).lost.is_none());
                // 508.4, 110.5b: "tapped and attacking", as for other tokens.
                let fixed = attacks.as_ref().map(|a| ev(self, a));
                let attacks = match self.token_attacks(f, under, *attacking, n, fixed.as_ref()) {
                    Ok(a) => a,
                    Err(next) => return Some(*next),
                };
                let e = match (source, under, n) {
                    (Some(s), Some(controller), 1..) => {
                        let mut excepts = s.except;
                        if !except.is_empty() {
                            // 707.2: the amounts of its exceptions are fixed as it's created.
                            let fix = |e: &Expr| Expr::Int(ev(self, e).int());
                            let mods = except
                                .iter()
                                .map(|m| match m {
                                    tcg_ir::Mod::SetBasePt(p, t) => tcg_ir::Mod::SetBasePt(fix(p), fix(t)),
                                    _ => m.clone(),
                                })
                                .collect();
                            let card = self
                                .state
                                .object(ctx.this)
                                .map(|o| o.card)
                                .or_else(|| self.state.lki(ctx.this).map(|l| l.card));
                            excepts.push((mods, ctx.this, ctx.you, env.to_vec(), card));
                        }
                        let copy = (s.transformed || s.values.is_some() || !excepts.is_empty()).then(|| {
                            alloc::boxed::Box::new(crate::events::CopyOrigin {
                                transformed: s.transformed,
                                values: s.values,
                                except: excepts,
                            })
                        });
                        vec![Event::CreateTokens {
                            card: s.card,
                            controller,
                            count: n,
                            tapped: *tapped,
                            attacking: attacks,
                            pt: s.pt,
                            counters: None,
                            created: Vec::new(),
                            copy,
                            plus: Vec::new(),
                        }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 707.12: a copy of the card (as the object is now, or became, or last was), in exile
            // under your control.
            Verb::CopyCard(x) => {
                let card = ev(self, x).objects().first().and_then(|&o| self.state.card_of(o));
                (
                    Cause::Effect,
                    card.map(|card| Event::CopyCard { card, controller: ctx.you, copy: None }).into_iter().collect(),
                    Capture::Copied,
                )
            }
            Verb::CopySpell { spell, by } => {
                // 113.7a: or as it last existed on the stack (storm copies of a countered spell).
                let spell = ev(self, spell).objects().into_iter().find(|&o| {
                    on(self, o, Zone::Stack)
                        || (self.state.object(o).is_none() && self.state.lki(o).is_some_and(|l| l.spell.is_some()))
                });
                let controller = match by {
                    Some(p) => player(self, p).unwrap_or(ctx.you),
                    None => ctx.you,
                };
                (
                    Cause::Effect,
                    spell.map(|original| Event::CopySpell { original, controller, object: None }).into_iter().collect(),
                    Capture::Copied,
                )
            }
            _ => unreachable!("not a verb of tokens"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
