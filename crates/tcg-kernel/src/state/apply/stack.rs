//! Applying events: The stack: abilities and spells, targets, choices made while casting.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_stack(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::AbilityOnStack { source, card, ability, controller, object, program, created } => {
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                let ts = self.timestamp();
                let all = PlayerSet::all(self.players());
                let id = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            card: *card,
                            instance: NO_INSTANCE,
                            owner: *controller,
                            controller: *controller,
                            zone: Zone::Stack,
                            tapped: false,
                            damage: 0,
                            timestamp: ts,
                            control_turn: self.core.turn_number,
                            attached: None,
                            counters: Vec::new(),
                            token: false,
                            emblem: false,
                            deathtouched: false,
                            face_down: false,
                            down_as: crate::state::FaceDown::Plain,
                            transformed: false,
                            transformed_at: 0,
                            prototyped: false,
                            bestowed: false,
                            base_pt: None,
                            attached_player: None,
                            known_to: all,
                        })
                        .ok_or(Limit::Objects)?,
                );
                self.core.stack.push(id);
                self.core.stack_data.push((
                    id,
                    StackData {
                        ability: Some((*source, *ability)),
                        program: program.clone(),
                        created: *created,
                        ..StackData::default()
                    },
                ));
                *object = Some(id);
            }
            Event::AbilityRemoved { object } => {
                self.core.stack.retain(|x| x != object);
                self.core.stack_data.retain(|(x, _)| x != object);
                self.core.objects.remove(object.0);
            }
            // 707.10: the copy has the original's characteristics and choices (S14); it isn't a
            // card (a token-like object that ceases to exist off the stack, 704.5e).
            Event::CopySpell { original, controller, object } => {
                // 113.7a: a spell that has left the stack is copied as it last existed there.
                let gone = self.core.objects.get(original.0).is_none();
                let last = self.core.lki.iter().rev().find(|(id, _)| id == original).and_then(|(_, l)| l.spell.clone());
                let (o, lki_data) = match (self.core.objects.get(original.0).cloned(), last) {
                    (Some(o), _) if !gone => (o, None),
                    (_, Some(b)) => (b.0, Some(b.1)),
                    _ => return Ok(None),
                };
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                let ts = self.timestamp();
                // 707.10: a copy of an activated or triggered ability is an ability too (113.1c), not a spell:
                // like the original, it has no card instance.
                let instance = if o.instance == crate::state::NO_INSTANCE {
                    crate::state::NO_INSTANCE
                } else {
                    self.core.next_instance += 1;
                    self.core.next_instance - 1
                };
                let id = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            instance,
                            controller: *controller,
                            owner: *controller,
                            timestamp: ts,
                            token: true,
                            emblem: false,
                            deathtouched: false,
                            face_down: false,
                            down_as: crate::state::FaceDown::Plain,
                            // 707.10g: a copy of a spell with its back face up has its back face up;
                            // 719.3c: a copy of a prototyped spell is prototyped.
                            transformed: o.transformed,
                            transformed_at: 0,
                            prototyped: o.prototyped,
                            // 702.103c: a copy of a bestowed Aura spell is bestowed.
                            bestowed: o.bestowed,
                            base_pt: None,
                            attached_player: None,
                            ..o
                        })
                        .ok_or(Limit::Objects)?,
                );
                let data = lki_data.or_else(|| self.stack_data(*original).cloned()).unwrap_or_default();
                self.core.stack.push(id);
                self.core.stack_data.push((
                    id,
                    StackData {
                        flashback: false,
                        under: None,
                        // 707.10: a copy isn't cast: no mana was spent on it.
                        spent: [0; 6],
                        spent_from: Vec::new(),
                        ..data
                    },
                ));
                *object = Some(id);
            }
            Event::BecameTarget { object, slot, target } => {
                let d = self.stack_data_mut(*object);
                let i = *slot as usize;
                if d.targets.len() <= i {
                    d.targets.resize(i + 1, None);
                }
                d.targets[i] = Some(*target);
            }
            // 118.9: what a part of the alternative cost was paid with, recorded on the spell.
            Event::Bound { object, slot, value } if *slot == tcg_ir::Bind::ALT.0 => {
                let d = self.stack_data_mut(*object);
                d.paid_with.extend(value.objects());
            }
            Event::Bound { object, slot, value } => {
                let d = self.stack_data_mut(*object);
                let i = *slot as usize;
                if d.env.len() <= i {
                    d.env.resize(i + 1, Value::None);
                }
                d.env[i] = value.clone();
            }
            Event::ChooseX { object, x } => self.stack_data_mut(*object).x = *x,
            Event::LoyaltyActivated { object } => self.core.loyalty_used.push(*object),
            Event::Flashback { object } => self.stack_data_mut(*object).flashback = true,
            Event::ModesChosen { source, ability, modes } => {
                let turn = self.core.turn_number;
                self.core.modes_chosen.push((*source, *ability, turn, *modes));
            }
            Event::PermissionUsed { source, rule } => {
                let turn = self.core.turn_number;
                self.core.permissions_used.retain(|x| x.2 == turn);
                self.core.permissions_used.push((*source, *rule, turn));
            }
            Event::CastVia { object, label } => self.stack_data_mut(*object).via = Some(label.clone()),
            Event::CastUnder { object, label } => self.stack_data_mut(*object).under = Some(label.clone()),
            // Read from the log (`Game::kicked`).
            Event::Kicked { .. } => {}
            Event::OptionalCost { object, label } => self.stack_data_mut(*object).optional.push(label.clone()),
            Event::WatchFailed { object } => self.stack_data_mut(*object).watch_failed = true,
            // "Only once each turn": the activation is remembered for the turn.
            Event::Activated { ability } => {
                if let Some(a) = self.stack_data(*ability).and_then(|d| d.ability) {
                    self.core.activated.push(a);
                }
            }
            Event::Cast { .. } | Event::RolledBack => {}
            _ => unreachable!("not an event of stack"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
