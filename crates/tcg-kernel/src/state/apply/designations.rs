//! Applying events: Designations and records: plotted, foretold, encoded, linked, remembered, the monarch.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_designations(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::Link { source, object, auto } => self.core.links.push((*source, *object, *auto)),
            // 702.99b: the card exiled by the move it accompanies (or already in exile).
            Event::Encode { card, on } => {
                let id = if self.core.objects.get(card.0).is_some() {
                    *card
                } else {
                    self.follow(*card, same_batch).unwrap_or(*card)
                };
                let zone = |o: ObjectId| self.core.objects.get(o.0).map(|x| x.zone);
                if zone(id) == Some(Zone::Exile) && zone(*on) == Some(Zone::Battlefield) {
                    self.core.encoded.retain(|(c, _)| *c != id);
                    self.core.encoded.push((id, *on));
                }
            }
            Event::Plot { object } => {
                let turn = self.turn_number();
                if self.object(*object).is_some_and(|o| o.zone == Zone::Exile)
                    && !self.core.plotted.iter().any(|(x, _)| x == object)
                {
                    self.core.plotted.push((*object, turn));
                }
            }
            Event::Warp { object } => {
                let turn = self.turn_number();
                if self.object(*object).is_some_and(|o| o.zone == Zone::Exile) {
                    self.core.warped.push((*object, turn));
                }
            }
            Event::Foretell { object } => {
                let turn = self.turn_number();
                if self.object(*object).is_some_and(|o| o.zone == Zone::Exile)
                    && !self.core.foretold.iter().any(|(x, _)| x == object)
                {
                    self.core.foretold.push((*object, turn));
                }
            }
            Event::Designate { object, name, value } => {
                let there = self.core.objects.get(object.0).is_some();
                let d = &mut self.core.designations;
                d.retain(|(o, n, _)| !(o == object && n == name));
                if there && let Some(v) = value {
                    d.push((*object, name.clone(), *v));
                    d.sort();
                }
            }
            Event::Saddle { object, by } => {
                if !self.core.saddled.contains(object) {
                    self.core.saddled.push(*object);
                }
                for c in by {
                    if !self.core.saddlers.contains(&(*object, *c)) {
                        self.core.saddlers.push((*object, *c));
                    }
                }
            }
            Event::CommanderStays { object } => self.core.commander_stays.push(*object),
            Event::CityBlessing { player } => {
                if !self.core.blessed.contains(player) {
                    self.core.blessed.push(*player);
                }
            }
            Event::BecameMonarch { player } => self.core.monarch = Some(*player),
            Event::DayNight { to, .. } => self.core.day_night = Some(*to),
            Event::WillBeCrafted { object, materials } => {
                self.core.crafting.retain(|(x, _)| x != object);
                self.core.crafting.push((*object, materials.clone()));
            }
            Event::Remember { object, value } => {
                self.core.memory.retain(|(o, _)| o != object);
                self.core.memory.push((*object, value.clone()));
            }
            // 701.38a: a vote is made known; the vote's record is the program's.
            Event::Voted { .. } => {}
            _ => unreachable!("not an event of designations"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
