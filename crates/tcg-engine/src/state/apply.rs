//! `apply()`: the one choke point for change (P6, §4.3).
//!
//! Every method here is one event kind: proposed event → replacement pipeline → mutation through
//! the journaled primitives → event log → invalidation of derived data → SBA candidate marking →
//! trigger dispatch.

use alloc::vec::Vec;
use tcg_ir::{CardId, CardType, EventKind, FieldSet, ManaType};

use super::journal::Loc;
use super::*;
use crate::db::CardDb;
use crate::event::{Event, LogEntry, MoveCause, Retention, Visibility, write_set};

/// Where a zone change sends an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub(crate) enum Dest {
    LibraryTop,
    LibraryBottom,
    Hand,
    Graveyard,
    Exile,
    /// Onto the stack under the given controller.
    Stack(PlayerId),
    /// Onto the battlefield under the given controller.
    Battlefield(PlayerId),
}

/// Fields the characteristics cache reads when no continuous effects are active (§5.2).
const CHARS_READS: FieldSet = FieldSet(FieldSet::ZONES.0 | FieldSet::CONTROL.0 | FieldSet::TYPES.0 | FieldSet::COUNTERS.0);
/// Fields the affordability cache reads (§5.6).
const AFFORD_READS: FieldSet = FieldSet(FieldSet::TAPPED.0 | FieldSet::ZONES.0 | FieldSet::MANA.0 | FieldSet::CONTROL.0);

impl State {
    // ---------------------------------------------------------------------------------------
    // Pipeline

    /// Replacement pipeline (614–616). Replacement effects are found through an index keyed by
    /// event kind; the capability gate keeps the index empty in the MVP, so every event passes
    /// through unchanged. With exactly one applicable effect it would be applied; with more, the
    /// affected player chooses (616.1) via `DecisionKind::ChooseReplacement`.
    fn replace(&self, ev: Event) -> Event {
        debug_assert!(self.replacements(ev.kind()).is_empty(), "replacement effects are gated out");
        ev
    }

    fn commit(&mut self, ev: Event, vis: Visibility) {
        self.log.push(LogEntry { event: ev, vis });
        let w = write_set(ev.kind());
        // Invalidation (§5.2): characteristics depend on effects whose read sets intersect the
        // write set. With an empty registry nothing beyond the touched objects (re-derived at
        // mutation time) can change.
        if w.intersects(CHARS_READS) && !self.effects.is_empty() {
            debug_assert!(false, "continuous effects are gated out");
        }
        if w.intersects(AFFORD_READS) {
            self.afford_dirty = PlayerSet::ALL;
        }
        self.mark_sba(&ev);
        self.dispatch(ev.kind());
    }

    /// SBA candidate marking (§5.4).
    fn mark_sba(&mut self, ev: &Event) {
        match *ev {
            Event::LifeChanged { player, .. } | Event::DrewFromEmpty { player } => {
                self.p_sba(|s| s.players = s.players.with(player));
            }
            Event::DamageDealt { to: TargetRef::Player(p), .. } => self.p_sba(|s| s.players = s.players.with(p)),
            Event::DamageDealt { to: TargetRef::Object(o), .. } => self.p_sba(|s| s.objects.push(o)),
            Event::ZoneChanged { new, to: ZoneKind::Battlefield, .. } => self.p_sba(|s| s.objects.push(new)),
            _ => {}
        }
    }

    /// Trigger dispatch (603): O(listeners for this kind). Empty in the MVP.
    fn dispatch(&mut self, k: EventKind) {
        debug_assert!(self.listeners[k as usize].is_empty(), "triggered abilities are gated out");
    }

    // ---------------------------------------------------------------------------------------
    // Setup

    /// Create a card in its owner's library (game setup, before `GameStarted`).
    pub fn setup_card(&mut self, db: &CardDb, def: CardId, card: CardInstanceId, owner: PlayerId) {
        let obj = Object {
            def,
            face: 0,
            card,
            owner,
            controller: owner,
            zone: ZoneKind::Library,
            status: 0,
            damage: 0,
            timestamp: 0,
            control_since: 0,
            counters: NONE,
            cold: NONE,
            known_to: PlayerSet::NONE,
        };
        let id = self.p_alloc(obj);
        self.rederive(db, id.slot);
        self.p_zone_push(Loc::Library(owner), id);
    }

