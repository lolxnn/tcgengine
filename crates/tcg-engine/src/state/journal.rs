//! Write primitives and the undo journal (§4.2).
//!
//! Every write to the hashed state goes through one of the `p_*` primitives below, and each one
//! records its inverse while a journal is open. Rollback replays the inverses backwards: O(changes),
//! and it restores the exact state hash (slot generations and free-list order included). Derived
//! data (characteristics cache, indices, affordability) is re-derived for the touched slots.

use alloc::vec::Vec;

use super::*;
use crate::db::CardDb;
use tcg_ir::EventKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) enum Loc {
    Library(PlayerId),
    Hand(PlayerId),
    Graveyard(PlayerId),
    Command(PlayerId),
    Stack,
    Exile,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(super) enum Undo {
    Slot { slot: u32, prev: Slot },
    ArenaGrow,
    FreePush,
    FreePop(u32),
    Cold { idx: u32, prev: Option<Cold> },
    ColdGrow,
    ColdFreePush,
    ColdFreePop(u32),
    ZoneInsert { loc: Loc, idx: u32 },
    ZoneRemove { loc: Loc, idx: u32, id: ObjectId },
    ZoneReplace { loc: Loc, prev: Vec<ObjectId> },
    BfPush,
    BfSwapRemove { idx: u32, id: ObjectId },
    Scalars { p: PlayerId, prev: PlayerScalars },
    Pool { p: PlayerId, prev: Vec<ManaUnit> },
    Turn(Turn),
    Combat(Combat),
    Timestamp(u32),
    Rng(Pcg64),
    Refs { slot: u32, prev: u32 },
    Lki(Vec<Lki>),
    Sba(SbaCandidates),
    Effects(Vec<ContinuousEffect>),
    Triggers(Vec<PendingTrigger>),
    Regen(Vec<(ObjectId, u32)>, Vec<ObjectId>),
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Journal {
    undo: Vec<Undo>,
    log_end: u64,
}

impl State {
    #[inline]
    fn rec(&mut self, u: Undo) {
        if let Some(j) = &mut self.journal {
            j.undo.push(u);
        }
    }

    pub(crate) fn journal_begin(&mut self) {
        debug_assert!(self.journal.is_none(), "journals do not nest in the MVP");
        self.journal = Some(Journal { undo: Vec::new(), log_end: self.log.end() });
    }

    pub(crate) fn journal_commit(&mut self) {
        self.journal = None;
    }

    pub(crate) fn journal_rollback(&mut self, db: &CardDb) {
        let Some(j) = self.journal.take() else { return };
        let mut touched: Vec<u32> = Vec::new();
        for u in j.undo.into_iter().rev() {
            match u {
                Undo::Slot { slot, prev } => {
                    self.slots[slot as usize] = prev;
                    touched.push(slot);
                }
                Undo::ArenaGrow => {
                    self.slots.pop();
                    self.chars.pop();
                    self.bf_pos.pop();
                    self.refs.pop();
                }
                Undo::FreePush => {
                    self.free.pop();
                }
                Undo::FreePop(v) => self.free.push(v),
                Undo::Cold { idx, prev } => self.cold[idx as usize] = prev,
                Undo::ColdGrow => {
                    self.cold.pop();
                }
                Undo::ColdFreePush => {
                    self.cold_free.pop();
                }
                Undo::ColdFreePop(v) => self.cold_free.push(v),
                Undo::ZoneInsert { loc, idx } => {
                    self.zone_vec(loc).remove(idx as usize);
                }
                Undo::ZoneRemove { loc, idx, id } => self.zone_vec(loc).insert(idx as usize, id),
                Undo::ZoneReplace { loc, prev } => *self.zone_vec(loc) = prev,
                Undo::BfPush => {
                    if let Some(id) = self.battlefield.pop() {
                        self.bf_pos[id.slot as usize] = NONE;
                        touched.push(id.slot);
                    }
                }
                Undo::BfSwapRemove { idx, id } => {
                    let idx = idx as usize;
                    if idx < self.battlefield.len() {
                        let moved = self.battlefield[idx];
                        self.bf_pos[moved.slot as usize] = self.battlefield.len() as u32;
                        self.battlefield.push(moved);
                        self.battlefield[idx] = id;
                    } else {
                        self.battlefield.push(id);
                    }
                    self.bf_pos[id.slot as usize] = idx as u32;
                    touched.push(id.slot);
                }
                Undo::Scalars { p, prev } => self.players[p.index()].s = prev,
                Undo::Pool { p, prev } => self.players[p.index()].pool = prev,
                Undo::Turn(t) => self.turn = t,
                Undo::Combat(c) => self.combat = c,
                Undo::Timestamp(t) => self.timestamp = t,
                Undo::Rng(r) => self.rng = r,
                Undo::Refs { slot, prev } => self.refs[slot as usize] = prev,
                Undo::Lki(l) => self.lki = l,
                Undo::Sba(s) => self.sba = s,
                Undo::Effects(e) => {
                    for x in self.effects.iter().chain(&e) {
                        touched.extend(x.affected.iter().map(|o| o.slot));
                    }
                    self.effects = e;
                }
                Undo::Triggers(t) => self.triggers = t,
                Undo::Regen(r, n) => {
                    self.regen = r;
                    self.no_regen = n;
                }
            }
        }
        touched.sort_unstable();
        touched.dedup();
        for slot in touched {
            if (slot as usize) < self.slots.len() {
                self.rederive(db, slot);
            }
        }
        self.afford_dirty = PlayerSet::ALL;
        self.log.truncate_to(j.log_end);
    }

    fn zone_vec(&mut self, loc: Loc) -> &mut Vec<ObjectId> {
        match loc {
            Loc::Library(p) => &mut self.players[p.index()].library,
            Loc::Hand(p) => &mut self.players[p.index()].hand,
            Loc::Graveyard(p) => &mut self.players[p.index()].graveyard,
            Loc::Command(p) => &mut self.players[p.index()].command,
            Loc::Stack => &mut self.stack,
            Loc::Exile => &mut self.exile,
        }
    }

    // ---------------------------------------------------------------------------------------
    // Primitives

    pub(super) fn p_slot_set(&mut self, slot: u32, new: Slot) {
        let prev = self.slots[slot as usize];
        self.rec(Undo::Slot { slot, prev });
        self.slots[slot as usize] = new;
    }

    pub(super) fn p_obj<R>(&mut self, id: ObjectId, f: impl FnOnce(&mut Object) -> R) -> Option<R> {
        let slot = *self.slots.get(id.slot as usize)?;
        if slot.generation != id.generation {
            return None;
        }
        let mut o = slot.obj?;
        let r = f(&mut o);
        self.p_slot_set(id.slot, Slot { generation: slot.generation, obj: Some(o) });
        Some(r)
    }

    /// Allocate a slot (free list is LIFO, so its order is deterministic) and place `obj` in it.
    pub(super) fn p_alloc(&mut self, obj: Object) -> ObjectId {
        let slot = if let Some(s) = self.free.pop() {
            self.rec(Undo::FreePop(s));
            s
        } else {
            self.slots.push(Slot { generation: 0, obj: None });
            self.chars.push(Chars::default());
            self.bf_pos.push(NONE);
            self.refs.push(0);
            self.rec(Undo::ArenaGrow);
            (self.slots.len() - 1) as u32
        };
        let generation = self.slots[slot as usize].generation;
        self.p_slot_set(slot, Slot { generation, obj: Some(obj) });
        ObjectId { slot, generation }
    }

    /// Free a slot, bumping its generation so the ID is never reused (400.7).
    pub(super) fn p_free(&mut self, id: ObjectId) {
        let generation = id.generation.wrapping_add(1);
        self.p_slot_set(id.slot, Slot { generation, obj: None });
        self.free.push(id.slot);
        self.rec(Undo::FreePush);
    }

    pub(super) fn p_cold_alloc(&mut self, c: Cold) -> u32 {
        if let Some(i) = self.cold_free.pop() {
            self.rec(Undo::ColdFreePop(i));
            self.p_cold_set(i, Some(c));
            i
        } else {
            self.cold.push(Some(c));
            self.rec(Undo::ColdGrow);
            (self.cold.len() - 1) as u32
        }
    }

    pub(super) fn p_cold_set(&mut self, idx: u32, c: Option<Cold>) {
        let prev = core::mem::replace(&mut self.cold[idx as usize], c);
        self.rec(Undo::Cold { idx, prev });
    }

    pub(super) fn p_cold_free(&mut self, idx: u32) {
        self.p_cold_set(idx, None);
        self.cold_free.push(idx);
        self.rec(Undo::ColdFreePush);
    }

    pub(super) fn p_zone_insert(&mut self, loc: Loc, idx: usize, id: ObjectId) {
        self.zone_vec(loc).insert(idx, id);
        self.rec(Undo::ZoneInsert { loc, idx: idx as u32 });
    }

    pub(super) fn p_zone_push(&mut self, loc: Loc, id: ObjectId) {
        let idx = self.zone_vec(loc).len();
        self.p_zone_insert(loc, idx, id);
    }

    /// Remove `id` from an ordered zone. Linear in the zone size (hands and stacks are small;
    /// libraries are drawn from the end, which is found first).
    pub(super) fn p_zone_remove(&mut self, loc: Loc, id: ObjectId) -> bool {
        let v = self.zone_vec(loc);
        let Some(idx) = v.iter().rposition(|&x| x == id) else { return false };
        v.remove(idx);
        self.rec(Undo::ZoneRemove { loc, idx: idx as u32, id });
        true
    }

    /// Permute a zone in place (shuffles).
    pub(super) fn p_zone_permute(&mut self, loc: Loc, f: impl FnOnce(&mut Vec<ObjectId>)) {
        if self.journal.is_some() {
            let prev = self.zone_vec(loc).clone();
            self.rec(Undo::ZoneReplace { loc, prev });
        }
        f(self.zone_vec(loc))
    }

    pub(super) fn p_bf_push(&mut self, id: ObjectId) {
        self.bf_pos[id.slot as usize] = self.battlefield.len() as u32;
        self.battlefield.push(id);
        self.rec(Undo::BfPush);
    }

    /// O(1) removal through the position table.
    pub(super) fn p_bf_remove(&mut self, id: ObjectId) {
        let idx = self.bf_pos[id.slot as usize];
        if idx == NONE || self.battlefield.get(idx as usize) != Some(&id) {
            return;
        }
        let last = self.battlefield.pop().expect("non-empty");
        if (idx as usize) < self.battlefield.len() {
            self.battlefield[idx as usize] = last;
            self.bf_pos[last.slot as usize] = idx;
        }
        self.bf_pos[id.slot as usize] = NONE;
        self.rec(Undo::BfSwapRemove { idx, id });
    }

    pub(super) fn p_scalars(&mut self, p: PlayerId, f: impl FnOnce(&mut PlayerScalars)) {
        let prev = self.players[p.index()].s;
        self.rec(Undo::Scalars { p, prev });
        f(&mut self.players[p.index()].s);
    }

    pub(super) fn p_pool<R>(&mut self, p: PlayerId, f: impl FnOnce(&mut Vec<ManaUnit>) -> R) -> R {
        if self.journal.is_some() {
            let prev = self.players[p.index()].pool.clone();
            self.rec(Undo::Pool { p, prev });
        }
        f(&mut self.players[p.index()].pool)
    }

    pub(super) fn p_turn(&mut self, f: impl FnOnce(&mut Turn)) {
        if self.journal.is_some() {
            let prev = self.turn.clone();
            self.rec(Undo::Turn(prev));
        }
        f(&mut self.turn)
    }

    pub(super) fn p_combat(&mut self, f: impl FnOnce(&mut Combat)) {
        if self.journal.is_some() {
            let prev = self.combat.clone();
            self.rec(Undo::Combat(prev));
        }
        f(&mut self.combat)
    }

    pub(super) fn p_next_timestamp(&mut self) -> u32 {
        let prev = self.timestamp;
        self.rec(Undo::Timestamp(prev));
        self.timestamp += 1;
        self.timestamp
    }

    pub(super) fn p_rng<R>(&mut self, f: impl FnOnce(&mut Pcg64) -> R) -> R {
        if self.journal.is_some() {
            let prev = self.rng.clone();
            self.rec(Undo::Rng(prev));
        }
        f(&mut self.rng)
    }

    pub(super) fn p_refs(&mut self, slot: u32, new: u32) {
        let prev = self.refs[slot as usize];
        self.rec(Undo::Refs { slot, prev });
        self.refs[slot as usize] = new;
    }

    pub(super) fn p_lki(&mut self, f: impl FnOnce(&mut Vec<Lki>)) {
        if self.journal.is_some() {
            let prev = self.lki.clone();
            self.rec(Undo::Lki(prev));
        }
        f(&mut self.lki)
    }

    pub(super) fn p_effects(&mut self, f: impl FnOnce(&mut Vec<ContinuousEffect>)) {
        if self.journal.is_some() {
            let prev = self.effects.clone();
            self.rec(Undo::Effects(prev));
        }
        f(&mut self.effects)
    }

    pub(super) fn p_triggers<R>(&mut self, f: impl FnOnce(&mut Vec<PendingTrigger>) -> R) -> R {
        if self.journal.is_some() {
            let prev = self.triggers.clone();
            self.rec(Undo::Triggers(prev));
        }
        f(&mut self.triggers)
    }

    pub(super) fn p_regen(&mut self, f: impl FnOnce(&mut Vec<(ObjectId, u32)>, &mut Vec<ObjectId>)) {
        if self.journal.is_some() {
            let prev = (self.regen.clone(), self.no_regen.clone());
            self.rec(Undo::Regen(prev.0, prev.1));
        }
        f(&mut self.regen, &mut self.no_regen)
    }

    pub(super) fn p_sba(&mut self, f: impl FnOnce(&mut SbaCandidates)) {
        if self.journal.is_some() {
            let prev = self.sba.clone();
            self.rec(Undo::Sba(prev));
        }
        f(&mut self.sba)
    }

    // ---------------------------------------------------------------------------------------
    // Derived data

    /// Recompute characteristics and battlefield-index membership for one slot.
    pub(super) fn rederive(&mut self, db: &CardDb, slot: u32) {
        let s = self.slots[slot as usize];
        for per in &mut self.index.by_type {
            for b in per.iter_mut() {
                b.set(slot, false);
            }
        }
        for b in &mut self.index.by_kw {
            b.set(slot, false);
        }
        for l in self.listeners.iter_mut().chain(self.replacements.iter_mut()) {
            if l.iter().any(|x| x.source.slot == slot) {
                l.retain(|x| x.source.slot != slot);
            }
        }
        let Some(o) = s.obj else {
            self.chars[slot as usize] = Chars::default();
            return;
        };
        let id = ObjectId { slot, generation: s.generation };
        if o.ability != NOT_ABILITY {
            // Abilities on the stack have no characteristics of their own.
            self.chars[slot as usize] = Chars::default();
            return;
        }
        let info = db.info(o.def);
        if o.zone == ZoneKind::Battlefield {
            // Listener and replacement indices (§5.5), keyed by event kind.
            for (i, t) in info.triggers.iter().enumerate() {
                let when = match t.when {
                    crate::db::When::Enters => 0,
                    crate::db::When::Dies => 1,
                };
                self.listeners[EventKind::ZoneChanged as usize].push(ListenerRef {
                    source: id,
                    ability: i as u16,
                    when,
                });
            }
            for i in 0..info.shields.len() {
                self.replacements[EventKind::DamageDealt as usize].push(ListenerRef {
                    source: id,
                    ability: i as u16,
                    when: 0,
                });
            }
        }
        let c = crate::chars::compute(id, &info.base, &self.effects);
        self.chars[slot as usize] = c;
        if o.zone == ZoneKind::Battlefield {
            for t in CardType::ALL {
                if c.types.has(t) {
                    self.index.by_type[o.controller.index()][t as usize].set(slot, true);
                }
            }
            for k in 0..kw::COUNT {
                if c.keywords & (1 << k) != 0 {
                    self.index.by_kw[k].set(slot, true);
                }
            }
        }
    }
}
