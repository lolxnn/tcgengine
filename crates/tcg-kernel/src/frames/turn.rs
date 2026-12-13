//! Turns and steps (500–514): the turn order, each step's turn-based actions, priority, and the
//! cleanup step (514).

use super::*;

impl Game {
    pub(super) fn step_turns(&mut self) -> Next {
        // 500.7: an extra turn comes first (the most recently created); the turn order then
        // resumes after the last regular turn.
        let extra = if self.state.turn_number() == 0 { None } else { self.state.take_extra_turn() };
        let next = match (extra, self.state.turn_number()) {
            (Some(p), _) => p,
            (None, 0) => self.state.starting_player().unwrap_or(PlayerId(0)),
            (None, _) => {
                // 800.4k: a player who left doesn't begin a turn. The turn order lists only
                // players still in the game, so it starts with the active player only if they
                // are still in it (800.4j: the turn went on without them).
                let active = self.state.regular_turn().unwrap_or(self.state.active());
                let order = self.state.turn_order_from(active);
                let next = if order.first() == Some(&active) { order.get(1) } else { order.first() };
                let next = next.copied().unwrap_or(active);
                // 800.4m: the turns of players who left that would have begun before it.
                let n = self.state.players();
                let mut seat = PlayerId((active.0 + 1) % n);
                while seat != next && seat != active {
                    self.turn_would_have_begun(seat);
                    seat = PlayerId((seat.0 + 1) % n);
                }
                next
            }
        };
        if extra.is_none() {
            self.state.set_regular_turn(next);
        }
        let number = self.state.turn_number() + 1;
        if number > self.state.limits().max_turns {
            self.state.end_on_limit(crate::setup::Limit::Turns);
            return Next::Pop;
        }
        let mut plan: Vec<(Step, u32)> = Step::TURN.iter().map(|&s| (s, 0)).collect();
        // 103.8a: in a two-player game the starting player skips the draw step of the first turn.
        if number == 1 && self.state.players() == 2 {
            plan.retain(|&(s, _)| s != Step::Draw);
        }
        plan.reverse();
        Next::Call(Frame::Turns, Frame::Turn { player: next, number, plan, began: false })
    }

    pub(super) fn step_turn(&mut self, player: PlayerId, number: u32, mut plan: Vec<(Step, u32)>, began: bool) -> Next {
        if !began {
            let event = Event::TurnBegan { player, number };
            return Next::Call(
                Frame::Turn { player, number, plan, began: true },
                propose(Cause::Procedure, vec![event]),
            );
        }
        // 500.8: between two phases, the phases added after the one that ended: the most recently
        // created first. Any main phase they add is a postcombat main phase (505.1a).
        if plan.last().is_none_or(|(s, _)| s.starts_phase()) {
            for group in self.state.take_added_phases() {
                for (phase, id) in group.into_iter().rev() {
                    match phase {
                        tcg_ir::PhaseName::Main => plan.push((Step::PostcombatMain, id)),
                        tcg_ir::PhaseName::Combat => plan.extend(Step::COMBAT.iter().rev().map(|&s| (s, id))),
                    }
                }
            }
        }
        match plan.pop() {
            // 500.11: a skipped combat phase.
            Some((Step::BeginningOfCombat, _)) if self.state.take_combat_skip(player) => {
                plan.truncate(plan.len() + 1 - Step::COMBAT.len());
                Next::Keep(Frame::Turn { player, number, plan, began })
            }
            // 614.10, 500.11: a step an effect has them skip: proceed past it as though it didn't exist.
            Some((step, _)) if self.skips_step(player, step) => Next::Keep(Frame::Turn { player, number, plan, began }),
            Some((step, added)) => {
                self.state.set_added_phase(added);
                Next::Call(Frame::Turn { player, number, plan, began }, Frame::Step { step, stage: 0 })
            }
            None => Next::Pop,
        }
    }

    /// 614.10: whether an effect has this player skip this step of their turn, judged as it would begin (once it
    /// has begun it can't be skipped).
    fn skips_step(&self, player: PlayerId, step: Step) -> bool {
        let name = crate::triggers::step_name(step);
        self.legal_mods(Subject::Player(player)).iter().any(|(m, _)| *m == Mod::SkipStep(name))
    }

