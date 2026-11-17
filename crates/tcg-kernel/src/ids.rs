//! Identifiers. All encode with fixed widths (P4).

use tcg_base::{Canon, Id, Sink};

/// An object (109). A zone change makes a new object (400.7): ids are never reused.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct ObjectId(pub Id);

/// A player, by seat (index in turn order from the setup).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct PlayerId(pub u8);

/// Identifies one pending decision; responses must name it.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct DecisionId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct EventId(pub u64);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BatchId(pub u64);

/// A set of players as a bitset (up to 64 seats).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PlayerSet(pub u64);

impl PlayerSet {
    pub const EMPTY: PlayerSet = PlayerSet(0);

    pub fn only(p: PlayerId) -> PlayerSet {
        PlayerSet(1 << p.0)
    }
    pub fn all(n: u8) -> PlayerSet {
        if n >= 64 { PlayerSet(u64::MAX) } else { PlayerSet((1u64 << n) - 1) }
    }
    pub fn with(self, p: PlayerId) -> PlayerSet {
        PlayerSet(self.0 | 1 << p.0)
    }
    pub fn contains(self, p: PlayerId) -> bool {
        self.0 & (1 << p.0) != 0
    }
}

impl Canon for ObjectId {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.0.canon(s);
    }
}
impl Canon for PlayerId {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(self.0);
    }
}
impl Canon for PlayerSet {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u64(self.0);
    }
}
