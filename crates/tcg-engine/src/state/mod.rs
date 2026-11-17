//! Game state (§4.1). Fields are private to this module; the only writer is the `apply` submodule
//! (P6), and module privacy enforces it. Everyone else reads through accessors.

mod apply;
mod journal;
mod oracle;

pub(crate) use apply::Dest;

use alloc::vec::Vec;
use tcg_ir::{Canon, CardId, CardType, EventKind, ManaType, Sink};

use crate::chars::{Chars, ContinuousEffect, kw};
use crate::event::{EventLog, LossReason, Step, ZoneKind};
use crate::ids::{CardInstanceId, ObjectId, PlayerId, PlayerSet, TargetRef};
use crate::util::{Bitset, Pcg64};

pub(crate) const NONE: u32 = u32::MAX;
/// `Object::ability` for card objects (anything that isn't an ability on the stack).
pub(crate) const NOT_ABILITY: u16 = u16::MAX;
/// `Object::ability` flag for activated abilities (otherwise: index of a triggered ability).
pub(crate) const ACTIVATED: u16 = 0x4000;

pub(crate) mod status {
    pub const TAPPED: u8 = 1 << 0;
    /// Dealt damage by a source with deathtouch since SBAs were last checked (702.2b, 704.5h).
    pub const DEATHTOUCHED: u8 = 1 << 1;
}

/// Hot arena row (§4.1). Target ≤ 64 B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Object {
    /// Definition: card + face. (Tokens, abilities and copies get their own variants later.)
    pub def: CardId,
    pub face: u8,
    /// For a triggered ability on the stack: index into the card's triggered abilities.
    pub ability: u16,
    pub card: CardInstanceId,
    pub owner: PlayerId,
    /// Base controller (layer 2 may differ once control-changing effects exist).
    pub controller: PlayerId,
    pub zone: ZoneKind,
    pub status: u8,
    pub damage: u32,
    pub timestamp: u32,
    /// Global turn number in which the current controller gained control (302.6).
    pub control_since: u32,
    pub counters: u32,
    pub cold: u32,
    pub known_to: PlayerSet,
}

const _: () = assert!(core::mem::size_of::<Object>() <= 64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Slot {
    pub generation: u32,
    pub obj: Option<Object>,
}

/// Out-of-line data: what a stack object was cast with.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Cold {
    pub targets: Vec<Option<TargetRef>>,
    /// For an ability on the stack: its source (possibly no longer in play; then LKI applies).
    pub source: Option<ObjectId>,
}

/// A triggered ability waiting to be put on the stack (603.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct PendingTrigger {
    pub source: ObjectId,
    pub def: CardId,
    pub ability: u16,
    pub controller: PlayerId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct ManaUnit {
    pub kind: ManaType,
    pub source: ObjectId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct PlayerScalars {
    pub life: i32,
    pub land_drops: u32,
    pub lost: Option<LossReason>,
    /// 704.5b: attempted to draw from an empty library since the last SBA check.
    pub drew_from_empty: bool,
    /// Global turn number at which this player's most recent turn began (0 = never).
    pub last_turn_started: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct PlayerState {
    pub s: PlayerScalars,
    pub pool: Vec<ManaUnit>,
    /// Top of library is the end of the vector, so drawing is O(1).
    pub library: Vec<ObjectId>,
    pub hand: Vec<ObjectId>,
    pub graveyard: Vec<ObjectId>,
    pub command: Vec<ObjectId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Turn {
    pub number: u32,
    pub active: PlayerId,
    pub step: Step,
    /// TurnPlan (§4.5): remaining steps of the turn, next step last.
    pub plan: Vec<Step>,
    pub starting_player: Option<PlayerId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Combat {
    pub attackers: Vec<(ObjectId, PlayerId)>,
    /// (blocker, attacker)
    pub blocks: Vec<(ObjectId, ObjectId)>,
    /// Attackers that became blocked (509.1h); they stay blocked even if the blockers leave.
    pub blocked: Vec<ObjectId>,
    /// Set by a first combat damage step (702.4b): the creatures that had first or double strike
    /// as it began.
    pub first_strike: Option<Vec<ObjectId>>,
}

/// Last known information about an object that left its zone while referenced (§4.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Lki {
    pub id: ObjectId,
    pub refs: u32,
    pub chars: Chars,
    pub controller: PlayerId,
}

/// A registered trigger or replacement listener (§5.5). Never registered in the MVP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct ListenerRef {
    pub source: ObjectId,
    pub ability: u16,
    /// For triggers: 0 = enters, 1 = dies.
    pub when: u8,
}

/// A leaves-the-battlefield listener captured before its object left (603.10a look-back).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct LookBack {
    pub l: ListenerRef,
    pub def: CardId,
    pub controller: PlayerId,
}

/// Battlefield indices (§5.7): bitsets over arena slots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct BfIndex {
    /// `by_type[controller][card type]`
    pub by_type: Vec<[Bitset; 9]>,
    pub by_kw: [Bitset; kw::COUNT],
}

