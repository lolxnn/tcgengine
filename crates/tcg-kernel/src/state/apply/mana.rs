//! Applying events: Mana: adding, spending, emptying pools.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_mana(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::AddMana { player, color, amount, source, only, until } => {
                let mana = &mut self.core.players[player.0 as usize].mana;
                if mana.len() as i64 + i64::from(*amount) > max {
                    return Err(Limit::Magnitude);
                }
                let unit =
                    crate::state::ManaUnit { color: *color, source: source.clone(), only: only.clone(), until: *until };
                mana.extend(core::iter::repeat_n(unit, *amount as usize));
            }
            Event::SpendMana { player, unit } => {
                self.core.players[player.0 as usize].mana.remove(*unit as usize);
            }
            Event::PoolEmptied { player, kept } => {
                let p = &mut self.core.players[player.0 as usize];
                let mut i = 0;
                p.mana.retain(|_| {
                    i += 1;
                    kept.contains(&(i - 1))
                });
            }
            Event::ManaSpentOn { object, color, source } => {
                let d = self.stack_data_mut(*object);
                d.spent[usize::from(*color).min(5)] = d.spent[usize::from(*color).min(5)].saturating_add(1);
                if let Some(s) = source {
                    d.spent_from.push((*color, s.clone()));
                }
            }
            Event::ManaActivated { source, ability } => self.core.activated.push((*source, *ability)),
            _ => unreachable!("not an event of mana"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