    pub(super) fn step_step(&mut self, step: Step, stage: u8) -> Next {
        let active = self.state.active();
        // (Declared or put there: also when all were removed from combat since, 506.4.)
        let attacking = self.state.combat().is_some_and(|c| !c.attackers.is_empty() || !c.removed.is_empty());
        match stage {
            0 => {
                // 508.8: no attackers, no declare-blockers or combat-damage step.
                if matches!(step, Step::DeclareBlockers | Step::CombatDamage) && !attacking {
                    return Next::Pop;
                }
                Next::Call(Frame::Step { step, stage: 1 }, propose(Cause::Procedure, vec![Event::StepBegan { step }]))
            }
            1 => {
                let after = Frame::Step { step, stage: 2 };
                match step {
                    // 502.3: untap all permanents the active player controls.
                    Step::Untap => {
                        // 502.1: the active player's phased-out permanents phase in, then 502.3 untap.
                        let mut phasing: Vec<ObjectId> = self
                            .state
                            .phased()
                            .iter()
                            .copied()
                            .filter(|&o| {
                                self.state.object(o).is_some_and(|x| x.controller == active)
                                    && !self.state.phased_with().iter().any(|(x, _)| *x == o)
                            })
                            .collect();
                        // 702.26g: with each, what phased out indirectly with it.
                        let mut i = 0;
                        while i < phasing.len() {
                            let host = phasing[i];
                            phasing
                                .extend(self.state.phased_with().iter().filter(|(_, h)| *h == host).map(|(x, _)| *x));
                            i += 1;
                        }
                        // 502.1, then 502.3: what phased in untaps with the rest (an untap proposed
                        // while it is phased out would be dropped, 702.26b).
                        if !phasing.is_empty() {
                            let events = phasing.iter().map(|&object| Event::PhaseIn { object }).collect();
                            return Next::Call(Frame::Step { step, stage: 1 }, propose(Cause::Procedure, events));
                        }
                        // 502.2, 732.2: second, day becomes night or night becomes day. Back in this stage
                        // the check doesn't change it again: the two changes ask for exclusive counts.
                        if let Some(to) = self.day_night_check() {
                            let events = self.day_night_events(to);
                            return Next::Call(Frame::Step { step, stage: 1 }, propose(Cause::Procedure, events));
                        }
                        let mut untaps: Vec<Event> = Vec::new();
                        untaps.extend(
                            self.state
                                .battlefield()
                                .iter()
                                .copied()
                                .filter(|&o| {
                                    self.state.object(o).is_some_and(|x| {
                                        x.tapped
                                            // (Its controller now, whoever its base controller is.)
                                            && (self.controller(o) == active
                                                || self.has_mod(o, &Mod::UntapsDuringOthersUntapSteps))
                                    })
                                })
                                .map(|object| Event::Untap { object }),
                        );
                        let after = Frame::Step { step, stage: 3 }; // 117.3a: no priority
                        if untaps.is_empty() {
                            Next::Keep(after)
                        } else {
                            Next::Call(after, propose(Cause::Procedure, untaps))
                        }
                    }
                    // 715.3c: as the precombat main phase begins, the active player puts a lore
                    // counter on each Saga they control with one or more chapter abilities (a
                    // turn-based action: no stack).
                    Step::PrecombatMain => {
                        let lore: Vec<Event> = self
                            .state
                            .battlefield()
                            .iter()
                            .copied()
                            .filter(|&o| {
                                self.controller(o) == active
                                    && self.chars(o).is_some_and(|c| c.subtypes.iter().any(|s| s == "saga"))
                                    && !self.chapters(o).is_empty()
                            })
                            .map(|object| Event::PutCounters {
                                object,
                                kind: alloc::string::String::from("lore"),
                                amount: 1,
                                by: Some(active),
                            })
                            .collect();
                        if lore.is_empty() {
                            Next::Keep(after)
                        } else {
                            Next::Call(after, propose(Cause::Procedure, lore))
                        }
                    }
                    // 504.1; 800.4j: no active player left to draw.
                    Step::Draw if self.state.player(active).lost.is_some() => Next::Keep(after),
                    Step::Draw => {
                        Next::Call(after, propose(Cause::Procedure, vec![Event::Draw { player: active, card: None }]))
                    }
                    Step::DeclareAttackers => {
                        Next::Call(after, Frame::Attackers { declared: Vec::new(), at: Vec::new() })
                    }
                    Step::DeclareBlockers => Next::Call(after, Frame::Blockers { declared: Vec::new(), by: 0 }),
                    Step::CombatDamage => {
                        let combat = self.state.combat().cloned().unwrap_or_default();
                        let todo = combat.attackers.iter().map(|a| a.0).collect();
                        let fighting: Vec<ObjectId> =
                            combat.attackers.iter().map(|a| a.0).chain(combat.blocks.iter().map(|b| b.0)).collect();
                        let strikes = |o: &ObjectId, k: &str| self.chars(*o).is_some_and(|c| c.has(k));
                        let first: Vec<ObjectId> = fighting
                            .iter()
                            .copied()
                            .filter(|o| strikes(o, "first-strike") || strikes(o, "double-strike"))
                            .collect();
                        // 510.4: a first-strike step, then a second step.
                        let (deals, mark) = match (&combat.first_strike, combat.second_step) {
                            (None, _) if !first.is_empty() => {
                                (Some(first.clone()), Some(Event::CombatDamageStep { first: true, had: first }))
                            }
                            (Some(had), false) => {
                                let had = had.clone();
                                let rest = fighting
                                    .into_iter()
                                    .filter(|o| !had.contains(o) || strikes(o, "double-strike"))
                                    .collect();
                                (Some(rest), Some(Event::CombatDamageStep { first: false, had }))
                            }
                            _ => (None, None),
                        };
                        let damage = Frame::Damage(Damage {
                            assigned: Vec::new(),
                            todo,
                            dividing: None,
                            deals,
                            divided: Vec::new(),
                            unblocked: Vec::new(),
                        });
                        match mark {
                            Some(e) => Next::Call(Frame::Step { step, stage: 5 }, propose(Cause::Procedure, vec![e])),
                            None => Next::Call(after, damage),
                        }
                    }
                    Step::Cleanup => Next::Call(Frame::Step { step, stage: 3 }, Frame::Cleanup { stage: 0 }),
                    _ => Next::Keep(after),
                }
            }
            2 => Next::Call(Frame::Step { step, stage: 3 }, Frame::Priority { player: active, passes: 0, sba: true }),
            // After a CombatDamageStep marker: the damage of this step.
            5 => {
                let combat = self.state.combat().cloned().unwrap_or_default();
                let fighting: Vec<ObjectId> =
                    combat.attackers.iter().map(|a| a.0).chain(combat.blocks.iter().map(|b| b.0)).collect();
                let had = combat.first_strike.clone().unwrap_or_default();
                let deals: Vec<ObjectId> = if combat.second_step {
                    fighting
                        .into_iter()
                        .filter(|o| !had.contains(o) || self.chars(*o).is_some_and(|c| c.has("double-strike")))
                        .collect()
                } else {
                    had
                };
                let todo = combat.attackers.iter().map(|a| a.0).collect();
                Next::Call(
                    Frame::Step { step, stage: 2 },
                    Frame::Damage(Damage {
                        assigned: Vec::new(),
                        todo,
                        dividing: None,
                        deals: Some(deals),
                        divided: Vec::new(),
                        unblocked: Vec::new(),
                    }),
                )
            }
            3 => {
                // 511.3: as the end of combat step ends, creatures are removed from combat.
                if step == Step::EndOfCombat && self.state.combat().is_some() {
                    return Next::Call(
                        Frame::Step { step, stage: 4 },
                        propose(Cause::Procedure, vec![Event::CombatEnded]),
                    );
                }
                Next::Keep(Frame::Step { step, stage: 4 })
            }
            _ => {
                // 106.4: mana pools empty at the end of each step.
                let empties: Vec<Event> = (0..self.state.players())
                    .map(PlayerId)
                    .filter_map(|player| {
                        let kept = self.kept_mana(player, step);
                        (kept.len() < self.state.player(player).mana.len())
                            .then_some(Event::PoolEmptied { player, kept })
                    })
                    .collect();
                // 510.4: after a first-strike combat damage step, a second one.
                let again = step == Step::CombatDamage
                    && self.state.combat().is_some_and(|c| c.first_strike.is_some() && !c.second_step);
                let next = if again { Some(Frame::Step { step, stage: 0 }) } else { None };
                match (empties.is_empty(), next) {
                    (true, None) => Next::Pop,
                    (true, Some(f)) => Next::Then(f),
                    (false, None) => Next::Then(propose(Cause::Procedure, empties)),
                    (false, Some(f)) => Next::Call(f, propose(Cause::Procedure, empties)),
                }
            }
        }
    }

