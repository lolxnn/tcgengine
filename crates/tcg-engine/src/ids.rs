//! Identifiers.

use tcg_ir::{Canon, Sink};

/// A generational object handle (§4.1). Never reused: the generation is bumped on slot reuse,
/// so stale references (400.7) are detected in O(1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ObjectId {
    pub slot: u32,
    pub generation: u32,
}

impl ObjectId {
    /// Placeholder used in redacted events.
    pub const HIDDEN: ObjectId = ObjectId { slot: u32::MAX, generation: u32::MAX };
}

impl Canon for ObjectId {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u32(self.slot);
        s.u32(self.generation);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PlayerId(pub u8);

impl PlayerId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

/// A set of players. Bounded at 64 players (setup rejects more).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PlayerSet(pub u64);

impl PlayerSet {
    pub const NONE: PlayerSet = PlayerSet(0);
    pub const ALL: PlayerSet = PlayerSet(u64::MAX);
    pub fn only(p: PlayerId) -> PlayerSet {
        PlayerSet(1 << p.0)
    }
    pub fn with(self, p: PlayerId) -> PlayerSet {
        PlayerSet(self.0 | 1 << p.0)
    }
    pub fn contains(self, p: PlayerId) -> bool {
        self.0 & (1 << p.0) != 0
    }
    pub fn iter(self) -> impl Iterator<Item = PlayerId> {
        (0..64u8).filter(move |&i| self.0 & (1 << i) != 0).map(PlayerId)
    }
}

/// A physical card (u32::MAX = none).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CardInstanceId(pub u32);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DecisionId(pub u32);

/// Either an object or a player (targets, damage recipients).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TargetRef {
    Player(PlayerId),
    Object(ObjectId),
}

impl Canon for TargetRef {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            TargetRef::Player(p) => {
                s.u8(0);
                s.u8(p.0)
            }
            TargetRef::Object(o) => {
                s.u8(1);
                o.canon(s)
            }
        }
    }
}
