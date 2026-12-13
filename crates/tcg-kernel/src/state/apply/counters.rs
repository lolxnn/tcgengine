//! Applying events: Counters on objects and players.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_counters(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::RemoveCounters { object, kind, amount } => {
                if let Some(o) = self.core.objects.get_mut(object.0) {
                    // 122.1: no more than are there: the event is what was removed (damage to a
                    // planeswalker, 120.3c; two sources' at once).
                    let mut removed = 0;
                    if let Some((_, n)) = o.counters.iter_mut().find(|(k, _)| k == kind) {
                        removed = (*n).min(*amount);
                        *n -= removed;
                    }
                    o.counters.retain(|(_, n)| *n > 0);
                    if let Event::RemoveCounters { amount, .. } = &mut env.event {
                        *amount = removed;
                    }
                }
            }
            // 122.1: counters on a player.
            Event::PutPlayerCounters { player, kind, amount, .. } => {
                let max = self.limits.max_magnitude as u32;
                let p = &mut self.core.players[player.0 as usize];
                match p.counters.iter_mut().find(|(k, _)| k == kind) {
                    Some((_, n)) => *n = n.saturating_add(*amount).min(max),
                    None => {
                        p.counters.push((kind.clone(), *amount));
                        p.counters.sort();
                    }
                }
            }
            // 122.1, 107.14: counters removed from a player; none left of a kind drops the kind.
            Event::RemovePlayerCounters { player, kind, amount } => {
                let p = &mut self.core.players[player.0 as usize];
                if let Some(i) = p.counters.iter().position(|(k, _)| k == kind) {
                    p.counters[i].1 = p.counters[i].1.saturating_sub(*amount);
                    if p.counters[i].1 == 0 {
                        p.counters.remove(i);
                    }
                }
            }
            // 122.6: counters put on an object entering in the same batch go on what it became.
            Event::PutCounters { object, kind, amount, .. } => {
                let id = if self.core.objects.get(object.0).is_some() {
                    Some(*object)
                } else {
                    self.follow(*object, same_batch)
                };
                if let Some(id) = id {
                    let max = self.limits.max_magnitude;
                    let o = self.object_mut(id);
                    match o.counters.iter_mut().find(|(k, _)| k == kind) {
                        Some((_, n)) => *n = n.saturating_add(*amount).min(max as u32),
                        None => {
                            o.counters.push((kind.clone(), *amount));
                            o.counters.sort();
                        }
                    }
                }
            }
            _ => unreachable!("not an event of counters"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
