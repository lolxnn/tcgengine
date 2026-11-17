//! `apply()`: the one choke point for change (P6, §4.3).
//!
//! Every method here is one event kind: proposed event → replacement pipeline → mutation through
//! the journaled primitives → event log → invalidation of derived data → SBA candidate marking →
//! trigger dispatch.

use alloc::vec::Vec;
use tcg_ir::{CardId, CardType, EventKind, FieldSet, ManaType};

use crate::state::ACTIVATED;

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
const CHARS_READS: FieldSet =
    FieldSet(FieldSet::ZONES.0 | FieldSet::CONTROL.0 | FieldSet::TYPES.0 | FieldSet::COUNTERS.0);
/// Fields the affordability cache reads (§5.6).
/// (TURN: summoning sickness of creature mana sources changes when a turn begins.)
const AFFORD_READS: FieldSet =
    FieldSet(FieldSet::TAPPED.0 | FieldSet::ZONES.0 | FieldSet::MANA.0 | FieldSet::CONTROL.0 | FieldSet::TURN.0);

impl State {
    // ---------------------------------------------------------------------------------------
    // Pipeline

    /// Replacement pipeline (614–616). Replacement effects are found through an index keyed by
    /// event kind; the capability gate keeps the index empty in the MVP, so every event passes
    /// through unchanged. With exactly one applicable effect it would be applied; with more, the
    /// affected player chooses (616.1) via `DecisionKind::ChooseReplacement`.
    fn replace(&self, ev: Event) -> Event {
        debug_assert!(
            ev.kind() == EventKind::DamageDealt || self.replacements(ev.kind()).is_empty(),
            "only damage-prevention replacements exist"
        );
        ev
    }

