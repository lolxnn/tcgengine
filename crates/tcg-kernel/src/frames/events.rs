//! Applying events (arch: engine.events.pipeline): a batch through the state, then what follows it: triggers (603.2),
//! control changes, and the checks that run after every batch.

use super::*;

impl Game {
    /// Steps 2–5 of arch: engine.events.pipeline for the final events of a batch (with their lineage).
    pub(crate) fn apply_events(&mut self, events: Vec<(Cause, Event, Option<crate::ids::EventId>)>) {
        self.apply_events_after(events, None);
    }

    /// `apply_events`; `earlier`: what its triggered abilities look back at, when the events are
    /// the result of a batch that was applied already (603.10d).
    fn apply_events_after(
        &mut self,
        mut events: Vec<(Cause, Event, Option<crate::ids::EventId>)>,
        earlier: Option<crate::triggers::Before>,
    ) {
        // 122.1: counters aren't put on a permanent (or given to a player) that can't have them.
        let blocked = |mods: Vec<(Mod, crate::interp::Ctx)>, kind: &str| {
            mods.iter().any(|(m, _)| matches!(m, Mod::CantHaveCounters(k) if k.as_deref().is_none_or(|k| k == kind)))
        };
        // 122.6: counters it enters with are judged on the permanent it will be (a creature you
        // control: Melira; found by XMage's PersistTest, persist's -1/-1 counter was placed).
        let entering: Vec<(ObjectId, PlayerId)> = events
            .iter()
            .filter_map(|(_, e, _)| match e {
                Event::Move { object, to: Zone::Battlefield, controller, .. } => {
                    let owner = self.state.object(*object)?.owner;
                    Some((*object, controller.unwrap_or(owner)))
                }
                _ => None,
            })
            .collect();
        events.retain(|(_, e, _)| match e {
            // (Gone since it was proposed: an "as it enters" choice of the same batch moved it.)
            Event::Move { object, .. } => self.state.object(*object).is_some(),
            Event::PutCounters { object, kind, .. }
                if let Some(&(_, c)) = entering.iter().find(|(o, _)| o == object) =>
            {
                !self.entering_counters_barred(*object, c, kind)
            }
            Event::PutCounters { object, kind, .. } => !blocked(self.legal_mods(Subject::Object(*object)), kind),
            Event::PutPlayerCounters { player, kind, .. } => !blocked(self.legal_mods(Subject::Player(*player)), kind),
            _ => true,
        });
        if events.is_empty() {
            return;
        }
        if let Some(limit) = self.state.count_batch() {
            self.state.end_on_limit(limit);
            return;
        }
        let before = earlier.or_else(|| self.before_batch(&events));
        let projection = self.projection_now();
        let controllers = self.controllers();
        let log_from = self.state.log().len();
        let batch = self.state.new_batch();
        let expanded = events;
        // 608.2h: last known information from the projection as it was before the batch (M1).
        for (_, e, _) in &expanded {
            let id = match e {
                // 702.26b: a permanent phasing out is treated as though it doesn't exist; what
                // still refers to it (a damage source) uses its last known information.
                Event::Move { object, .. }
                | Event::AbilityRemoved { object }
                | Event::LeftGame { object, .. }
                | Event::PhaseOut { object, .. } => *object,
                _ => continue,
            };
            if let (Some(o), Some(c)) = (self.state.object(id), self.chars(id))
                // (And a card leaving a public graveyard or exile: "if it was a creature card",
                // Cling to Dust. Not a hidden zone's: a discarded card is the card it became.)
                && matches!(o.zone, Zone::Battlefield | Zone::Stack | Zone::Graveyard | Zone::Exile)
            {
                let lki = crate::state::Lki {
                    chars: c.clone(),
                    card: o.card,
                    owner: o.owner,
                    controller: c.controller,
                    power: c.power,
                    toughness: c.toughness,
                    mana_value: c.mana_value,
                    attached_to: o.attached,
                    attached_player: o.attached_player,
                    counters: o.counters.clone(),
                    designations: self.state.designations_of(id),
                    token: o.token,
                    tapped: o.tapped,
                    face_down: o.face_down,
                    transformed: o.transformed,
                    zone: o.zone,
                    memory: self.state.memory(id).cloned(),
                    copy: self
                        .copy_source(id)
                        .filter(|s| *s != crate::state::CopySource { card: o.card, ..Default::default() })
                        .filter(|_| o.zone == Zone::Battlefield)
                        .map(alloc::boxed::Box::new),
                    // (A spell's stack data exists only once something was recorded for it.)
                    spell: (o.zone == Zone::Stack && o.instance != crate::state::NO_INSTANCE).then(|| {
                        alloc::boxed::Box::new((o.clone(), self.state.stack_data(id).cloned().unwrap_or_default()))
                    }),
                    attachments: self
                        .state
                        .battlefield()
                        .iter()
                        .copied()
                        .filter(|&a| self.state.object(a).is_some_and(|x| x.attached == Some(id)))
                        .collect(),
                };
                self.state.remember_lki(id, lki);
            }
        }
        for (cause, event, lineage) in expanded {
            let mut env = self.state.envelope(batch, cause, event);
            if let Some(l) = lineage {
                env.lineage = l;
            }
            if let Err(limit) = self.state.apply(&self.db, env) {
                self.state.end_on_limit(limit);
                return;
            }
        }
        self.check_game_over();
        // 608.2h: what entered in this batch, as it is now that the batch is applied (turn
        // history judges it so, even after it leaves).
        let entered: Vec<ObjectId> = self.state.log()[log_from..]
            .iter()
            .filter_map(|e| match e.env.event {
                Event::Move { new: Some(n), to: Zone::Battlefield, .. } => Some(n),
                _ => None,
            })
            .collect();
        for n in entered {
            if let Some(c) = self.chars(n) {
                self.state.remember_entered(n, c);
            }
        }
        if self.state.outcome().is_none() {
            self.after_batch(log_from, controllers, projection);
        }
        // Step 8: trigger matching.
        if let Some(b) = before
            && self.state.outcome().is_none()
        {
            self.remember_history(log_from, batch, &b);
            self.match_triggers(log_from, batch, b);
        }
        // 800.4a: a player who lost in this batch leaves the game as soon as they do.
        let leaving = self.departing();
        if !leaving.is_empty() && self.state.outcome().is_none() {
            self.leave_game(&leaving);
        }
    }

