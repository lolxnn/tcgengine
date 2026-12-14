//! Verbs (arch: engine.interp.verbs), the stack: countering, retargeting, casting and playing (601, 701.6, 115.7).

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_stack(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            // 701.6a: a countered spell goes to its owner's graveyard.
            // 701.6a; an ability is removed from the stack (701.6b); 101.2: "can't be countered".
            Verb::Counter(x, to) => (
                Cause::Counter,
                live(self, x)
                    .into_iter()
                    .filter(|&o| {
                        on(self, o, Zone::Stack)
                            && !self.legal_mods_env(crate::chars::Subject::Object(o)).iter().any(|(m, mctx, menv)| {
                                match m {
                                    tcg_ir::Mod::CantBeCountered => true,
                                    tcg_ir::Mod::CantBeCounteredBy(p) => self.matches(*mctx, menv, ctx.this, p),
                                    _ => false,
                                }
                            })
                    })
                    .flat_map(|o| {
                        let gone = match self.state.stack_data(o).and_then(|d| d.ability) {
                            Some(_) => Event::AbilityRemoved { object: o },
                            None => mv(o, to.map_or(Zone::Graveyard, zone_of), Place::Top, false, None),
                        };
                        // 701.6a: "whenever a spell or ability you control counters a spell": the
                        // countered one, read as it last existed, and the controller of the one that
                        // countered it (`performs … :action counter`).
                        let action = Event::KeywordAction {
                            player: ctx.you,
                            action: "counter".into(),
                            object: Some(o),
                            with: None,
                        };
                        [gone, action]
                    })
                    .collect(),
                Capture::Moved,
            ),
            // 115.7b: one target of the spell becomes this object (its changer chooses which), or,
            // with `all`, every target that can.
            Verb::Retarget { spell, to, all } => {
                let spell = ev(self, spell).objects().into_iter().find(|&o| on(self, o, Zone::Stack));
                let to = ev(self, to).objects().first().copied();
                let mut e = Vec::new();
                if let (Some(s), Some(to)) = (spell, to) {
                    let data = self.state.stack_data(s).cloned().unwrap_or_default();
                    let targets = data.targets.clone();
                    let slots = self.spell_targets(s);
                    let you = self.state.object(s).map_or(ctx.you, |o| o.controller);
                    let sctx = Ctx { this: data.ability.map_or(s, |(src, _)| src), you, it: None };
                    // 115.7: only to a legal target; a slot it can't be stays as it is.
                    let legal = |i: usize| {
                        slots.get(i).is_none_or(|t| {
                            crate::interp::target_candidates(self, sctx, &data.env, &t.from)
                                .contains(&crate::protocol::TargetChoice::Object(to))
                        })
                    };
                    // 115.7: any target, a player's included (found by XMage's Spellskite test: a
                    // Lightning Bolt aimed at a player wasn't redirected); 115.7a: to another target.
                    let new = crate::protocol::TargetChoice::Object(to);
                    let can: Vec<u16> = (0..targets.len())
                        .filter(|&i| targets[i].is_some_and(|t| t != new) && legal(i))
                        .map(|i| i as u16)
                        .collect();
                    if !*all && can.len() > 1 {
                        let targets = can.iter().filter_map(|&i| targets[i as usize]).collect();
                        let max = can.len() as u32 - 1;
                        f.wait = Some(Wait::Retarget { spell: s, to, slots: can });
                        let kind = DecisionKind::ChooseNumber { reason: Reason::ChangeTarget { targets }, min: 0, max };
                        return Some(Next::Ask(Frame::Program(f.clone()), ctx.you, kind));
                    }
                    e = self.retarget_events(s, to, &can);
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // Play it without paying its mana cost: a land is played (305.1, 305.2: only with a land
            // play left on your turn), anything else is cast now (601.2b).
            Verb::PlayFree(x, spell) => {
                let card = ev(self, x).objects().first().copied().filter(|&o| self.state.object(o).is_some())?;
                // "Play" a card: any of its faces, the lands as lands (712.9). "Cast": never a land.
                let lands = if spell.is_none() { self.land_faces(ctx.you, card) } else { Vec::new() };
                let faces = self.castable_faces(ctx, &env, card, spell.as_ref());
                if let ([land], []) = (lands.as_slice(), faces.as_slice()) {
                    (Cause::PlayLand, vec![self.play_land(ctx.you, card, *land)], Capture::Moved)
                } else if !lands.is_empty() {
                    let labels = lands.iter().chain(&faces).map(|&x| self.face_name(card, x)).collect::<Vec<_>>();
                    let max = labels.len() as u32 - 1;
                    f.wait = Some(Wait::PlayFace { card, lands, casts: faces, capture });
                    let kind = DecisionKind::ChooseNumber { reason: Reason::Options { labels }, min: 0, max };
                    return Some(Next::Ask(Frame::Program(f.clone()), ctx.you, kind));
                } else if faces.is_empty() {
                    if let Some(b) = capture {
                        f.env[b as usize] = Value::Objects(Vec::new());
                    }
                    return None;
                } else {
                    return Some(self.cast_free(f, card, faces, capture));
                }
            }
            // 608.2g: cast it now for the given cost (not a land; "can't cast" applies, 101.2).
            Verb::CastPaying(x, cost, spell) => {
                let card = ev(self, x).objects().first().copied().filter(|&o| self.state.object(o).is_some())?;
                let faces = self.castable_faces(ctx, &env, card, spell.as_ref());
                if faces.is_empty() {
                    if let Some(b) = capture {
                        f.env[b as usize] = Value::Objects(Vec::new());
                    }
                    return None;
                }
                // A mana part given by an expression (a keyword's cost parameter) is fixed now,
                // into the cost's mana (601.2f).
                let mut cost = cost.clone();
                // A whole cost given by a keyword's cost parameter (702.35a madness—[cost]): its
                // mana and parts (its bindings are its own definition's, not this program's).
                if let [tcg_ir::CostPart::Given(e)] = cost.parts.as_slice() {
                    cost = match ev(self, e) {
                        Value::Cost(c) => tcg_ir::Cost { mana: c.mana, parts: tcg_ir::unbound(&c.parts) },
                        _ => tcg_ir::Cost::default(),
                    };
                }
                let mut mana = cost.mana.unwrap_or_default();
                cost.parts.retain(|part| match part {
                    tcg_ir::CostPart::Mana(e) => match ev(self, e) {
                        Value::Mana(m) => {
                            mana.add(&m);
                            false
                        }
                        _ => true,
                    },
                    _ => true,
                });
                cost.mana = Some(mana);
                let cast = self.begin_cast_paying(ctx.you, card, cost, faces);
                if let Some(b) = capture {
                    f.wait = Some(Wait::Child {
                        bind: b,
                        kind: Capture::Cast,
                        log_from: self.state.log().len(),
                        of: Acted::default(),
                    });
                }
                return Some(Next::Call(Frame::Program(f.clone()), cast));
            }
            _ => unreachable!("not a verb of stack"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
