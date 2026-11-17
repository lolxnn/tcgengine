//! Shared vocabulary for static read/write analysis (§5.2) and listener indices (§5.5).

use crate::hash::{Canon, Sink};

/// A coarse partition of the game state. A `FieldSet` is a `u32` bitmask.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FieldSet(pub u32);

impl FieldSet {
    pub const EMPTY: FieldSet = FieldSet(0);
    pub const ZONES: FieldSet = FieldSet(1 << 0);
    pub const CONTROL: FieldSet = FieldSet(1 << 1);
    pub const TYPES: FieldSet = FieldSet(1 << 2);
    pub const PT: FieldSet = FieldSet(1 << 3);
    pub const COUNTERS: FieldSet = FieldSet(1 << 4);
    pub const DAMAGE: FieldSet = FieldSet(1 << 5);
    pub const LIFE: FieldSet = FieldSet(1 << 6);
    pub const TAPPED: FieldSet = FieldSet(1 << 7);
    pub const STACK: FieldSet = FieldSet(1 << 8);
    pub const TURN: FieldSet = FieldSet(1 << 9);
    pub const MANA: FieldSet = FieldSet(1 << 10);
    pub const PLAYERS: FieldSet = FieldSet(1 << 11);
    pub const COMBAT: FieldSet = FieldSet(1 << 12);
    pub const ABILITIES: FieldSet = FieldSet(1 << 13);
    pub const ALL: FieldSet = FieldSet((1 << 14) - 1);

    pub const fn union(self, o: FieldSet) -> FieldSet {
        FieldSet(self.0 | o.0)
    }
    pub const fn intersects(self, o: FieldSet) -> bool {
        self.0 & o.0 != 0
    }
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl core::ops::BitOr for FieldSet {
    type Output = FieldSet;
    fn bitor(self, o: FieldSet) -> FieldSet {
        self.union(o)
    }
}

impl core::ops::BitOrAssign for FieldSet {
    fn bitor_assign(&mut self, o: FieldSet) {
        self.0 |= o.0
    }
}

impl Canon for FieldSet {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u32(self.0)
    }
}

macro_rules! event_kinds {
    ($($name:ident),* $(,)?) => {
        /// Every kind of event the kernel can apply.
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
        #[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
        #[repr(u8)]
        pub enum EventKind { $($name),* }

        impl EventKind {
            pub const ALL: &'static [EventKind] = &[$(EventKind::$name),*];
            pub const COUNT: usize = Self::ALL.len();
        }
    };
}

event_kinds! {
    GameStarted,
    StartingPlayerChosen,
    Shuffled,
    Mulliganed,
    ZoneChanged,
    Drew,
    DrewFromEmpty,
    LifeChanged,
    DamageDealt,
    DamageRemoved,
    Tapped,
    Untapped,
    ManaAdded,
    ManaSpent,
    ManaEmptied,
    LandPlayed,
    SpellCast,
    TurnBegan,
    StepBegan,
    AttackerDeclared,
    BlockerDeclared,
    CombatEnded,
    PlayerLost,
    GameEnded,
    PriorityPassed,
    TargetChosen,
    AbilityTriggered,
    AbilityRemoved,
    EffectCreated,
    EffectsEnded,
    DamagePrevented,
    AbilityActivated,
    Regenerated,
    Ceased,
    TokenCreated,
}

impl Canon for EventKind {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(*self as u8)
    }
}

/// A set of event kinds, as a bitmask indexed by `EventKind as u8`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EventKindSet(pub u64);

impl EventKindSet {
    pub const EMPTY: EventKindSet = EventKindSet(0);
    pub fn with(self, k: EventKind) -> EventKindSet {
        EventKindSet(self.0 | 1 << (k as u8))
    }
    pub fn contains(self, k: EventKind) -> bool {
        self.0 & (1 << (k as u8)) != 0
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl Canon for EventKindSet {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u64(self.0)
    }
}

const _: () = assert!(EventKind::COUNT <= 64);