    /// Projected controllers of permanents.
    pub(crate) fn controllers(&self) -> Vec<(ObjectId, PlayerId)> {
        self.with_projection(|p| {
            self.state.battlefield().iter().filter_map(|id| p.chars.get(id).map(|c| (*id, c.controller))).collect()
        })
    }

    fn after_batch(
        &mut self,
        log_from: usize,
        before: Vec<(ObjectId, PlayerId)>,
        projection: alloc::sync::Arc<crate::chars::Projection>,
    ) {
        use crate::value::Value;
        let mut out: Vec<(Cause, Event, Option<crate::ids::EventId>)> = Vec::new();
        // Step 4, 610.3: a source that left returns what it exiled, right away.
        let left: Vec<ObjectId> = self.state.log()[log_from..]
            .iter()
            .filter_map(|e| match e.env.event {
                Event::Move { object, from: Zone::Battlefield, .. }
                | Event::LeftGame { object, from: Zone::Battlefield, .. } => Some(object),
                _ => None,
            })
            .collect();
        for (src, obj, auto) in self.state.links().to_vec() {
            if auto && left.contains(&src) && self.state.object(obj).is_some_and(|o| o.zone == Zone::Exile) {
                // To its previous zone: a card exiled from a hand goes back there (Brain Maggot; found
                // by XMage's test of it).
                let was = self.state.log().iter().rev().find_map(|e| match e.env.event {
                    Event::Move { from, new: Some(n), .. } if n == obj && !e.undone => Some(from),
                    _ => None,
                });
                self.follow_up.push(move_to(obj, was.unwrap_or(Zone::Battlefield), Position::Top));
            }
        }
        // 111.1: tokens just created enter the battlefield now, by a move like any permanent, so
        // every "enters" rule applies once, in one place (enters replacements 614.1c and 614.12,
        // loyalty 306.5b, enters triggers; the duplicated-path audit, S1). Tapped and attacking
        // (508.4) go with the move.
        let created: Vec<Event> = self.state.log()[log_from..]
            .iter()
            .filter(|e| matches!(e.env.event, Event::CreateTokens { .. }))
            .map(|e| e.env.event.clone())
            .collect();
        for e in created {
            let Event::CreateTokens { created: ids, controller, tapped, attacking, counters, .. } = e else { continue };
            for (i, id) in ids.into_iter().enumerate() {
                if self.state.object(id).is_none_or(|o| o.zone != Zone::Staging) {
                    continue;
                }
                // 508.4: those a replacement effect added are attacking too (Mondrak's ruling), what
                // the effect's own attack. (Bound: where their controller chooses what each token
                // attacks, they don't choose again for the added ones.)
                let attack = attacking.get(i).or_else(|| attacking.get(i % attacking.len().max(1))).copied();
                self.follow_up.push(Event::Move {
                    object: id,
                    card: None,
                    from: Zone::Staging,
                    to: Zone::Battlefield,
                    position: Position::Top,
                    tapped: tapped || attack.is_some(),
                    controller: Some(controller),
                    new: None,
                });
                if let Some((player, walker)) = attack {
                    self.follow_up.push(Event::JoinCombat { object: id, player, walker });
                }
                // 122.6: the counters it enters with, a companion of the move (as `move :with-counters`).
                if let Some((kind, amount)) = &counters {
                    self.follow_up.push(Event::PutCounters {
                        object: id,
                        kind: kind.clone(),
                        amount: *amount,
                        by: Some(controller),
                    });
                }
            }
        }
        // Step 6, arch: engine.events.pipeline: control changes from the projection diff.
        let after = self.controllers();
        let mut back = false;
        for &(id, from) in &before {
            if let Some(&(_, to)) = after.iter().find(|(x, _)| *x == id)
                && to != from
            {
                // 603.10d
                back = true;
                out.push((Cause::Procedure, Event::ControlChanged { object: id, from, to }, None));
            }
        }
        // 506.4: an attacking or blocking creature that stopped being a creature, or an attacked
        // planeswalker that stopped being a planeswalker, is removed from combat.
        if let Some(k) = self.state.combat() {
            let mut lost: Vec<ObjectId> = Vec::new();
            self.with_projection(|p| {
                let is = |o: ObjectId, t: CardType| p.chars.get(&o).is_none_or(|c| c.is(t));
                let fighting = k.attackers.iter().map(|a| a.0).chain(k.blocks.iter().map(|b| b.0));
                lost.extend(fighting.filter(|&o| !is(o, CardType::Creature)));
                let walkers = k.at_planeswalker.iter().map(|a| a.1).filter(|o| !k.lost_targets.contains(o));
                // 506.4d: one that is still a blocking creature stays.
                lost.extend(walkers.filter(|&o| {
                    !is(o, CardType::Planeswalker) && !k.blocks.iter().any(|b| b.0 == o && is(o, CardType::Creature))
                }));
            });
            lost.sort();
            lost.dedup();
            out.extend(
                lost.into_iter()
                    .filter(|o| self.state.battlefield().contains(o))
                    .map(|object| (Cause::Procedure, Event::RemovedFromCombat { object }, None)),
            );
        }
        // "Doesn't untap during its controller's next untap step": over once that step is.
        let upkeep_of: Vec<PlayerId> = self.state.log()[log_from..]
            .iter()
            .filter_map(|e| match e.env.event {
                Event::StepBegan { step: Step::Upkeep } => Some(self.state.active()),
                _ => None,
            })
            .collect();
        for e in self.state.effects().to_vec() {
            if let tcg_ir::Duration::ThroughNextUntapOf(p) = &e.duration
                && self.eval(e.ctx, &e.env, p).players().iter().any(|p| upkeep_of.contains(p))
            {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            }
        }
        // Delayed start (Gideon Jura): active from the player's next turn, over when it ends.
        let turn_began: Vec<PlayerId> = self.state.log()[log_from..]
            .iter()
            .filter_map(|e| match e.env.event {
                Event::TurnBegan { player, .. } => Some(player),
                _ => None,
            })
            .collect();
        for e in self.state.effects().to_vec() {
            let tcg_ir::Duration::DuringNextTurnOf(p) = &e.duration else { continue };
            if e.started && !turn_began.is_empty() {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            } else if !e.started && self.eval(e.ctx, &e.env, p).players().iter().any(|p| turn_began.contains(p)) {
                out.push((Cause::Procedure, Event::EffectStarted { id: e.id }, None));
            }
        }
        // 702.131b: the city's blessing. Garruk's Horde: the top card of the library is revealed; 401.5: or
        // looked at by its owner, not while a spell or ability is being announced.
        for (p, what) in self.top_and_ascend() {
            let to = match what {
                Mod::Ascends => {
                    if !self.state.blessed(p) && after.iter().filter(|(_, c)| *c == p).count() >= 10 {
                        out.push((Cause::Procedure, Event::CityBlessing { player: p }, None));
                    }
                    continue;
                }
                Mod::LookAtTop => crate::ids::PlayerSet(1 << p.0),
                _ => crate::ids::PlayerSet::all(self.state.players()),
            };
            if !self.state.in_scope()
                && let Some(&top) = self.state.player(p).library.last()
                && self.state.object(top).is_some_and(|o| o.known_to.0 & to.0 != to.0)
            {
                out.push((Cause::Procedure, Event::Reveal { objects: vec![top], to }, None));
            }
        }
        // "Until your next turn": ends as that turn begins.
        let began: Vec<PlayerId> = self.state.log()[log_from..]
            .iter()
            .filter_map(|e| match e.env.event {
                Event::TurnBegan { player, .. } => Some(player),
                _ => None,
            })
            .collect();
        // "Until your next end step": ends as that step begins (an end step begun before the effect was
        // created is in an earlier batch).
        let end_step = self.state.log()[log_from..]
            .iter()
            .any(|e| matches!(e.env.event, Event::StepBegan { step: crate::state::Step::End }));
        for e in self.state.effects().to_vec() {
            if end_step && e.duration == tcg_ir::Duration::UntilYourNextEndStep && self.state.active() == e.ctx.you {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            }
            if e.duration == tcg_ir::Duration::UntilYourNextTurn && began.contains(&e.ctx.you) {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            }
            // "Until the end of your next turn": that turn has begun; it ends in its cleanup.
            if e.duration == tcg_ir::Duration::ThroughYourNextTurn && !e.started && began.contains(&e.ctx.you) {
                out.push((Cause::Procedure, Event::EffectStarted { id: e.id }, None));
            }
        }
        // "Until you lose control of it": none of the objects it affects is under its controller's
        // control any more (702.62a; a spell's set follows it onto the battlefield, 400.7a).
        for e in self.state.effects().to_vec() {
            if e.duration == tcg_ir::Duration::UntilControlLost
                && !e.sets.iter().flatten().any(|&o| self.chars(o).is_some_and(|c| c.controller == e.ctx.you))
            {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            }
        }
        // 702.151b: an Equipment with reconfigure attached to another creature, by any means, stops being a creature
        // until it becomes unattached from that creature: an effect of the rule, not of the ability, so it lasts
        // if the Equipment loses reconfigure (rulings).
        out.extend(self.reconfigured(log_from).into_iter().map(|e| (Cause::Procedure, e, None)));
        // One-way durations (611.2b, S4): end the first time the condition fails.
        for e in self.state.effects().to_vec() {
            if let tcg_ir::Duration::While(c) = &e.duration
                && !self.eval(e.ctx, &e.env, c).truthy()
            {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            }
        }
        // ... watched from when the spell or ability was put on the stack: once its announcement
        // is complete (601.2i, 602.2), so not the top object while that is still in progress.
        let announcing = if self.state.in_scope() { self.state.stack().last().copied() } else { None };
        for &o in self.state.stack().to_vec().iter() {
            if Some(o) == announcing {
                continue;
            }
            let Some(obj) = self.state.object(o) else { continue };
            let Some(data) = self.state.stack_data(o).cloned() else { continue };
            if data.watch_failed {
                continue;
            }
            let (card, controller) = (obj.card, obj.controller);
            let def = self.db.def(card);
            if data.program.is_some() {
                continue;
            }
            let prog = match data.ability {
                Some((_, i)) => match def.abilities.get(i as usize).map(|a| a.unhidden()) {
                    Some(tcg_ir::Ability::Activated { program, .. } | tcg_ir::Ability::Triggered { program, .. }) => {
                        program
                    }
                    _ => continue,
                },
                None => match def.abilities.iter().find_map(|a| match a {
                    tcg_ir::Ability::Spell(p) if p.header.via.is_none() || p.header.via == data.via => Some(p),
                    _ => None,
                }) {
                    Some(p) => p,
                    None => continue,
                },
            };
            let mut conds = Vec::new();
            whiles(&prog.body, &mut conds);
            if conds.is_empty() {
                continue;
            }
            let mut env = data.env.clone();
            env.resize(prog.binds.len().max(env.len()), Value::None);
            let this = data.ability.map_or(o, |(s, _)| s);
            let ctx = crate::interp::Ctx { this, you: controller, it: None };
            if conds.iter().any(|c| !self.eval(ctx, &env, c).truthy()) {
                out.push((Cause::Procedure, Event::WatchFailed { object: o }, None));
            }
        }
        // 702.145c-d, 702.145f-g: day/night and the daybound and nightbound permanents, immediately.
        out.extend(self.day_night_now().into_iter().map(|e| (Cause::Procedure, e, None)));
        if !out.is_empty() {
            let earlier = back.then(|| self.before_control_change(projection, before.into_iter().map(|(o, _)| o)));
            self.apply_events_after(out, earlier);
        }
    }

