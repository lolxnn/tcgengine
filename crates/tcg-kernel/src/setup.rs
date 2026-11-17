//! Game setup and limits (v0.5 §5.12).

use alloc::vec::Vec;

use tcg_base::{Canon, Sink};

use crate::db::CardId;

/// A declared bound on the game. Reaching one ends the game in a draw.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Limit {
    Objects,
    Magnitude,
    BatchesPerTurn,
    Turns,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Limits {
    pub max_objects: u32,
    /// Absolute value of any game integer (life, damage, P/T).
    pub max_magnitude: i64,
    pub max_batches_per_turn: u32,
    pub max_turns: u32,
}

impl Default for Limits {
    /// v0.5 §5.12 starting defaults.
    fn default() -> Self {
        Limits { max_objects: 65_536, max_magnitude: (1 << 31) - 1, max_batches_per_turn: 100_000, max_turns: 1_000 }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlayerSetup {
    /// The deck, in the order given (it is shuffled at 103.3).
    pub deck: Vec<CardId>,
    /// Scenario setup: permanents this player controls on the battlefield before the game
    /// starts. Empty in a normal game.
    pub battlefield: Vec<CardId>,
    /// Scenario setup: cards in hand before the opening hand is drawn. Empty in a normal game.
    pub hand: Vec<CardId>,
    /// Scenario setup: cards in the graveyard. Empty in a normal game.
    pub graveyard: Vec<CardId>,
}

impl PlayerSetup {
    /// A normal game: just a deck.
    pub fn deck(deck: Vec<CardId>) -> PlayerSetup {
        PlayerSetup { deck, battlefield: Vec::new(), hand: Vec::new(), graveyard: Vec::new() }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Setup {
    pub players: Vec<PlayerSetup>,
    pub seed: u64,
    pub limits: Limits,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SetupError {
    /// Fewer than two or more than 64 players.
    PlayerCount,
    UnknownCard(CardId),
    /// The card uses rules the engine doesn't implement (capability gate, SPEC §10.6).
    Unsupported(CardId),
    /// A scenario permanent that isn't a permanent card.
    NotAPermanent(CardId),
    TooManyObjects,
}

impl Canon for Setup {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.len(self.players.len());
        for p in &self.players {
            p.deck.canon(s);
            p.battlefield.canon(s);
            p.hand.canon(s);
            p.graveyard.canon(s);
        }
        s.u64(self.seed);
        s.u32(self.limits.max_objects);
        s.i64(self.limits.max_magnitude);
        s.u32(self.limits.max_batches_per_turn);
        s.u32(self.limits.max_turns);
    }
}
