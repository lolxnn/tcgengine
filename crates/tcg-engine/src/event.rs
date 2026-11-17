//! Events, static write sets (§5.2) and the visibility-tagged event log (§4.3, P8).

use alloc::collections::VecDeque;
use tcg_ir::{Canon, CardId, EventKind, FieldSet, ManaType, Sink};

use crate::ids::{ObjectId, PlayerId, PlayerSet, TargetRef};

/// All CR zones (400.1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(u8)]
pub enum ZoneKind {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command,
}

impl ZoneKind {
    /// Public zones (400.2).
    pub fn is_public(self) -> bool {
        !matches!(self, ZoneKind::Library | ZoneKind::Hand)
    }
}

/// Steps of a turn (500.1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(u8)]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    Main1,
    BeginCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndCombat,
    Main2,
    End,
    Cleanup,
}

impl Step {
    pub const TURN: [Step; 12] = [
        Step::Untap,
        Step::Upkeep,
        Step::Draw,
        Step::Main1,
        Step::BeginCombat,
        Step::DeclareAttackers,
        Step::DeclareBlockers,
        Step::CombatDamage,
        Step::EndCombat,
        Step::Main2,
        Step::End,
        Step::Cleanup,
    ];
    pub fn is_main(self) -> bool {
        matches!(self, Step::Main1 | Step::Main2)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(u8)]
pub enum MoveCause {
    Cast,
    PlayLand,
    Resolve,
    Countered,
    /// The spell didn't resolve because all its targets were illegal (608.2b).
    Fizzled,
    Destroyed,
    StateBased,
    Sacrificed,
    Bounced,
    Exiled,
    Milled,
    Discard,
    Mulligan,
    BottomOfLibrary,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[repr(u8)]
pub enum LossReason {
    /// 704.5a
    Life,
    /// 704.5b
    EmptyLibrary,
    /// 104.3a
    Conceded,
}

/// An applied event. Compact (≤ 32 B) and `#[non_exhaustive]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[non_exhaustive]
pub enum Event {
    GameStarted,
    StartingPlayerChosen {
        player: PlayerId,
    },
    Shuffled {
        player: PlayerId,
    },
    Mulliganed {
        player: PlayerId,
        count: u32,
    },
    ZoneChanged {
        old: ObjectId,
        new: ObjectId,
        from: ZoneKind,
        to: ZoneKind,
        cause: MoveCause,
    },
    Drew {
        player: PlayerId,
        old: ObjectId,
        new: ObjectId,
    },
    DrewFromEmpty {
        player: PlayerId,
    },
    LifeChanged {
        player: PlayerId,
        delta: i32,
    },
    DamageDealt {
        source: ObjectId,
        to: TargetRef,
        amount: u32,
        combat: bool,
    },
    DamageRemoved {
        obj: ObjectId,
    },
    Tapped {
        obj: ObjectId,
    },
    Untapped {
        obj: ObjectId,
    },
    ManaAdded {
        player: PlayerId,
        mana: ManaType,
        source: ObjectId,
        /// The source's card, so hosts can name it after it's gone.
        card: CardId,
    },
    ManaSpent {
        player: PlayerId,
        unit: u32,
        on: ObjectId,
    },
    ManaEmptied {
        player: PlayerId,
    },
    LandPlayed {
        player: PlayerId,
        land: ObjectId,
    },
    SpellCast {
        player: PlayerId,
        spell: ObjectId,
    },
    TargetChosen {
        spell: ObjectId,
        slot: u16,
        target: TargetRef,
    },
    TurnBegan {
        player: PlayerId,
        turn: u32,
    },
    StepBegan {
        step: Step,
    },
    AttackerDeclared {
        attacker: ObjectId,
        defender: PlayerId,
    },
    BlockerDeclared {
        blocker: ObjectId,
        attacker: ObjectId,
    },
    CombatEnded,
    PlayerLost {
        player: PlayerId,
        reason: LossReason,
    },
    GameEnded {
        winner: Option<PlayerId>,
    },
    PriorityPassed {
        player: PlayerId,
    },
    /// A triggered ability was put on the stack (603.3).
    AbilityTriggered {
        ability: ObjectId,
        source: ObjectId,
        card: CardId,
    },
    /// An ability left the stack (resolved, or removed because its targets were illegal).
    AbilityRemoved {
        ability: ObjectId,
    },
    /// A continuous effect began (611.2), affecting `affected`.
    EffectCreated {
        source: ObjectId,
        affected: ObjectId,
    },
    /// "Until end of turn" effects ended (514.2).
    EffectsEnded,
    /// Damage was prevented by a prevention effect (615).
    DamagePrevented {
        source: ObjectId,
        to: TargetRef,
        amount: u32,
    },
    /// 602.2i: an ability became activated.
    AbilityActivated {
        player: PlayerId,
        ability: ObjectId,
        source: ObjectId,
        card: CardId,
    },
    /// 701.19: a regeneration shield replaced destruction.
    Regenerated {
        obj: ObjectId,
    },
    /// A token ceased to exist (704.5d).
    Ceased {
        obj: ObjectId,
    },
    /// 111.1: a token was created on the battlefield.
    TokenCreated {
        obj: ObjectId,
        controller: PlayerId,
    },
}

const _: () = assert!(core::mem::size_of::<Event>() <= 32);

impl Event {
    pub fn kind(&self) -> EventKind {
        use EventKind as K;
        match self {
            Event::GameStarted => K::GameStarted,
            Event::StartingPlayerChosen { .. } => K::StartingPlayerChosen,
            Event::Shuffled { .. } => K::Shuffled,
            Event::Mulliganed { .. } => K::Mulliganed,
            Event::ZoneChanged { .. } => K::ZoneChanged,
            Event::Drew { .. } => K::Drew,
            Event::DrewFromEmpty { .. } => K::DrewFromEmpty,
            Event::LifeChanged { .. } => K::LifeChanged,
            Event::DamageDealt { .. } => K::DamageDealt,
            Event::DamageRemoved { .. } => K::DamageRemoved,
            Event::Tapped { .. } => K::Tapped,
            Event::Untapped { .. } => K::Untapped,
            Event::ManaAdded { .. } => K::ManaAdded,
            Event::ManaSpent { .. } => K::ManaSpent,
            Event::ManaEmptied { .. } => K::ManaEmptied,
            Event::LandPlayed { .. } => K::LandPlayed,
            Event::SpellCast { .. } => K::SpellCast,
            Event::TargetChosen { .. } => K::TargetChosen,
            Event::TurnBegan { .. } => K::TurnBegan,
            Event::StepBegan { .. } => K::StepBegan,
            Event::AttackerDeclared { .. } => K::AttackerDeclared,
            Event::BlockerDeclared { .. } => K::BlockerDeclared,
            Event::CombatEnded => K::CombatEnded,
            Event::PlayerLost { .. } => K::PlayerLost,
            Event::GameEnded { .. } => K::GameEnded,
            Event::PriorityPassed { .. } => K::PriorityPassed,
            Event::AbilityTriggered { .. } => K::AbilityTriggered,
            Event::AbilityRemoved { .. } => K::AbilityRemoved,
            Event::EffectCreated { .. } => K::EffectCreated,
            Event::EffectsEnded => K::EffectsEnded,
            Event::DamagePrevented { .. } => K::DamagePrevented,
            Event::AbilityActivated { .. } => K::AbilityActivated,
            Event::Regenerated { .. } => K::Regenerated,
            Event::Ceased { .. } => K::Ceased,
            Event::TokenCreated { .. } => K::TokenCreated,
        }
    }
}

/// Static write set per event kind (§5.2).
pub fn write_set(k: EventKind) -> FieldSet {
    use EventKind as K;
    match k {
        K::GameStarted | K::GameEnded => FieldSet::PLAYERS | FieldSet::TURN,
        K::StartingPlayerChosen | K::TurnBegan | K::StepBegan => FieldSet::TURN,
        K::Shuffled | K::Mulliganed => FieldSet::ZONES,
        K::ZoneChanged | K::Drew => FieldSet::ZONES | FieldSet::STACK | FieldSet::CONTROL | FieldSet::COMBAT,
        K::DrewFromEmpty | K::PlayerLost => FieldSet::PLAYERS,
        K::LifeChanged => FieldSet::LIFE,
        K::DamageDealt => FieldSet::DAMAGE | FieldSet::LIFE,
        K::DamageRemoved => FieldSet::DAMAGE,
        K::Tapped | K::Untapped => FieldSet::TAPPED,
        K::ManaAdded | K::ManaSpent | K::ManaEmptied => FieldSet::MANA,
        K::LandPlayed => FieldSet::TURN,
        K::SpellCast | K::TargetChosen => FieldSet::STACK,
        K::AttackerDeclared | K::BlockerDeclared | K::CombatEnded => FieldSet::COMBAT,
        K::PriorityPassed | K::DamagePrevented => FieldSet::EMPTY,
        K::AbilityTriggered | K::AbilityRemoved | K::AbilityActivated => FieldSet::STACK | FieldSet::ZONES,
        K::Regenerated => FieldSet::DAMAGE | FieldSet::TAPPED | FieldSet::COMBAT,
        K::Ceased | K::TokenCreated => FieldSet::ZONES,
        K::EffectCreated | K::EffectsEnded => FieldSet::PT | FieldSet::ABILITIES,
    }
}

/// Who may see an event as-is. Others see `redacted`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Visibility {
    Public,
    Private { to: PlayerSet, redacted: Event },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LogEntry {
    pub event: Event,
    pub vis: Visibility,
}

/// Who is looking (P8).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Audience {
    Player(PlayerId),
    Spectator,
    Omniscient,
}

impl LogEntry {
    pub fn view(&self, a: Audience) -> Event {
        match (self.vis, a) {
            (Visibility::Public, _) | (_, Audience::Omniscient) => self.event,
            (Visibility::Private { to, .. }, Audience::Player(p)) if to.contains(p) => self.event,
            (Visibility::Private { redacted, .. }, _) => redacted,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Retention {
    Full,
    Window(u32),
    None,
}

/// Absolute position in the event stream.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct EventCursor(pub u64);

/// The event log. Not part of the hashed state: it is derived from the replay.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct EventLog {
    pub entries: VecDeque<LogEntry>,
    /// Sequence number of `entries[0]`.
    pub base: u64,
    pub retention: Retention,
}

impl EventLog {
    pub fn new() -> EventLog {
        EventLog { entries: VecDeque::new(), base: 0, retention: Retention::Full }
    }
    pub fn end(&self) -> u64 {
        self.base + self.entries.len() as u64
    }
    pub fn push(&mut self, e: LogEntry) {
        match self.retention {
            Retention::None => self.base += 1,
            Retention::Full => self.entries.push_back(e),
            Retention::Window(n) => {
                self.entries.push_back(e);
                while self.entries.len() > n as usize {
                    self.entries.pop_front();
                    self.base += 1;
                }
            }
        }
    }
    /// Remove events back to absolute position `end` (journal rollback). Entries that retention
    /// already dropped stay dropped; the sequence numbering is restored either way.
    pub fn truncate_to(&mut self, end: u64) {
        while self.end() > end {
            if self.entries.pop_back().is_none() {
                self.base = end;
                break;
            }
        }
        if self.base > end {
            self.base = end;
        }
    }
}

/// Redacted views of the log for one audience.
pub struct Events<'a> {
    pub(crate) log: &'a EventLog,
    pub(crate) next: u64,
    pub(crate) audience: Audience,
}

impl Iterator for Events<'_> {
    type Item = (EventCursor, Event);
    fn next(&mut self) -> Option<Self::Item> {
        if self.next < self.log.base {
            self.next = self.log.base;
        }
        let idx = (self.next - self.log.base) as usize;
        let e = self.log.entries.get(idx)?;
        let c = EventCursor(self.next);
        self.next += 1;
        Some((c, e.view(self.audience)))
    }
}

impl Canon for ZoneKind {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(*self as u8)
    }
}
impl Canon for Step {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(*self as u8)
    }
}