    /// 702.151b: for each Equipment with reconfigure that this batch attached to another creature, the effect by
    /// which it isn't a creature: a recorded type-changing effect (layer 4, 613.1d; its creature types go with
    /// the type, 205.1a) with its own timestamp (613.7a), lasting while the Equipment stays attached to that
    /// creature (binding 0) and both stay on the battlefield.
    fn reconfigured(&self, log_from: usize) -> Vec<Event> {
        use crate::value::Value;
        use tcg_ir::{Bind, Expr, Pred};
        let mut out = Vec::new();
        for entry in &self.state.log()[log_from..] {
            let Event::Attach { object, to, .. } = entry.env.event else { continue };
            // (An Equipment put onto the battlefield attached: the permanent its move made.)
            let id = if self.state.object(object).is_some() {
                object
            } else {
                match self.state.log()[log_from..].iter().find_map(|e| match e.env.event {
                    Event::Move { object: o, new: Some(n), .. } if o == object => Some(n),
                    _ => None,
                }) {
                    Some(n) => n,
                    None => continue,
                }
            };
            if self.state.object(id).is_none_or(|o| o.zone != Zone::Battlefield || o.attached != Some(to)) {
                continue;
            }
            let (Some(w), Some(t)) = (self.chars(id), self.chars(to)) else { continue };
            if !(w.has("reconfigure") && w.subtypes.iter().any(|s| s == "equipment") && t.is(CardType::Creature)) {
                continue;
            }
            let env = alloc::vec![Value::Object(to)];
            if self.state.effects().iter().any(|e| e.ctx.this == id && e.env == env && e.follows.is_none()) {
                continue;
            }
            let attached = Expr::And(alloc::vec![
                Expr::Holds(alloc::boxed::Box::new(Expr::Var(Bind(0))), Pred::Any),
                Expr::Holds(
                    alloc::boxed::Box::new(Expr::This),
                    Pred::AttachedTo(alloc::boxed::Box::new(Expr::Var(Bind(0))))
                ),
            ]);
            out.push(Event::CreateEffect {
                source: id,
                card: None,
                controller: w.controller,
                duration: tcg_ir::Duration::While(attached),
                rules: alloc::vec![tcg_ir::Rule::Affect {
                    set: Expr::This,
                    mods: alloc::vec![Mod::RemoveTypes(alloc::vec![CardType::Creature])],
                }],
                sets: alloc::vec![alloc::vec![id]],
                players: alloc::vec![Vec::new()],
                env,
                x: 0,
                grant_args: Vec::new(),
                follows: None,
                id: None,
                copied: None,
            });
        }
        out
    }
}
