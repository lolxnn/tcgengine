//! The turn history (608.2i): what each event was about, as it happened.

use super::*;

/// The kind of an event, as `CardDb::looks_back` names the patterns that look back at it.
pub(crate) fn history_kind(e: &Event) -> &'static str {
    match e {
        Event::Move { .. } | Event::LeftGame { .. } => "Move",
        Event::Damage { .. } => "Damage",
        Event::Cast { .. } => "Cast",
        Event::AttackerDeclared { .. } => "AttackerDeclared",
        Event::BlockerDeclared { .. } => "BlockerDeclared",
        Event::Blocks { .. } => "Blocks",
        Event::AttackerBlocked { .. } => "AttackerBlocked",
        Event::AttackerUnblocked { .. } => "AttackerUnblocked",
        Event::Tap { .. } => "Tap",
        Event::Untap { .. } => "Untap",
        Event::BecameTarget { .. } => "BecomesTarget",
        Event::PutCounters { .. } => "PutCounters",
        Event::RemoveCounters { .. } => "RemoveCounters",
        Event::ControlChanged { .. } => "ControlChanged",
        Event::Plot { .. } => "Plotted",
        Event::TurnFace { .. } => "TurnedFaceUp",
        Event::Unlock { .. } => "DoorUnlocked",
        Event::KeywordAction { .. } => "KeywordAction",
        Event::Attach { .. } | Event::Unattach { .. } => "Unattached",
        _ => "",
    }
}
/// The objects an event is about, as its patterns name them.
pub(super) fn history_objects(e: &Event) -> Vec<ObjectId> {
    match e {
        Event::Move { object, from: Zone::Battlefield, new, .. } => core::iter::once(*object).chain(*new).collect(),
        Event::Move { new, .. } => new.iter().copied().collect(),
        Event::LeftGame { object, .. }
        | Event::Tap { object }
        | Event::Untap { object }
        | Event::PutCounters { object, .. }
        | Event::RemoveCounters { object, .. }
        | Event::ControlChanged { object, .. }
        | Event::Plot { object }
        | Event::TurnFace { object, .. }
        | Event::Unlock { object, .. } => alloc::vec![*object],
        Event::Damage { source, to: DamageTarget::Object(o), .. } => alloc::vec![*source, *o],
        Event::Damage { source, .. } => alloc::vec![*source],
        Event::Cast { spell } => alloc::vec![*spell],
        Event::AttackerDeclared { attacker, .. }
        | Event::AttackerBlocked { attacker }
        | Event::AttackerUnblocked { attacker } => alloc::vec![*attacker],
        Event::BlockerDeclared { blocker, attacker } => alloc::vec![*blocker, *attacker],
        Event::Blocks { blocker } => alloc::vec![*blocker],
        Event::BecameTarget { object, target: crate::protocol::TargetChoice::Object(o), .. } => {
            alloc::vec![*object, *o]
        }
        Event::KeywordAction { object: Some(o), .. } => alloc::vec![*o],
        Event::Unattach { object, from } | Event::Attach { object, from: Some(from), .. } => {
            alloc::vec![*object, *from]
        }
        _ => Vec::new(),
    }
}
impl Game {
    /// 608.2i: remember the objects of this batch's events as they are now (those that left the
    /// battlefield, as they last existed there), for cards that look back at such events.
    pub(crate) fn remember_history(&mut self, from: usize, batch: crate::ids::BatchId, before: &Before) {
        if self.db.looks_back().is_empty() {
            return;
        }
        let events: Vec<(u64, Event)> = self.state.log()[from..]
            .iter()
            .filter(|e| e.env.batch == batch && self.db.looks_back().contains(history_kind(&e.env.event)))
            .map(|e| (e.env.id.0, e.env.event.clone()))
            .collect();
        for (id, e) in events {
            let mut out = Vec::new();
            let mut objects = history_objects(&e);
            // 122.6: counters an object enters with are put on the permanent it became in this batch.
            if let Event::PutCounters { object, .. } = &e
                && self.state.object(*object).is_none()
            {
                objects.extend(self.state.follow(*object, Why::SameBatch(Batch::Id(batch))));
            }
            for o in objects {
                let l = self.state.lki(o);
                let chars = before.projection.chars.get(&o).cloned().filter(|_| self.state.object(o).is_none());
                let chars = chars.or_else(|| self.chars(o)).or_else(|| l.map(|l| l.chars.clone()));
                let (owner, token) = match (self.state.object(o), l) {
                    (Some(x), _) => (x.owner, x.token),
                    (None, Some(l)) => (l.owner, l.token),
                    _ => continue,
                };
                if let Some(chars) = chars {
                    out.push(crate::state::Witness { id: o, chars, owner, token });
                }
            }
            if !out.is_empty() {
                self.state.witness(id, out);
            }
        }
    }
}
