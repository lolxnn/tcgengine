//! Resolving a spell or ability (608).

use super::*;

/// The stage of `Frame::Resolve` after a permanent spell's entry was proposed (608.3e).
const ENTERED: u8 = 3;

impl Game {
    pub(crate) fn step_resolve(&mut self, object: ObjectId, stage: u8, began: usize) -> Next {
        let Some(obj) = self.state.object(object) else { return Next::Pop };
        if obj.zone != Zone::Stack {
            return Next::Pop;
        }
        let card = obj.card;
        let controller = obj.controller;
        let data = self.state.stack_data(object).cloned().unwrap_or_default();
        let is_ability = data.ability.is_some();
        let key = match data.ability {
            Some((_, i)) => Some(ProgKey { card, ability: i }),
            // The face it is cast as (716.3b: an Adventure's own spell).
            None => self.spell_program(object).map(|(i, _)| ProgKey { card: self.face_card(object), ability: i }),
        };
        if stage == 1 {
            // 608.2n: an instant or sorcery goes to its owner's graveyard; an ability ceases to exist.
            // 716.3d: a spell cast as an Adventure is exiled instead (as it resolves only).
            let e = if is_ability {
                Event::AbilityRemoved { object }
            } else {
                Event::Move {
                    object,
                    card: None,
                    from: Zone::Stack,
                    to: if data.adventure { Zone::Exile } else { Zone::Graveyard },
                    position: Position::Top,
                    tapped: false,
                    controller: None,
                    new: None,
                }
            };
            return Next::Then(propose(Cause::Resolve, vec![e]));
        }
        // 608.3e: a permanent spell still here after its entry was proposed can't enter the battlefield: its
        // controller puts it into its owner's graveyard.
        if stage == ENTERED {
            let e = Event::Move {
                object,
                card: None,
                from: Zone::Stack,
                to: Zone::Graveyard,
                position: Position::Top,
                tapped: false,
                controller: None,
                new: None,
            };
            return Next::Then(propose(Cause::Resolve, vec![e]));
        }
        let Some(key) = key else {
            // 702.103b: a bestowed spell is the Aura it was cast as.
            let face = self.face_card(object);
            // 608.3b: an Aura spell whose target is illegal doesn't resolve.
            let players = self.enchant_players(face);
            let pred = self.enchant_pred(face);
            if pred.is_some() || players.is_some() {
                let sctx = Ctx { this: object, you: controller, it: None };
                let legal = data.targets.first().copied().flatten().is_some_and(|t| {
                    // Still a legal target (hexproof, protection …) and still enchantable.
                    let candidates = self.targets_of(ProgKey { card: face, ability: u16::MAX });
                    let still = candidates.first().is_some_and(|slot| {
                        crate::interp::target_candidates(self, sctx, &data.env, &slot.from).contains(&t)
                    });
                    still
                        && match (t, &pred, &players) {
                            (TargetChoice::Object(o), Some(pred), _) => {
                                self.state.object(o).is_some_and(|x| x.zone == Zone::Battlefield)
                                    && self.matches(sctx, &[], o, pred)
                            }
                            (TargetChoice::Player(p), _, Some(_)) => self.state.player(p).lost.is_none(),
                            _ => false,
                        }
                });
                let e = Event::Move {
                    object,
                    card: None,
                    from: Zone::Stack,
                    to: if legal { Zone::Battlefield } else { Zone::Graveyard },
                    position: Position::Top,
                    tapped: false,
                    controller: if legal { Some(controller) } else { None },
                    new: None,
                };
                // 608.3b, 702.103e: a bestowed Aura spell ceases to be bestowed and resolves as a
                // creature spell.
                if !legal && self.state.object(object).is_some_and(|o| o.bestowed) {
                    return Next::Call(
                        Frame::Resolve { object, stage: 0, began },
                        propose(Cause::Resolve, vec![Event::Bestowed { object, on: false }]),
                    );
                }
                if !legal {
                    return Next::Then(propose(Cause::Fizzle, vec![e]));
                }
                // 608.3c: it enters attached to what it was targeting (a companion in the batch, so
                // enters triggers see it attached). The stack data has the target, for a copy too
                // (707.10).
                let mut events = self.inherited_grants(object, controller);
                if self.db.resolution_recorded() {
                    events.insert(0, resolved(controller, object));
                }
                events.push(e);
                events.extend(data.targets.first().copied().flatten().map(|t| match t {
                    TargetChoice::Object(to) => Event::Attach { object, to, from: None },
                    TargetChoice::Player(to) => Event::AttachPlayer { object, to },
                }));
                return Next::Call(Frame::Resolve { object, stage: ENTERED, began }, propose(Cause::Resolve, events));
            }
            // 608.3: a permanent spell enters the battlefield under its controller's control.
            // 400.7b, 611.3d: with the abilities static abilities grant it (first: they follow it).
            let mut events = self.inherited_grants(object, controller);
            if self.db.resolution_recorded() {
                events.insert(0, resolved(controller, object));
            }
            events.push(Event::Move {
                object,
                card: None,
                from: Zone::Stack,
                to: Zone::Battlefield,
                position: Position::Top,
                tapped: false,
                controller: Some(controller),
                new: None,
            });
            // 709.5d: a Room enters with the half that was cast unlocked (709.5h: that unlocks it).
            if data.half != 0
                && let Some((l, r)) = self.db.halves_of(card)
            {
                let half = data.half - 1;
                events.push(Event::Unlock { object, half, door: if half == 0 { l } else { r } });
            }
            return Next::Call(Frame::Resolve { object, stage: ENTERED, began }, propose(Cause::Resolve, events));
        };
        let prog = match &data.program {
            Some(p) => (**p).clone(),
            None => program_of(self, key).clone(),
        };
        let this = data.ability.map_or(object, |(src, _)| src);
        let ctx = Ctx { this, you: controller, it: None };
        let mut env = data.env.clone();
        // 603.4: an intervening "if" is checked again as the ability resolves.
        if let Some((_, i)) = data.ability
            && data.program.is_none()
            && let Some(tcg_ir::Ability::Triggered { opts, .. }) =
                self.db.def(card).abilities.get(i as usize).map(|a| a.unhidden())
            && let Some(cond) = &opts.cond
        {
            let mut e2 = env.clone();
            e2.resize(prog.binds.len().max(e2.len()), Value::None);
            if !self.eval(ctx, &e2, cond).truthy() {
                return Next::Then(propose(Cause::Resolve, vec![Event::AbilityRemoved { object }]));
            }
        }
        // 603.4, 603.7: a delayed ability's intervening "if", again as it resolves.
        if let Some(cond) = &prog.header.cond {
            let mut e2 = env.clone();
            e2.resize(prog.binds.len().max(e2.len()), Value::None);
            if !self.eval(ctx, &e2, cond).truthy() {
                return Next::Then(propose(Cause::Resolve, vec![Event::AbilityRemoved { object }]));
            }
        }
        env.resize(prog.binds.len(), Value::None);
        // 608.2b: targets still legal? (700.2: only the chosen mode's, indexed as when cast.)
        let chosen_mode = prog.header.mode.and_then(|b| env.get(b.0 as usize)).map(|v| v.int() as u32);
        let slots: Vec<&tcg_ir::Target> =
            prog.header.targets.iter().filter(|t| mode_applies(t.mode, chosen_mode, prog.header.modes_any)).collect();
        // 608.2b: it doesn't resolve if it has targets and all of them, over every slot, are
        // illegal. Slots for which none was chosen ("up to", 115.6) don't count.
        let mut any_legal = false;
        let mut untargeted = true;
        for (slot, t) in slots.into_iter().enumerate() {
            let candidates = target_candidates(self, Ctx { this, you: controller, it: None }, &env, &t.from);
            if !(t.min == 1 && t.max == 1) {
                // A multi-target slot: illegal targets are dropped (608.2b); with none left it's
                // as if it had none.
                let kept: Vec<TargetChoice> = match &env[t.bind.0 as usize] {
                    Value::Targets(v) => {
                        untargeted &= v.is_empty() && t.min == 0;
                        // 608.2b, "for each player, … that player controls": a target that isn't its
                        // player's now is illegal; "controlled by different players": one whose
                        // controller changed and now shares one with another target (`Target::whose`).
                        let was = t.whose.and_then(|w| match env.get(w.0 as usize) {
                            Some(Value::Players(ps)) if ps.len() == v.len() => Some(ps.clone()),
                            _ => None,
                        });
                        let now: Vec<Option<PlayerId>> = v.iter().map(|x| self.target_whose(t.one_each, x)).collect();
                        // 608.2b, 601.2c: targets related to each other are judged again, each against
                        // all the others, one that is no longer legal read as it last existed (rulings
                        // of 2022-06-10 and 2024-03-08, cited in the note on 601.2c: two that no
                        // longer relate are both illegal).
                        let objs: Vec<ObjectId> = v
                            .iter()
                            .filter_map(|x| match x {
                                TargetChoice::Object(o) => Some(*o),
                                TargetChoice::Player(_) => None,
                            })
                            .collect();
                        let rctx = Ctx { this, you: controller, it: None };
                        let related = |x: &TargetChoice| match x {
                            TargetChoice::Object(o) => {
                                t.among.is_empty()
                                    || (self.among_alone(&t.among, *o)
                                        && objs.iter().all(|p| p == o || self.among_ok(rctx, &env, &t.among, *o, *p)))
                            }
                            TargetChoice::Player(_) => true,
                        };
                        v.iter()
                            .enumerate()
                            .filter(|&(i, x)| {
                                candidates.contains(x)
                                    && related(x)
                                    && was.as_ref().is_none_or(|was| {
                                        let changed = now[i] != Some(was[i]);
                                        if t.one_each == 3 {
                                            !(changed && now.iter().enumerate().any(|(j, p)| j != i && *p == now[i]))
                                        } else {
                                            !changed
                                        }
                                    })
                            })
                            .map(|(_, x)| *x)
                            .collect()
                    }
                    _ => {
                        untargeted &= t.min == 0;
                        Vec::new()
                    }
                };
                any_legal |= !kept.is_empty();
                env[t.bind.0 as usize] = Value::Targets(kept);
                continue;
            }
            untargeted = false;
            let chosen = data.targets.get(slot).copied().flatten();
            let legal = chosen.is_some_and(|c| candidates.contains(&c));
            if legal {
                any_legal = true;
            } else {
                env[t.bind.0 as usize] = Value::None;
            }
        }
        // Checked mode (step 6, invariant 4): no target that left is still bound.
        if self.state.checked() {
            let bound: Vec<Value> = prog
                .header
                .targets
                .iter()
                .filter(|t| mode_applies(t.mode, chosen_mode, prog.header.modes_any))
                .filter_map(|t| env.get(t.bind.0 as usize).cloned())
                .collect();
            self.check_targets_dropped(object, &bound);
        }
        if !any_legal && !untargeted {
            let e = if is_ability {
                Event::AbilityRemoved { object }
            } else {
                Event::Move {
                    object,
                    card: None,
                    from: Zone::Stack,
                    to: Zone::Graveyard,
                    position: Position::Top,
                    tapped: false,
                    controller: None,
                    new: None,
                }
            };
            return Next::Then(propose(Cause::Fizzle, vec![e]));
        }
        // 608.2: it resolves (608.2b passed): recorded first when a card reads it (stage 2 is
        // stage 0 once it is).
        if stage == 0 && !is_ability && self.db.resolution_recorded() {
            return Next::Call(
                Frame::Resolve { object, stage: 2, began },
                propose(Cause::Resolve, vec![resolved(controller, object)]),
            );
        }
        // 608.2: an ability's resolution, likewise, for "the Nth time this ability has resolved
        // this turn" (`times_resolved_this_turn`).
        if stage == 0 && is_ability && self.db.ability_resolution_recorded() {
            let e = Event::KeywordAction {
                player: controller,
                action: super::ABILITY_RESOLVED.into(),
                object: Some(object),
                with: None,
            };
            return Next::Call(Frame::Resolve { object, stage: 2, began }, propose(Cause::Resolve, vec![e]));
        }
        let mut pf = match &data.program {
            Some(p) => ProgFrame::rule(crate::interp::Prog::Rule(p.clone()), ctx, env),
            None => ProgFrame::new(key, ctx, env),
        };
        pf.stack = Some(object);
        // 611.2b: a one-way condition that failed on the stack and already holds again began
        // again before the resolution, not during it.
        if data.watch_failed {
            let body = match &data.program {
                Some(p) => p.body.clone(),
                None => prog.body.clone(),
            };
            let mut conds = Vec::new();
            crate::frames::whiles(&body, &mut conds);
            pf.while_regained = conds.iter().all(|c| self.eval(ctx, &pf.env, c).truthy());
        }
        Next::Call(Frame::Resolve { object, stage: 1, began }, Frame::Program(Box::new(pf)))
    }
}

