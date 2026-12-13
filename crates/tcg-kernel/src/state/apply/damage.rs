//! Applying events: Damage and life.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_damage(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::Damage { source, to, amount, combat, deathtouch, wither, infect, .. } => {
                // 903.10a: combat damage a commander deals to a player, kept per physical card.
                if let DamageTarget::Player(p) = to
                    && *combat
                    && *amount > 0
                    && let Some(i) = self.core.objects.get(source.0).map(|o| o.instance)
                    && self.core.commanders.iter().any(|(x, _)| *x == i)
                {
                    match self.core.commander_damage.iter_mut().find(|(x, q, _)| *x == i && q == p) {
                        Some((_, _, n)) => *n = n.saturating_add(*amount),
                        None => self.core.commander_damage.push((i, *p, *amount)),
                    }
                }
                if let DamageTarget::Object(o) = to
                    && *amount > 0
                {
                    self.core.damage_history.push((*source, *o));
                }
                // 120.3e; damage to a player causes its result event, proposed in the same batch.
                if let DamageTarget::Player(p) = to
                    && !self.core.damaged_players.contains(p)
                {
                    self.core.damaged_players.push(*p);
                }
                if let DamageTarget::Object(o) = to
                    && let Some(obj) = self.core.objects.get_mut(o.0)
                {
                    // 120.3d, 702.90c: from a source with wither or infect it isn't marked (its
                    // result is -1/-1 counters, a result event).
                    if !(*wither || *infect) {
                        obj.damage = obj.damage.saturating_add(*amount);
                    }
                    obj.deathtouched |= *deathtouch && *amount > 0;
                    if i64::from(obj.damage) > max {
                        return Err(Limit::Magnitude);
                    }
                }
            }
            Event::LifeLoss { player, amount } => {
                let p = &mut self.core.players[player.0 as usize];
                p.life -= i64::from(*amount);
                if p.life.abs() > max {
                    return Err(Limit::Magnitude);
                }
            }
            Event::LifeGain { player, amount } => {
                let p = &mut self.core.players[player.0 as usize];
                p.life += i64::from(*amount);
                if p.life.abs() > max {
                    return Err(Limit::Magnitude);
                }
            }
            Event::DamageRemoved { object } => {
                let o = self.object_mut(*object);
                o.damage = 0;
                o.deathtouched = false;
            }
            _ => unreachable!("not an event of damage"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
