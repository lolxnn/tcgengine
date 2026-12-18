//! Game setup and limits (arch: engine.api.setup, engine.api.limits).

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
    /// arch: engine.api.limits starting defaults.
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
    /// Scenario setup: cards in exile. Empty in a normal game.
    pub exile: Vec<CardId>,
    /// 903.3, 702.124: with the Commander variant, this player's commander (or two, partners),
    /// besides the deck; they begin the game in the command zone (903.6).
    pub commanders: Vec<CardId>,
}

impl PlayerSetup {
    /// A normal game: just a deck.
    pub fn deck(deck: Vec<CardId>) -> PlayerSetup {
        PlayerSetup {
            deck,
            battlefield: Vec::new(),
            hand: Vec::new(),
            graveyard: Vec::new(),
            exile: Vec::new(),
            commanders: Vec::new(),
        }
    }
}

/// 806.2b: which players the active player may attack. With two players every option means the
/// same thing: the nonactive player is the defending player (506.2).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum AttackOption {
    /// 802: every opponent is a defending player; each attacker chooses whom it attacks. The
    /// default multiplayer setup of Commander (903.2), Planechase (901.2) and Conspiracy (905.3).
    #[default]
    Multiple,
    /// 803.1a: only the opponent seated immediately to the left (the next player in turn order:
    /// the turn passes to the left, 807.4c).
    Left,
    /// 803.1b: only the opponent seated immediately to the right (the previous player in turn
    /// order).
    Right,
}

/// The multiplayer options the game is played with (800–811), fixed before play begins (806.2).
/// Options and variants not listed here aren't implemented: limited range of influence (801),
/// deploy creatures (804), shared team turns (805), and the team variants (807–811).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Options {
    pub attack: AttackOption,
    /// 903: the Commander variant (`None`: a normal game).
    pub commander: Option<CommanderOptions>,
    /// A rules scenario, not a game (translated card tests, `tcg xmage`): the libraries are the
    /// decks exactly as given (last card on top; no shuffle), and there are no opening hands or
    /// mulligans: each player starts with only the cards the scenario gives.
    pub scenario: bool,
}

/// 903: the Commander variant's settings (arch: variants.commander).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CommanderOptions {
    /// 903.7: each player's starting life total.
    pub starting_life: i64,
    /// 903.10a, 704.6c: the combat damage from one commander that makes a player lose (`None`:
    /// no such loss, Brawl 903.12h).
    pub commander_damage: Option<u32>,
    /// 903.5: check deck construction (100 cards, singleton, color identity) at setup. Off for
    /// scenarios with small decks.
    pub check_decks: bool,
}

impl Default for CommanderOptions {
    fn default() -> Self {
        CommanderOptions { starting_life: 40, commander_damage: Some(21), check_decks: true }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Setup {
    /// Any number of players from 2 to 64, seated in turn order.
    pub players: Vec<PlayerSetup>,
    pub seed: u64,
    pub limits: Limits,
    pub options: Options,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SetupError {
    /// Fewer than two or more than 64 players.
    PlayerCount,
    UnknownCard(CardId),
    /// The card uses rules the engine doesn't implement (capability gate, arch: engine.db.gate).
    Unsupported(CardId),
    /// A scenario permanent that isn't a permanent card.
    NotAPermanent(CardId),
    TooManyObjects,
    /// 903.3, 903.5: an illegal commander or Commander deck, or commanders without the variant.
    Commander(alloc::string::String),
}

/// Every field, in declaration order (arch: engine.state.encoding).
impl Canon for Setup {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.len(self.players.len());
        for p in &self.players {
            p.deck.canon(s);
            p.battlefield.canon(s);
            p.hand.canon(s);
            p.graveyard.canon(s);
            p.exile.canon(s);
            p.commanders.canon(s);
        }
        s.u64(self.seed);
        s.u32(self.limits.max_objects);
        s.i64(self.limits.max_magnitude);
        s.u32(self.limits.max_batches_per_turn);
        s.u32(self.limits.max_turns);
        s.u8(match self.options.attack {
            AttackOption::Multiple => 0,
            AttackOption::Left => 1,
            AttackOption::Right => 2,
        });
        match &self.options.commander {
            None => s.u8(0),
            Some(c) => {
                s.u8(1);
                s.i64(c.starting_life);
                c.commander_damage.canon(s);
                s.bool(c.check_decks);
            }
        }
        s.bool(self.options.scenario);
    }
}