    pub fn ev_game_started(&mut self) {
        self.commit(Event::GameStarted, Visibility::Public);
    }

    pub fn ev_starting_player(&mut self, p: PlayerId) {
        self.p_turn(|t| {
            t.starting_player = Some(p);
            t.active = p;
        });
        self.commit(Event::StartingPlayerChosen { player: p }, Visibility::Public);
    }

    pub fn ev_shuffle(&mut self, p: PlayerId) {
        let mut lib = self.players[p.index()].library.clone();
        self.p_rng(|r| r.shuffle(&mut lib));
        self.p_zone_permute(Loc::Library(p), |v| *v = lib);
        self.commit(Event::Shuffled { player: p }, Visibility::Public);
    }

    /// Draw from the game RNG (103.1: random choice of who decides the starting player).
    pub fn rng_below(&mut self, n: u64) -> u64 {
        self.p_rng(|r| r.below(n))
    }

    pub fn ev_mulliganed(&mut self, p: PlayerId, count: u32) {
        self.commit(Event::Mulliganed { player: p, count }, Visibility::Public);
    }

    // ---------------------------------------------------------------------------------------
    // Zone changes

    fn loc_of(&self, o: &Object) -> Option<Loc> {
        Some(match o.zone {
            ZoneKind::Library => Loc::Library(o.owner),
            ZoneKind::Hand => Loc::Hand(o.owner),
            ZoneKind::Graveyard => Loc::Graveyard(o.owner),
            ZoneKind::Command => Loc::Command(o.owner),
            ZoneKind::Stack => Loc::Stack,
            ZoneKind::Exile => Loc::Exile,
            ZoneKind::Battlefield => return None,
        })
    }

    /// Remove `id` from its zone and free it, keeping LKI if anything references it.
    fn leave_zone(&mut self, db: &CardDb, id: ObjectId) -> Option<Object> {
        let o = *self.get(id)?;
        match self.loc_of(&o) {
            Some(loc) => {
                self.p_zone_remove(loc, id);
            }
            None => self.p_bf_remove(id),
        }
        if o.zone == ZoneKind::Stack {
            self.release_targets(id);
        }
        if o.cold != NONE {
            self.p_cold_free(o.cold);
        }
        let refs = self.refs[id.slot as usize];
        if refs > 0 {
            let lki = Lki { id, refs, chars: self.chars[id.slot as usize], controller: o.controller };
            self.p_lki(|l| l.push(lki));
            self.p_refs(id.slot, 0);
        }
        self.p_free(id);
        self.rederive(db, id.slot);
        if self.combat.attackers.iter().any(|a| a.0 == id) || self.combat.blocks.iter().any(|b| b.0 == id) {
            // 506.4: a permanent that leaves the battlefield is removed from combat. Blocked
            // status of attackers is kept (509.1h).
            self.p_combat(|c| {
                c.attackers.retain(|a| a.0 != id);
                c.blocks.retain(|b| b.0 != id);
            });
        }
        Some(o)
    }