/// SBA candidates (§5.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct SbaCandidates {
    pub players: PlayerSet,
    pub objects: Vec<ObjectId>,
}

/// Mana sources a player could tap right now, grouped by producible-type mask (§5.6).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct ManaProfile {
    pub by_mask: Vec<u32>,
}

impl Default for ManaProfile {
    fn default() -> Self {
        ManaProfile { by_mask: alloc::vec![0; 64] }
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct State {
    slots: Vec<Slot>,
    free: Vec<u32>,
    cold: Vec<Option<Cold>>,
    cold_free: Vec<u32>,
    players: Vec<PlayerState>,
    battlefield: Vec<ObjectId>,
    stack: Vec<ObjectId>,
    exile: Vec<ObjectId>,
    turn: Turn,
    combat: Combat,
    timestamp: u32,
    rng: Pcg64,
    /// Reference counts per slot (targets etc.), used for on-demand LKI.
    refs: Vec<u32>,
    lki: Vec<Lki>,
    effects: Vec<ContinuousEffect>,
    triggers: Vec<PendingTrigger>,
    /// 701.19a: regeneration shields (object, count), until end of turn.
    regen: Vec<(ObjectId, u32)>,
    /// 701.19c: objects that can't be regenerated this turn.
    no_regen: Vec<ObjectId>,
    listeners: Vec<Vec<ListenerRef>>,
    replacements: Vec<Vec<ListenerRef>>,
    sba: SbaCandidates,
    /// Transient: leave-listeners of the object currently changing zones (empty between events).
    lookback: Vec<LookBack>,
    // ---- derived data (not hashed; restored by re-derivation) ----
    chars: Vec<Chars>,
    bf_pos: Vec<u32>,
    index: BfIndex,
    afford: Vec<ManaProfile>,
    afford_dirty: PlayerSet,
    // ---- outside the hashed state ----
    log: EventLog,
    journal: Option<journal::Journal>,
}

#[allow(dead_code)] // some accessors exist for oracles, views and upcoming features
impl State {
    pub fn new(num_players: u8, starting_life: i32, seed: u64) -> State {
        let player = PlayerState {
            s: PlayerScalars {
                life: starting_life,
                land_drops: 0,
                lost: None,
                drew_from_empty: false,
                last_turn_started: 0,
            },
            pool: Vec::new(),
            library: Vec::new(),
            hand: Vec::new(),
            graveyard: Vec::new(),
            command: Vec::new(),
        };
        let n = num_players as usize;
        State {
            slots: Vec::new(),
            free: Vec::new(),
            cold: Vec::new(),
            cold_free: Vec::new(),
            players: alloc::vec![player; n],
            battlefield: Vec::new(),
            stack: Vec::new(),
            exile: Vec::new(),
            turn: Turn { number: 0, active: PlayerId(0), step: Step::Untap, plan: Vec::new(), starting_player: None },
            combat: Combat::default(),
            timestamp: 0,
            rng: Pcg64::new(seed as u128, 0x7463_672d_656e_6769_6e65),
            refs: Vec::new(),
            lki: Vec::new(),
            effects: Vec::new(),
            triggers: Vec::new(),
            regen: Vec::new(),
            no_regen: Vec::new(),
            listeners: alloc::vec![Vec::new(); EventKind::COUNT],
            replacements: alloc::vec![Vec::new(); EventKind::COUNT],
            sba: SbaCandidates::default(),
            lookback: Vec::new(),
            chars: Vec::new(),
            bf_pos: Vec::new(),
            index: BfIndex { by_type: alloc::vec![Default::default(); n], by_kw: Default::default() },
            afford: alloc::vec![ManaProfile::default(); n],
            afford_dirty: PlayerSet::ALL,
            log: EventLog::new(),
            journal: None,
        }
    }

    // ---------------------------------------------------------------------------------------
    // Read accessors

    pub fn get(&self, id: ObjectId) -> Option<&Object> {
        let s = self.slots.get(id.slot as usize)?;
        if s.generation != id.generation {
            return None;
        }
        s.obj.as_ref()
    }
    pub fn is_live(&self, id: ObjectId) -> bool {
        self.get(id).is_some()
    }
    /// Derived characteristics (P5). O(1); never recomputed on read.
    pub fn chars(&self, id: ObjectId) -> Option<&Chars> {
        self.get(id)?;
        self.chars.get(id.slot as usize)
    }
    pub fn id_at(&self, slot: u32) -> Option<ObjectId> {
        let s = self.slots.get(slot as usize)?;
        s.obj.map(|_| ObjectId { slot, generation: s.generation })
    }
    pub fn num_slots(&self) -> u32 {
        self.slots.len() as u32
    }
    pub fn cold(&self, id: ObjectId) -> Option<&Cold> {
        let o = self.get(id)?;
        if o.cold == NONE {
            return None;
        }
        self.cold.get(o.cold as usize)?.as_ref()
    }
    pub fn num_players(&self) -> u8 {
        self.players.len() as u8
    }
    pub fn player(&self, p: PlayerId) -> &PlayerState {
        &self.players[p.index()]
    }
    pub fn players(&self) -> impl Iterator<Item = PlayerId> + '_ {
        (0..self.players.len() as u8).map(PlayerId)
    }
    pub fn players_in_game(&self) -> impl Iterator<Item = PlayerId> + '_ {
        self.players().filter(|&p| self.player(p).s.lost.is_none())
    }
    pub fn battlefield(&self) -> &[ObjectId] {
        &self.battlefield
    }
    pub fn stack(&self) -> &[ObjectId] {
        &self.stack
    }
    pub fn exile(&self) -> &[ObjectId] {
        &self.exile
    }
    pub fn turn(&self) -> &Turn {
        &self.turn
    }
    pub fn combat(&self) -> &Combat {
        &self.combat
    }
    pub fn effects(&self) -> &[ContinuousEffect] {
        &self.effects
    }
    pub fn pending_triggers(&self) -> &[PendingTrigger] {
        &self.triggers
    }
    pub fn is_ability(&self, id: ObjectId) -> bool {
        self.get(id).is_some_and(|o| o.ability != NOT_ABILITY)
    }
    pub fn listeners(&self, k: EventKind) -> &[ListenerRef] {
        &self.listeners[k as usize]
    }
    pub fn replacements(&self, k: EventKind) -> &[ListenerRef] {
        &self.replacements[k as usize]
    }
    pub fn sba_candidates(&self) -> &SbaCandidates {
        &self.sba
    }
    pub fn index(&self) -> &BfIndex {
        &self.index
    }
    pub fn refs(&self, id: ObjectId) -> u32 {
        if self.is_live(id) { self.refs.get(id.slot as usize).copied().unwrap_or(0) } else { 0 }
    }
    pub fn lki(&self) -> &[Lki] {
        &self.lki
    }
    pub fn afford(&self, p: PlayerId) -> &ManaProfile {
        &self.afford[p.index()]
    }
    pub fn afford_is_fresh(&self, p: PlayerId) -> bool {
        !self.afford_dirty.contains(p)
    }
    pub fn log(&self) -> &EventLog {
        &self.log
    }
    pub fn journal_open(&self) -> bool {
        self.journal.is_some()
    }

