//! Applying events: Status and faces: tapped and untapped, face down and up, transforming, prepared, Rooms, Adventures, bestow, prototype.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_faces(&mut self, db: &CardDb, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::Tap { object } => self.object_mut(*object).tapped = true,
            Event::Untap { object } => self.object_mut(*object).tapped = false,
            // 406.3: face down, known only to `known`; 708.8-style: face up, known to everyone.
            Event::TurnFace { object, down, known, how } => {
                // The card itself, or what it became if it moved earlier in this batch (122.6-style).
                let id = if self.core.objects.get(object.0).is_some() {
                    Some(*object)
                } else {
                    self.follow(*object, same_batch)
                };
                let all = PlayerSet::all(self.players());
                if let Some(id) = id {
                    let o = self.object_mut(id);
                    // 708.2b: a face-down permanent can't be turned face down again.
                    if !(*down && o.face_down && o.zone == Zone::Battlefield) {
                        o.down_as = if *down { *how } else { crate::state::FaceDown::Plain };
                    }
                    // 613.7f: a permanent that turns face up or face down gets a new timestamp.
                    let turned = o.zone == Zone::Battlefield && o.face_down != *down;
                    o.face_down = *down;
                    // Face up in a hidden zone (a manifest that didn't happen, 701.40f): known to whom
                    // `known` says, as before it was turned face down.
                    o.known_to = if *down || !o.zone.is_public() { *known } else { all };
                    if turned {
                        let ts = self.timestamp();
                        self.object_mut(id).timestamp = ts;
                    }
                    // 406.3: exiled face down from a hidden zone: the move that brought it there, earlier
                    // in this batch, shows the card only to those who may know it.
                    if *down && self.object_mut(id).zone == Zone::Exile {
                        let batch = env.batch;
                        let (known, moved) = (*known, id);
                        if let Some(e) = self.log.iter_mut().rev().take_while(|e| e.env.batch == batch).find(
                            |e| matches!(&e.env.event, Event::Move { new: Some(n), from, .. } if *n == moved && !from.is_public()),
                        ) {
                            e.visibility = without_card(&e.env.event, known);
                        }
                    }
                }
            }
            // 701.27a, 701.27c, 613.7g: the other face up, the same object, a new timestamp.
            Event::Transform { object } => {
                let ts = self.timestamp();
                let o = self.object_mut(*object);
                o.transformed = !o.transformed;
                o.timestamp = ts;
                o.transformed_at = ts;
            }
            Event::Adventure { object } => self.stack_data_mut(*object).adventure = true,
            Event::Bestowed { object, on } => self.object_mut(*object).bestowed = *on,
            Event::Prototyped { object } => self.object_mut(*object).prototyped = true,
            // 723.3a: not twice; 723.3c: the copy in exile, its controller's (a copy of a card:
            // token-like, it ceases to exist once the permanent leaves or is unprepared).
            Event::Prepare { object, face, copy } => {
                let id = if self.core.objects.get(object.0).is_some() {
                    Some(*object)
                } else {
                    self.follow(*object, same_batch)
                };
                let Some(id) = id.filter(|i| !self.core.prepared.contains(i)) else { return Ok(None) };
                let Some(perm) = self.core.objects.get(id.0).cloned() else { return Ok(None) };
                if perm.zone != Zone::Battlefield {
                    return Ok(None);
                }
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                self.core.prepared.push(id);
                let ts = self.timestamp();
                let instance = self.core.next_instance;
                self.core.next_instance += 1;
                let all = PlayerSet::all(self.players());
                let c = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            card: *face,
                            instance,
                            owner: perm.controller,
                            controller: perm.controller,
                            zone: Zone::Exile,
                            tapped: false,
                            damage: 0,
                            timestamp: ts,
                            control_turn: self.core.turn_number,
                            attached: None,
                            counters: Vec::new(),
                            token: true,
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
                self.core.exile.push(c);
                self.core.prepare_copies.push((c, id));
                *copy = Some(c);
            }
            Event::Unprepare { object } => self.core.prepared.retain(|o| o != object),
            // (A companion of the move onto the battlefield names the spell it was: 709.5d.)
            Event::Unlock { object, half, .. } => {
                let id = if self.core.objects.get(object.0).is_some() {
                    *object
                } else {
                    self.follow(*object, same_batch).unwrap_or(*object)
                };
                let bit = 1u8 << *half;
                match self.core.unlocked.iter_mut().find(|(x, _)| *x == id) {
                    Some((_, b)) => *b |= bit,
                    None => self.core.unlocked.push((id, bit)),
                }
            }
            Event::Half { object, half } => self.stack_data_mut(*object).half = *half,
            // It shows its back face from now (the move onto the battlefield follows): 614.12.
            Event::WillEnterTransformed { object } => {
                self.core.enter_transformed.push(*object);
                let back = self.core.objects.get(object.0).is_some_and(|o| db.def(o.card).back.is_some());
                if back && let Some(o) = self.core.objects.get_mut(object.0) {
                    o.transformed = true;
                }
            }
            _ => unreachable!("not an event of faces"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