/// 608.2, 608.3: the record that a spell resolved: a keyword action "resolve" by its controller,
/// on the spell (`(performs x PRED :action resolve)`).
fn resolved(controller: PlayerId, spell: ObjectId) -> Event {
    Event::KeywordAction { player: controller, action: "resolve".into(), object: Some(spell), with: None }
}

impl Game {
    /// 400.7b, 611.3d: the abilities static abilities grant a permanent spell as it resolves keep
    /// applying to the permanent it becomes ("Each creature spell you cast … has blitz", Henzie;
    /// no duration is stated: until the end of the game). One effect each, its set the spell
    /// (it follows the spell onto the battlefield, 400.7a), its arguments fixed as they are now.
    pub(crate) fn inherited_grants(&self, spell: ObjectId, controller: PlayerId) -> Vec<Event> {
        use crate::chars::{AbilityRef, Provenance};
        let Some(c) = self.chars(spell) else { return Vec::new() };
        c.abilities
            .iter()
            .filter_map(|a| {
                // (A static ability's grant, key 0; not the spell's own, nor an effect's, which
                // follows it already.)
                let Provenance::Granted { source, key } = a.provenance else { return None };
                if key.0 != 0 || source == spell {
                    return None;
                }
                let (m, card) = match &a.def {
                    AbilityRef::Keyword(k) => (
                        tcg_ir::Mod::AddAbility(alloc::boxed::Box::new(tcg_ir::Ability::Keyword(
                            k.clone(),
                            Vec::new(),
                        ))),
                        None,
                    ),
                    AbilityRef::Card { card, index } => {
                        (tcg_ir::Mod::Grant { index: *index, args: Vec::new() }, Some(*card))
                    }
                };
                Some(Event::CreateEffect {
                    source,
                    card,
                    controller,
                    duration: tcg_ir::Duration::Forever,
                    rules: alloc::vec![tcg_ir::Rule::Affect {
                        set: tcg_ir::Expr::Var(tcg_ir::Bind(0)),
                        mods: alloc::vec![m]
                    }],
                    sets: alloc::vec![alloc::vec![spell]],
                    players: alloc::vec![Vec::new()],
                    env: alloc::vec![Value::Object(spell)],
                    x: 0,
                    grant_args: alloc::vec![(0, 0, spell, a.args.clone())],
                    follows: None,
                    id: None,
                    copied: None,
                })
            })
            .collect()
    }
}