    /// The units of a player's mana that effects keep as this step ends (exceptions to 106.4). 500.5:
    /// what lasts until the end of the step or phase has expired by then: "until end of combat" with
    /// the combat phase (500.5a), "until end of turn" in the cleanup step (514.2).
    fn kept_mana(&self, player: PlayerId, step: Step) -> Vec<u32> {
        let mana = &self.state.player(player).mana;
        if mana.is_empty() {
            return Vec::new();
        }
        let mods = self.legal_mods(Subject::Player(player));
        let kept = |u: &crate::state::ManaUnit| {
            mods.iter().any(|(m, _)| match m {
                Mod::KeepMana(c) => c.is_none_or(|c| c == u.color),
                _ => false,
            }) || match u.until {
                None => false,
                Some(tcg_ir::ManaLasts::EndOfTurn) => step != Step::Cleanup,
                Some(tcg_ir::ManaLasts::EndOfCombat) => Step::COMBAT.contains(&step) && step != Step::EndOfCombat,
            }
        };
        (0u32..).zip(mana).filter(|(_, u)| kept(u)).map(|(i, _)| i).collect()
    }

    /// 514
    pub(super) fn step_cleanup(&mut self, stage: u8) -> Next {
        let active = self.state.active();
        match stage {
            // 514.1: discard down to maximum hand size.
            0 => {
                let hand = self.hand(active);
                // 402.2: unless an effect says the player has no maximum hand size.
                let mods = self.legal_mods_env(Subject::Player(self.state.active()));
                let unlimited = mods.iter().any(|(m, ..)| *m == Mod::NoMaxHandSize);
                // 402.2, 613.11: effects that set or change it, in timestamp order.
                let max = mods.iter().fold(MAX_HAND as i64, |n, (m, ctx, env)| match m {
                    Mod::MaxHandSize(e, false) => self.eval(*ctx, env, e).int(),
                    Mod::MaxHandSize(e, true) => n + self.eval(*ctx, env, e).int(),
                    _ => n,
                });
                let max = max.max(0) as usize;
                if hand.len() > max && !unlimited {
                    let remaining = (hand.len() - max) as u32;
                    let kind = DecisionKind::ChooseObject {
                        reason: Reason::DiscardToHandSize,
                        from: hand,
                        remaining,
                        can_stop: false,
                    };
                    return Next::Ask(Frame::Cleanup { stage: 0 }, active, kind);
                }
                Next::Keep(Frame::Cleanup { stage: 1 })
            }
            // 514.2: damage wears off, on phased-out permanents too.
            1 => {
                let events: Vec<Event> = self
                    .state
                    .battlefield()
                    .iter()
                    .chain(self.state.phased())
                    .copied()
                    .filter(|&o| self.state.object(o).is_some_and(|x| x.damage > 0))
                    .map(|object| Event::DamageRemoved { object })
                    // ... and "until end of turn" effects end, in the same batch.
                    .chain(
                        self.state
                            .effects()
                            .iter()
                            .filter(|e| {
                                matches!(
                                    e.duration,
                                    tcg_ir::Duration::EndOfTurn | tcg_ir::Duration::NextTime { this_turn: true }
                                ) || (e.duration == tcg_ir::Duration::ThroughYourNextTurn
                                    && e.started
                                    && e.ctx.you == self.state.active())
                            })
                            .map(|e| Event::EndEffect { id: e.id }),
                    )
                    // ... and "this turn" delayed triggers.
                    .chain(
                        self.state
                            .delayed()
                            .iter()
                            .filter(|d| d.this_turn || d.only_turn.is_some_and(|t| t <= self.state.turn_number()))
                            .map(|d| Event::EndDelayed { id: d.id }),
                    )
                    .collect();
                let after = Frame::Cleanup { stage: 2 };
                if events.is_empty() { Next::Keep(after) } else { Next::Call(after, propose(Cause::Procedure, events)) }
            }
            // 514.3a: if state-based actions would be performed or triggered abilities are waiting
            // (a discard to hand size triggered something: found in census c2), players get
            // priority, and another cleanup step follows.
            2 => {
                if self.sba_events().is_empty() && self.state.triggers().is_empty() {
                    return Next::Pop;
                }
                Next::Call(Frame::Cleanup { stage: 3 }, Frame::Priority { player: active, passes: 0, sba: true })
            }
            _ => Next::Call(
                Frame::Cleanup { stage: 0 },
                propose(Cause::Procedure, vec![Event::StepBegan { step: Step::Cleanup }]),
            ),
        }
    }
}
