//! Applying events: Control and attachment, pairing.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_control(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            // 724.1a: a later effect overwrites an earlier one that hasn't started.
            Event::ControlPlayer { player, controller } => {
                self.core.player_control.retain(|(p, _, t)| !(*p == *player && t.is_none()));
                self.core.player_control.push((*player, *controller, None));
            }
            // (A companion of an Aura's move names the object it was: 303.4f.)
            Event::Attach { object, to, .. } => {
                let id = if self.core.objects.get(object.0).is_some() {
                    *object
                } else {
                    self.follow(*object, same_batch).unwrap_or(*object)
                };
                // (Replaced, the move it accompanies may have ended elsewhere.)
                // 701.3c, 613.7e: to a different object, with a new timestamp.
                let ts = self.timestamp();
                if let Some(o) = self.core.objects.get_mut(id.0).filter(|o| o.zone == Zone::Battlefield)
                    && o.attached != Some(*to)
                {
                    o.attached = Some(*to);
                    o.attached_player = None;
                    o.timestamp = ts;
                }
            }
            // 303.4, 613.7e: attached to a player, with a new timestamp.
            Event::AttachPlayer { object, to } => {
                let ts = self.timestamp();
                let id = if self.core.objects.get(object.0).is_some() {
                    *object
                } else {
                    self.follow(*object, same_batch).unwrap_or(*object)
                };
                if let Some(o) = self.core.objects.get_mut(id.0).filter(|o| o.zone == Zone::Battlefield) {
                    o.attached_player = Some(*to);
                    o.attached = None;
                    o.timestamp = ts;
                }
            }
            Event::Unattach { object, .. } => {
                let o = self.object_mut(*object);
                o.attached = None;
                // 702.103f: a bestowed Aura that becomes unattached ceases to be bestowed.
                o.bestowed = false;
            }
            Event::Pair { a, b, controller } => self.core.pairs.push((*a, *b, *controller)),
            Event::Unpair { a } => self.core.pairs.retain(|(x, y, _)| x != a && y != a),
            Event::ControlChanged { object, .. } => {
                // 302.6: control since the most recent turn began starts over.
                let turn = self.core.turn_number;
                if let Some(o) = self.core.objects.get_mut(object.0) {
                    o.control_turn = turn;
                }
                // 701.54a: a Ring-bearer is one until another player gains control of it.
                self.core.designations.retain(|(o, n, _)| !(o == object && n == "ring-bearer"));
                // 506.4: its controller changed.
                self.remove_from_combat(*object);
            }
            _ => unreachable!("not an event of control"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