    /// Next player in turn order who is still in the game.
    pub fn next_player(&self, p: PlayerId) -> PlayerId {
        let n = self.players.len() as u8;
        let mut q = p;
        for _ in 0..n {
            q = PlayerId((q.0 + 1) % n);
            if self.player(q).s.lost.is_none() {
                return q;
            }
        }
        p
    }

    /// Battlefield objects controlled by `p` with card type `t`, via the index.
    pub fn bf_of_type(&self, p: PlayerId, t: CardType) -> impl Iterator<Item = ObjectId> + '_ {
        self.index.by_type[p.index()][t as usize].iter().filter_map(|s| self.id_at(s))
    }

    /// Characteristics and controller of an object, live or as last known (LKI).
    pub fn chars_or_lki(&self, id: ObjectId) -> Option<(Chars, PlayerId)> {
        if let Some(o) = self.get(id) {
            return Some((self.chars[id.slot as usize], o.controller));
        }
        self.lki.iter().find(|l| l.id == id).map(|l| (l.chars, l.controller))
    }

    pub fn is_tapped(&self, id: ObjectId) -> bool {
        self.get(id).is_some_and(|o| o.status & status::TAPPED != 0)
    }

    // ---------------------------------------------------------------------------------------
    // Canonical encoding of the hashed state (§9)

    pub fn canon<S: Sink>(&self, s: &mut S) {
        s.len(self.slots.len());
        for slot in &self.slots {
            s.u32(slot.generation);
            match &slot.obj {
                None => s.u8(0),
                Some(o) => {
                    s.u8(1);
                    s.u32(o.def.0);
                    s.u8(o.face);
                    s.u16(o.ability);
                    s.u32(o.card.0);
                    s.u8(o.owner.0);
                    s.u8(o.controller.0);
                    o.zone.canon(s);
                    s.u8(o.status);
                    s.u32(o.damage);
                    s.u32(o.timestamp);
                    s.u32(o.control_since);
                    s.u32(o.counters);
                    s.u32(o.cold);
                    s.u64(o.known_to.0);
                }
            }
        }
        s.len(self.free.len());
        for f in &self.free {
            s.u32(*f);
        }
        s.len(self.cold.len());
        for c in &self.cold {
            match c {
                None => s.u8(0),
                Some(c) => {
                    s.u8(1);
                    s.len(c.targets.len());
                    for t in &c.targets {
                        t.canon(s);
                    }
                    c.source.canon(s);
                }
            }
        }
        s.len(self.cold_free.len());
        for f in &self.cold_free {
            s.u32(*f);
        }
        s.len(self.players.len());
        for p in &self.players {
            s.i32(p.s.life);
            s.u32(p.s.land_drops);
            s.u8(p.s.lost.map_or(0, |r| r as u8 + 1));
            s.bool(p.s.drew_from_empty);
            s.u32(p.s.last_turn_started);
            s.len(p.pool.len());
            for u in &p.pool {
                s.u8(u.kind as u8);
                u.source.canon(s);
            }
            for z in [&p.library, &p.hand, &p.graveyard, &p.command] {
                ids(s, z);
            }
        }
        ids(s, &self.battlefield);
        ids(s, &self.stack);
        ids(s, &self.exile);
        s.u32(self.turn.number);
        s.u8(self.turn.active.0);
        self.turn.step.canon(s);
        s.len(self.turn.plan.len());
        for st in &self.turn.plan {
            st.canon(s);
        }
        s.u8(self.turn.starting_player.map_or(u8::MAX, |p| p.0));
        s.len(self.combat.attackers.len());
        for (a, d) in &self.combat.attackers {
            a.canon(s);
            s.u8(d.0);
        }
        s.len(self.combat.blocks.len());
        for (b, a) in &self.combat.blocks {
            b.canon(s);
            a.canon(s);
        }
        ids(s, &self.combat.blocked);
        match &self.combat.first_strike {
            None => s.u8(0),
            Some(v) => {
                s.u8(1);
                ids(s, v);
            }
        }
        s.u32(self.timestamp);
        self.rng.canon(s);
        s.len(self.refs.len());
        for r in &self.refs {
            s.u32(*r);
        }
        s.len(self.lki.len());
        for l in &self.lki {
            l.id.canon(s);
            s.u32(l.refs);
            l.chars.canon(s);
            s.u8(l.controller.0);
        }
        s.len(self.effects.len());
        for e in &self.effects {
            s.u32(e.timestamp);
            e.source.canon(s);
            ids(s, &e.affected);
            e.modification.canon(s);
            s.bool(e.until_end_of_turn);
        }
        s.len(self.triggers.len());
        for t in &self.triggers {
            t.source.canon(s);
            s.u32(t.def.0);
            s.u16(t.ability);
            s.u8(t.controller.0);
        }
        s.len(self.regen.len());
        for (o, n) in &self.regen {
            o.canon(s);
            s.u32(*n);
        }
        ids(s, &self.no_regen);
        s.u64(self.sba.players.0);
        ids(s, &self.sba.objects);
    }
}

fn ids<S: Sink>(s: &mut S, v: &[ObjectId]) {
    s.len(v.len());
    for id in v {
        id.canon(s);
    }
}