    /// A zone change (400.7): the object becomes a new object with a new ID.
    pub fn ev_move(&mut self, db: &CardDb, id: ObjectId, dest: Dest, cause: MoveCause) -> Option<ObjectId> {
        let o = self.leave_zone(db, id)?;
        let (zone, controller) = match dest {
            Dest::LibraryTop | Dest::LibraryBottom => (ZoneKind::Library, o.owner),
            Dest::Hand => (ZoneKind::Hand, o.owner),
            Dest::Graveyard => (ZoneKind::Graveyard, o.owner),
            Dest::Exile => (ZoneKind::Exile, o.owner),
            Dest::Stack(c) => (ZoneKind::Stack, c),
            Dest::Battlefield(c) => (ZoneKind::Battlefield, c),
        };
        let known_to = match zone {
            ZoneKind::Library => PlayerSet::NONE,
            ZoneKind::Hand => PlayerSet::only(o.owner),
            _ => PlayerSet::ALL,
        };
        let timestamp = self.p_next_timestamp();
        let cold = if zone == ZoneKind::Stack {
            let n = db.info(o.def).spell.as_ref().map_or(0, |s| s.targets.len());
            self.p_cold_alloc(Cold { targets: alloc::vec![None; n] })
        } else {
            NONE
        };
        let new_obj = Object {
            def: o.def,
            face: o.face,
            card: o.card,
            owner: o.owner,
            controller,
            zone,
            status: 0,
            damage: 0,
            timestamp,
            control_since: self.turn.number,
            counters: NONE,
            cold,
            known_to,
        };
        let new = self.p_alloc(new_obj);
        self.rederive(db, new.slot);
        match dest {
            Dest::LibraryTop => self.p_zone_push(Loc::Library(o.owner), new),
            Dest::LibraryBottom => self.p_zone_insert(Loc::Library(o.owner), 0, new),
            Dest::Hand => self.p_zone_push(Loc::Hand(o.owner), new),
            Dest::Graveyard => self.p_zone_push(Loc::Graveyard(o.owner), new),
            Dest::Exile => self.p_zone_push(Loc::Exile, new),
            Dest::Stack(_) => self.p_zone_push(Loc::Stack, new),
            Dest::Battlefield(_) => self.p_bf_push(new),
        }
        if zone == ZoneKind::Battlefield {
            self.rederive(db, new.slot);
        }
        let ev = self.replace(Event::ZoneChanged { old: id, new, from: o.zone, to: zone, cause });
        let vis = if o.zone.is_public() || zone.is_public() {
            Visibility::Public
        } else {
            let redacted = Event::ZoneChanged { old: ObjectId::HIDDEN, new: ObjectId::HIDDEN, from: o.zone, to: zone, cause };
            Visibility::Private { to: PlayerSet::only(o.owner), redacted }
        };
        self.commit(ev, vis);
        Some(new)
    }

    /// 121.2: draw the top card; drawing from an empty library flags the player (704.5b).
    pub fn ev_draw(&mut self, db: &CardDb, p: PlayerId) -> Option<ObjectId> {
        let Some(&top) = self.players[p.index()].library.last() else {
            self.p_scalars(p, |s| s.drew_from_empty = true);
            self.commit(Event::DrewFromEmpty { player: p }, Visibility::Public);
            return None;
        };
        // A draw is a zone change but is logged as `Drew` so that it can be redacted for others.
        let o = self.leave_zone(db, top)?;
        let timestamp = self.p_next_timestamp();
        let obj = Object {
            zone: ZoneKind::Hand,
            timestamp,
            control_since: self.turn.number,
            known_to: PlayerSet::only(p),
            status: 0,
            damage: 0,
            cold: NONE,
            counters: NONE,
            ..o
        };
        let new = self.p_alloc(obj);
        self.rederive(db, new.slot);
        self.p_zone_push(Loc::Hand(p), new);
        let ev = self.replace(Event::Drew { player: p, old: top, new });
        let redacted = Event::Drew { player: p, old: ObjectId::HIDDEN, new: ObjectId::HIDDEN };
        self.commit(ev, Visibility::Private { to: PlayerSet::only(p), redacted });
        Some(new)
    }

    // ---------------------------------------------------------------------------------------
    // Life, damage, status

    pub fn ev_life(&mut self, p: PlayerId, delta: i32) {
        if delta == 0 {
            return;
        }
        let ev = self.replace(Event::LifeChanged { player: p, delta });
        self.p_scalars(p, |s| s.life = s.life.saturating_add(delta));
        self.commit(ev, Visibility::Public);
    }

    /// 120.3: damage to a player causes life loss; damage to a creature is marked on it.
    /// 120.8: a source that would deal 0 damage deals no damage.
    pub fn ev_damage(&mut self, source: ObjectId, to: TargetRef, amount: u32, combat: bool) {
        if amount == 0 {
            return;
        }
        let ev = self.replace(Event::DamageDealt { source, to, amount, combat });
        match to {
            TargetRef::Player(p) => {
                if self.players[p.index()].s.lost.is_some() {
                    return;
                }
                let a = amount.min(i32::MAX as u32) as i32;
                self.p_scalars(p, |s| s.life = s.life.saturating_sub(a));
            }
            TargetRef::Object(o) => {
                let ok = self.get(o).is_some_and(|x| x.zone == ZoneKind::Battlefield);
                if !ok || !self.chars(o).is_some_and(|c| c.is(CardType::Creature)) {
                    return;
                }
                self.p_obj(o, |x| x.damage = x.damage.saturating_add(amount));
            }
        }
        self.commit(ev, Visibility::Public);
    }

