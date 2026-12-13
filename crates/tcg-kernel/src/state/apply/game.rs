//! Applying events: The game: its start and end, random results, records with no state.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_game(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            // 103.1: the engine's agreed method is random.
            Event::ChooserDetermined { player } => {
                *player = PlayerId(self.core.rng.below(u64::from(self.players())) as u8)
            }
            Event::StartingPlayer { player } => {
                self.core.starting = Some(*player);
                self.core.active = *player;
            }
            Event::RandomPlayer { among, chosen } => {
                if !among.is_empty() {
                    *chosen = Some(among[self.core.rng.below(among.len() as u64) as usize]);
                }
            }
            Event::CoinFlip { won, .. } => *won = Some(self.core.rng.below(2) == 0),
            Event::DieRoll { sides, result, .. } => {
                *result = (*sides > 0).then(|| 1 + self.core.rng.below(u64::from(*sides)) as u32);
            }
            // Read from the log (its triggers).
            Event::KeywordAction { .. } | Event::ExcessDamage { .. } => {}
            Event::LoseGame { player, reason } => {
                let p = &mut self.core.players[player.0 as usize];
                p.lost = Some(*reason);
            }
            Event::GameOver { outcome } => self.core.outcome = Some(*outcome),
            Event::PlayerLeft { player } => {
                self.core.players[player.0 as usize].left = true;
                // 726.4: a successor, if any, becomes the monarch in the same batch, after this.
                if self.core.monarch == Some(*player) {
                    self.core.monarch = None;
                }
            }
            _ => unreachable!("not an event of game"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