    fn commit(&mut self, ev: Event, vis: Visibility) {
        self.log.push(LogEntry { event: ev, vis });
        let w = write_set(ev.kind());
        // Invalidation (§5.2): characteristics depend on effects whose read sets intersect the
        // write set. With an empty registry nothing beyond the touched objects (re-derived at
        // mutation time) can change.
        // The only effects are locked-in "until end of turn" effects (611.2c): their affected
        // sets never change, so zone/control/type writes can't change who they apply to. The
        // objects they touch are re-derived when they are created or end.
        let _ = CHARS_READS;
        if w.intersects(AFFORD_READS) {
            self.afford_dirty = PlayerSet::ALL;
        }
        self.mark_sba(&ev);
        self.dispatch(&ev);
        // LKI kept only for a possible leave-trigger that didn't trigger is dropped now.
        if self.lki.iter().any(|l| l.refs == 0) {
            self.p_lki(|l| l.retain(|x| x.refs > 0));
        }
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
            Event::ZoneChanged { new, .. } if self.get(new).is_some_and(|o| o.card.0 == u32::MAX) => {
                self.p_sba(|s| s.objects.push(new)) // 704.5d candidate: a token left the battlefield
            }
            Event::EffectCreated { affected, .. } => self.p_sba(|s| s.objects.push(affected)),
            _ => {}
        }
    }

    /// Trigger dispatch (603.2): O(listeners for this event kind), plus the look-back listeners
    /// of the object that just left the battlefield (603.10a).
    fn dispatch(&mut self, ev: &Event) {
        let k = ev.kind();
        let lookback = core::mem::take(&mut self.lookback);
        let Event::ZoneChanged { old, new, from, to, .. } = *ev else {
            debug_assert!(self.listeners[k as usize].is_empty(), "only zone-change triggers exist");
            return;
        };
        let mut fired: Vec<PendingTrigger> = Vec::new();
        if to == ZoneKind::Battlefield {
            // 603.6a: enters-the-battlefield abilities of the entering object itself.
            for l in &self.listeners[k as usize] {
                if l.when == 0 && l.source == new {
                    let Some(o) = self.get(new) else { continue };
                    fired.push(PendingTrigger {
                        source: new,
                        def: o.def,
                        ability: l.ability,
                        controller: o.controller,
                    });
                }
            }
        }
        if from == ZoneKind::Battlefield && to == ZoneKind::Graveyard {
            // 700.4: "dies" = put into a graveyard from the battlefield. The controller is the
            // one the source had as it last existed (LKI).
            for lb in &lookback {
                if lb.l.when == 1 && lb.l.source == old {
                    fired.push(PendingTrigger {
                        source: old,
                        def: lb.def,
                        ability: lb.l.ability,
                        controller: lb.controller,
                    });
                }
            }
        }
        fired.sort_by_key(|t| (t.source, t.ability));
        for t in fired {
            self.add_ref(t.source);
            self.p_triggers(|v| v.push(t));
        }
    }

    /// Take a reference to an object, live or known only through LKI.
    fn add_ref(&mut self, id: ObjectId) {
        if self.is_live(id) {
            let r = self.refs[id.slot as usize] + 1;
            self.p_refs(id.slot, r);
        } else if let Some(i) = self.lki.iter().position(|l| l.id == id) {
            self.p_lki(|l| l[i].refs += 1);
        }
    }

    fn release_ref(&mut self, id: ObjectId) {
        if self.is_live(id) {
            let r = self.refs[id.slot as usize].saturating_sub(1);
            self.p_refs(id.slot, r);
        } else if let Some(i) = self.lki.iter().position(|l| l.id == id) {
            self.p_lki(|l| {
                l[i].refs -= 1;
                if l[i].refs == 0 {
                    l.remove(i);
                }
            });
        }
    }

    // ---------------------------------------------------------------------------------------
    // Setup

    /// Create a card in its owner's library (game setup, before `GameStarted`).
    pub fn setup_card(&mut self, db: &CardDb, def: CardId, card: CardInstanceId, owner: PlayerId) {
        let obj = Object {
            def,
            face: 0,
            ability: NOT_ABILITY,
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
        if self.regen.iter().any(|r| r.0 == id) || self.no_regen.contains(&id) {
            self.p_regen(|r, n| {
                r.retain(|x| x.0 != id);
                n.retain(|x| *x != id);
            });
        }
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
        // Capture leave-the-battlefield listeners before the object is gone (603.10a).
        let mut has_leave_listener = false;
        if o.zone == ZoneKind::Battlefield {
            for l in &self.listeners[EventKind::ZoneChanged as usize] {
                if l.source == id && l.when == 1 {
                    self.lookback.push(LookBack { l: *l, def: o.def, controller: o.controller });
                    has_leave_listener = true;
                }
            }
        }
        let refs = self.refs[id.slot as usize];
        if refs > 0 || has_leave_listener {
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
            self.p_cold_alloc(Cold { targets: alloc::vec![None; n], source: None })
        } else {
            NONE
        };
        // 614.1c/d: "enters tapped" (checked as the permanent would enter).
        let enters_tapped = zone == ZoneKind::Battlefield
            && match &db.info(o.def).enters_tapped {
                crate::db::EntersTapped::No => false,
                crate::db::EntersTapped::Yes => true,
                crate::db::EntersTapped::UnlessYouControl(sel) => !self.battlefield.iter().any(|&p| {
                    crate::select::matches(self, db, sel, TargetRef::Object(p), controller)
                        && self.get(p).is_some_and(|x| x.controller == controller)
                }),
            };
        let new_obj = Object {
            def: o.def,
            face: o.face,
            ability: NOT_ABILITY,
            card: o.card,
            owner: o.owner,
            controller,
            zone,
            status: if enters_tapped { status::TAPPED } else { 0 },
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
            let redacted =
                Event::ZoneChanged { old: ObjectId::HIDDEN, new: ObjectId::HIDDEN, from: o.zone, to: zone, cause };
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
    pub fn ev_damage(&mut self, db: &CardDb, source: ObjectId, to: TargetRef, amount: u32, combat: bool) {
        if amount == 0 {
            return;
        }
        // 615: prevention shields, found through the replacement index (§5.5). Each applies once
        // to the event (614.5). Fixed-amount prevention effects commute, so their order (616.1)
        // can't change the result and no choice is asked.
        let mut prevent = 0u32;
        for l in &self.replacements[EventKind::DamageDealt as usize] {
            let Some(src) = self.get(l.source) else { continue };
            let shield = &db.info(src.def).shields[l.ability as usize];
            if crate::select::matches(self, db, &shield.to, to, src.controller) {
                prevent = prevent.saturating_add(shield.n);
            }
        }
        // 702.16e: damage from a source with a quality the recipient has protection from.
        let src = self.chars_or_lki(source);
        if let (TargetRef::Object(o), Some((sc, _))) = (to, src)
            && let Some(rc) = self.chars(o)
        {
            let from_color = rc.protection & sc.colors.0 & 0x1f != 0;
            let from_creatures = rc.protection & crate::chars::prot::CREATURES != 0 && sc.is(CardType::Creature);
            if from_color || from_creatures {
                prevent = u32::MAX;
            }
        }
        let prevented = prevent.min(amount);
        if prevented > 0 {
            self.commit(Event::DamagePrevented { source, to, amount: prevented }, Visibility::Public);
        }
        let amount = amount - prevented;
        if amount == 0 {
            return;
        }
        let ev = Event::DamageDealt { source, to, amount, combat };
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
                let deathtouch = src.is_some_and(|(c, _)| c.has(crate::chars::kw::DEATHTOUCH));
                self.p_obj(o, |x| {
                    x.damage = x.damage.saturating_add(amount);
                    if deathtouch {
                        x.status |= status::DEATHTOUCHED;
                    }
                });
            }
        }
        self.commit(ev, Visibility::Public);
        // 120.3f / 702.15b: lifelink is part of the damage event.
        if let Some((c, controller)) = src
            && c.has(crate::chars::kw::LIFELINK)
        {
            self.ev_life(controller, amount.min(i32::MAX as u32) as i32);
        }
    }

    /// SBA bookkeeping: forget "dealt deathtouch damage" once SBAs have looked at it (704.5h).
    pub fn clear_deathtouched(&mut self, o: ObjectId) {
        if self.get(o).is_some_and(|x| x.status & status::DEATHTOUCHED != 0) {
            self.p_obj(o, |x| x.status &= !status::DEATHTOUCHED);
        }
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
        let card = self.get(source).map_or(CardId(u32::MAX), |o| o.def);
        self.commit(Event::ManaAdded { player: p, mana: kind, source, card }, Visibility::Public);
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
            && self.is_live(t)
        {
            let r = self.refs[t.slot as usize] + 1;
            self.p_refs(t.slot, r);
        }
        self.commit(Event::TargetChosen { spell, slot, target }, Visibility::Public);
    }

    /// Drop the references a stack object holds on its targets and source.
    fn release_targets(&mut self, spell: ObjectId) {
        let Some(c) = self.cold(spell).cloned() else { return };
        for t in c.targets.into_iter().flatten() {
            if let TargetRef::Object(t) = t {
                self.release_ref(t);
            }
        }
        if let Some(src) = c.source {
            self.release_ref(src);
        }
    }

    /// 603.3: put a pending triggered ability on the stack. Its reference to the source moves
    /// from the pending list to the stack object.
    pub fn ev_trigger_to_stack(&mut self, db: &CardDb, i: usize) -> Option<ObjectId> {
        if i >= self.triggers.len() {
            return None;
        }
        let t = self.p_triggers(|v| v.remove(i));
        let timestamp = self.p_next_timestamp();
        let cold = self.p_cold_alloc(Cold { targets: Vec::new(), source: Some(t.source) });
        let obj = Object {
            def: t.def,
            face: 0,
            ability: t.ability,
            card: CardInstanceId(u32::MAX),
            owner: t.controller,
            controller: t.controller,
            zone: ZoneKind::Stack,
            status: 0,
            damage: 0,
            timestamp,
            control_since: self.turn.number,
            counters: NONE,
            cold,
            known_to: PlayerSet::ALL,
        };
        let id = self.p_alloc(obj);
        self.rederive(db, id.slot);
        self.p_zone_push(Loc::Stack, id);
        self.commit(Event::AbilityTriggered { ability: id, source: t.source, card: t.def }, Visibility::Public);
        Some(id)
    }

    /// An ability leaves the stack and ceases to exist.
    pub fn ev_ability_removed(&mut self, db: &CardDb, id: ObjectId) {
        if self.leave_zone(db, id).is_some() {
            self.commit(Event::AbilityRemoved { ability: id }, Visibility::Public);
        }
    }

    /// 701.8: destroy a permanent (moved to its owner's graveyard). Indestructible permanents
    /// can't be destroyed (702.12b).
    pub fn ev_destroy(&mut self, db: &CardDb, o: ObjectId) -> Option<ObjectId> {
        if self.chars(o).is_some_and(|c| c.has(crate::chars::kw::INDESTRUCTIBLE)) {
            return None;
        }
        if self.get(o).is_none_or(|x| x.zone != ZoneKind::Battlefield) {
            return None;
        }
        // 701.19a: a regeneration shield replaces the destruction (unless 701.19c applies).
        if !self.no_regen.contains(&o)
            && let Some(i) = self.regen.iter().position(|r| r.0 == o)
        {
            self.p_regen(|r, _| {
                r[i].1 -= 1;
                if r[i].1 == 0 {
                    r.remove(i);
                }
            });
            self.p_obj(o, |x| {
                x.damage = 0;
                x.status &= !status::DEATHTOUCHED;
            });
            self.ev_tap(o);
            if self.combat.attackers.iter().any(|a| a.0 == o) || self.combat.blocks.iter().any(|b| b.0 == o) {
                self.p_combat(|c| {
                    c.attackers.retain(|a| a.0 != o);
                    c.blocks.retain(|b| b.0 != o);
                });
            }
            self.commit(Event::Regenerated { obj: o }, Visibility::Public);
            return None;
        }
        self.ev_move(db, o, Dest::Graveyard, MoveCause::Destroyed)
    }

    /// 701.19a: add a regeneration shield.
    pub fn ev_regen_shield(&mut self, o: ObjectId) {
        if self.get(o).is_none_or(|x| x.zone != ZoneKind::Battlefield) {
            return;
        }
        self.p_regen(|r, _| match r.iter_mut().find(|x| x.0 == o) {
            Some(x) => x.1 += 1,
            None => r.push((o, 1)),
        });
    }

    /// 701.19c: "can't be regenerated this turn".
    pub fn ev_no_regen(&mut self, o: ObjectId) {
        if self.is_live(o) && !self.no_regen.contains(&o) {
            self.p_regen(|_, n| n.push(o));
        }
    }

    /// 701.7 / 111: create `n` tokens of `def` under `controller`'s control.
    pub fn ev_create_tokens(&mut self, db: &CardDb, def: CardId, controller: PlayerId, n: u32) {
        for _ in 0..n {
            let timestamp = self.p_next_timestamp();
            let obj = Object {
                def,
                face: 0,
                ability: NOT_ABILITY,
                card: CardInstanceId(u32::MAX),
                owner: controller, // 111.2
                controller,
                zone: ZoneKind::Battlefield,
                status: 0,
                damage: 0,
                timestamp,
                control_since: self.turn.number,
                counters: NONE,
                cold: NONE,
                known_to: PlayerSet::ALL,
            };
            let id = self.p_alloc(obj);
            self.p_bf_push(id);
            self.rederive(db, id.slot);
            self.p_sba(|s| s.objects.push(id));
            self.commit(Event::TokenCreated { obj: id, controller }, Visibility::Public);
        }
    }

    /// 704.5d: a token outside the battlefield ceases to exist.
    pub fn ev_cease(&mut self, db: &CardDb, o: ObjectId) {
        if self.leave_zone(db, o).is_some() {
            self.commit(Event::Ceased { obj: o }, Visibility::Public);
        }
    }

    /// 602.2a: create an activated ability on the stack. It references its source (for LKI).
    pub fn ev_activation_begins(
        &mut self,
        db: &CardDb,
        source: ObjectId,
        idx: u16,
        controller: PlayerId,
    ) -> Option<ObjectId> {
        let def = self.get(source)?.def;
        let n = db.info(def).activated.get(idx as usize)?.prog.targets.len();
        let timestamp = self.p_next_timestamp();
        let cold = self.p_cold_alloc(Cold { targets: alloc::vec![None; n], source: Some(source) });
        let obj = Object {
            def,
            face: 0,
            ability: ACTIVATED | idx,
            card: CardInstanceId(u32::MAX),
            owner: controller,
            controller,
            zone: ZoneKind::Stack,
            status: 0,
            damage: 0,
            timestamp,
            control_since: self.turn.number,
            counters: NONE,
            cold,
            known_to: PlayerSet::ALL,
        };
        let id = self.p_alloc(obj);
        self.rederive(db, id.slot);
        self.p_zone_push(Loc::Stack, id);
        self.add_ref(source);
        Some(id)
    }

    pub fn ev_ability_activated(&mut self, player: PlayerId, ability: ObjectId) {
        let source = self.cold(ability).and_then(|c| c.source).unwrap_or(ObjectId::HIDDEN);
        let card = self.get(ability).map_or(CardId(u32::MAX), |o| o.def);
        self.commit(Event::AbilityActivated { player, ability, source, card }, Visibility::Public);
    }

    /// 611.2a/c: a resolving spell creates an "until end of turn" effect on one object, with its
    /// affected set locked in. The layer follows from the modification (613).
    pub fn ev_until_eot(
        &mut self,
        db: &CardDb,
        source: ObjectId,
        target: ObjectId,
        modification: tcg_ir::Modification,
    ) {
        if self.get(target).is_none_or(|o| o.zone != ZoneKind::Battlefield) {
            return;
        }
        let timestamp = self.p_next_timestamp();
        let e = ContinuousEffect {
            timestamp,
            source,
            affected: alloc::vec![target],
            modification,
            until_end_of_turn: true,
        };
        self.p_effects(|v| v.push(e));
        self.rederive(db, target.slot);
        self.commit(Event::EffectCreated { source, affected: target }, Visibility::Public);
    }

    /// 514.2: "until end of turn" effects end.
    pub fn ev_end_eot_effects(&mut self, db: &CardDb) {
        if !self.regen.is_empty() || !self.no_regen.is_empty() {
            self.p_regen(|r, n| {
                r.clear();
                n.clear();
            });
        }
        if !self.effects.iter().any(|e| e.until_end_of_turn) {
            return;
        }
        let affected: Vec<ObjectId> =
            self.effects.iter().filter(|e| e.until_end_of_turn).flat_map(|e| e.affected.iter().copied()).collect();
        self.p_effects(|v| v.retain(|e| !e.until_end_of_turn));
        for o in affected {
            if self.is_live(o) {
                self.rederive(db, o.slot);
                self.p_sba(|s| s.objects.push(o));
            }
        }
        self.commit(Event::EffectsEnded, Visibility::Public);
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

    /// 702.4b: this is the first of two combat damage steps; remember who had first/double strike
    /// and add the second step to the TurnPlan.
    pub fn first_strike_step(&mut self, had: Vec<ObjectId>) {
        self.p_combat(|c| c.first_strike = Some(had));
        self.plan_insert_next(Step::CombatDamage);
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
    pub fn refresh_afford(&mut self, db: &CardDb, p: PlayerId) {
        if !self.afford_dirty.contains(p) {
            return;
        }
        self.afford[p.index()] = crate::abilities::profile(self, db, p, None);
        self.afford_dirty = PlayerSet(self.afford_dirty.0 & !PlayerSet::only(p).0);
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