    pub fn ev_remove_damage(&mut self, o: ObjectId) {
        if self.get(o).is_some_and(|x| x.damage > 0) {
            self.p_obj(o, |x| x.damage = 0);
            self.commit(Event::DamageRemoved { obj: o }, Visibility::Public);
        }
    }

    pub fn ev_tap(&mut self, o: ObjectId) -> bool {
        if self.is_tapped(o) || !self.is_live(o) {
            return false;
        }
        self.p_obj(o, |x| x.status |= status::TAPPED);
        self.commit(Event::Tapped { obj: o }, Visibility::Public);
        true
    }

    pub fn ev_untap(&mut self, o: ObjectId) {
        if self.is_tapped(o) {
            self.p_obj(o, |x| x.status &= !status::TAPPED);
            self.commit(Event::Untapped { obj: o }, Visibility::Public);
        }
    }

    // ---------------------------------------------------------------------------------------
    // Mana

    pub fn ev_add_mana(&mut self, p: PlayerId, kind: ManaType, source: ObjectId) {
        self.p_pool(p, |pool| pool.push(ManaUnit { kind, source }));
        self.commit(Event::ManaAdded { player: p, mana: kind, source }, Visibility::Public);
    }

    pub fn ev_spend_mana(&mut self, p: PlayerId, unit: u32, on: ObjectId) -> Option<ManaUnit> {
        if unit as usize >= self.players[p.index()].pool.len() {
            return None;
        }
        let u = self.p_pool(p, |pool| pool.remove(unit as usize));
        self.commit(Event::ManaSpent { player: p, unit, on }, Visibility::Public);
        Some(u)
    }

    /// 500.4: mana empties from each player's pool at the end of each step and phase.
    pub fn ev_empty_pools(&mut self) {
        for p in 0..self.players.len() as u8 {
            let p = PlayerId(p);
            if !self.players[p.index()].pool.is_empty() {
                self.p_pool(p, |pool| pool.clear());
                self.commit(Event::ManaEmptied { player: p }, Visibility::Public);
            }
        }
    }

    // ---------------------------------------------------------------------------------------
    // Turn, casting, combat, game end

    pub fn ev_land_played(&mut self, p: PlayerId, land: ObjectId) {
        self.p_scalars(p, |s| s.land_drops += 1);
        self.commit(Event::LandPlayed { player: p, land }, Visibility::Public);
    }

    pub fn ev_spell_cast(&mut self, p: PlayerId, spell: ObjectId) {
        self.commit(Event::SpellCast { player: p, spell }, Visibility::Public);
    }

    pub fn ev_target_chosen(&mut self, spell: ObjectId, slot: u16, target: TargetRef) {
        let Some(o) = self.get(spell).copied() else { return };
        if o.cold == NONE {
            return;
        }
        let mut c = self.cold[o.cold as usize].clone().unwrap_or_default();
        if let Some(t) = c.targets.get_mut(slot as usize) {
            *t = Some(target);
        }
        self.p_cold_set(o.cold, Some(c));
        if let TargetRef::Object(t) = target
            && self.is_live(t) {
                let r = self.refs[t.slot as usize] + 1;
                self.p_refs(t.slot, r);
            }
        self.commit(Event::TargetChosen { spell, slot, target }, Visibility::Public);
    }

    /// Drop the references a stack object holds on its targets (and LKI that nobody needs).
    fn release_targets(&mut self, spell: ObjectId) {
        let Some(c) = self.cold(spell).cloned() else { return };
        for t in c.targets.into_iter().flatten() {
            let TargetRef::Object(t) = t else { continue };
            if self.is_live(t) {
                let r = self.refs[t.slot as usize].saturating_sub(1);
                self.p_refs(t.slot, r);
            } else if let Some(i) = self.lki.iter().position(|l| l.id == t) {
                self.p_lki(|l| {
                    l[i].refs -= 1;
                    if l[i].refs == 0 {
                        l.remove(i);
                    }
                });
            }
        }
    }

    pub fn ev_turn_began(&mut self, p: PlayerId) {
        let number = self.turn.number + 1;
        self.p_turn(|t| {
            t.number = number;
            t.active = p;
            t.plan = Step::TURN.iter().rev().copied().collect();
        });
        self.p_scalars(p, |s| {
            s.land_drops = 0;
            s.last_turn_started = number;
        });
        self.commit(Event::TurnBegan { player: p, turn: number }, Visibility::Public);
    }

    /// Pop the next step off the TurnPlan and begin it.
    pub fn ev_step_began(&mut self) -> Option<Step> {
        let step = *self.turn.plan.last()?;
        self.p_turn(|t| {
            t.plan.pop();
            t.step = step;
        });
        self.commit(Event::StepBegan { step }, Visibility::Public);
        Some(step)
    }

    /// TurnPlan edit (§4.5): remove pending steps (e.g. 508.8, 103.8a).
    pub fn plan_skip(&mut self, steps: &[Step]) {
        self.p_turn(|t| t.plan.retain(|s| !steps.contains(s)));
    }

    /// TurnPlan edit: insert a step to happen next (514.3a: another cleanup step).
    pub fn plan_insert_next(&mut self, step: Step) {
        self.p_turn(|t| t.plan.push(step));
    }

    pub fn ev_attacker(&mut self, attacker: ObjectId, defender: PlayerId) {
        self.p_combat(|c| c.attackers.push((attacker, defender)));
        self.commit(Event::AttackerDeclared { attacker, defender }, Visibility::Public);
    }

    pub fn ev_blocker(&mut self, blocker: ObjectId, attacker: ObjectId) {
        self.p_combat(|c| {
            c.blocks.push((blocker, attacker));
            if !c.blocked.contains(&attacker) {
                c.blocked.push(attacker);
            }
        });
        self.commit(Event::BlockerDeclared { blocker, attacker }, Visibility::Public);
    }

    pub fn ev_combat_ended(&mut self) {
        self.p_combat(|c| *c = Combat::default());
        self.commit(Event::CombatEnded, Visibility::Public);
    }

    pub fn ev_player_lost(&mut self, p: PlayerId, reason: LossReason) {
        if self.players[p.index()].s.lost.is_some() {
            return;
        }
        self.p_scalars(p, |s| s.lost = Some(reason));
        self.commit(Event::PlayerLost { player: p, reason }, Visibility::Public);
    }

    pub fn ev_game_ended(&mut self, winner: Option<PlayerId>) {
        self.commit(Event::GameEnded { winner }, Visibility::Public);
    }

    pub fn ev_priority_passed(&mut self, p: PlayerId) {
        self.commit(Event::PriorityPassed { player: p }, Visibility::Public);
    }

    // ---------------------------------------------------------------------------------------
    // Derived-data maintenance (not game-state writes)

    /// Take the SBA candidate set, clearing it; also clears the 704.5b flags it covers.
    pub fn take_sba_candidates(&mut self) -> SbaCandidates {
        let c = self.sba.clone();
        self.p_sba(|s| *s = SbaCandidates::default());
        c
    }

    pub fn clear_drew_from_empty(&mut self, p: PlayerId) {
        if self.players[p.index()].s.drew_from_empty {
            self.p_scalars(p, |s| s.drew_from_empty = false);
        }
    }

    /// Refresh the affordability profile of `p` if stale (§5.6). O(lands `p` controls).
    pub fn refresh_afford(&mut self, p: PlayerId) {
        if !self.afford_dirty.contains(p) {
            return;
        }
        self.afford[p.index()] = self.compute_afford(p);
        self.afford_dirty = PlayerSet(self.afford_dirty.0 & !PlayerSet::only(p).0);
    }

    /// From-scratch affordability profile (also the oracle).
    pub fn compute_afford(&self, p: PlayerId) -> ManaProfile {
        let mut prof = ManaProfile::default();
        for land in self.bf_of_type(p, CardType::Land) {
            if self.is_tapped(land) {
                continue;
            }
            let m = self.chars[land.slot as usize].land_mana;
            if m != 0 {
                prof.by_mask[m as usize & 63] += 1;
            }
        }
        prof
    }

    pub fn set_retention(&mut self, r: Retention) {
        self.log.retention = r;
        // Re-push under the new policy: `push` advances `base` for every entry it drops.
        let entries: Vec<LogEntry> = self.log.entries.drain(..).collect();
        for e in entries {
            self.log.push(e);
        }
    }
}
