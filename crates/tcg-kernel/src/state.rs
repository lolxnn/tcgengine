//! Base game state (v0.5 §5.1) and its only writer, [`State::apply`] (P6). Fields are private
//! to this module; everything else reads through accessors.
//!
//! The undo journal (v0.5 §5.2) keeps, per open scope, a copy of the rules state; rolling back
//! restores it exactly. This is the coarse form v0.5 Q3 asks for first; it gets an
//! O(changes) refinement only if a benchmark shows the need. K1 opens no scopes outside tests
//! (casting is K2). Known K2 item: 734 doesn't un-reveal, so knowledge revealed inside a scope
//! must survive rollback (v0.5 §6); it is kept per object here, which is enough while nothing
//! is revealed inside a scope.

use alloc::vec::Vec;

use tcg_base::{Arena, Canon, Pcg64, Sink};

use crate::db::{CardDb, CardId};
use crate::event::{Cause, DamageTarget, Event, EventEnv, LogEntry, LossReason, Position, Visibility};
use crate::ids::{BatchId, EventId, ObjectId, PlayerId, PlayerSet};
use crate::protocol::Outcome;
use crate::setup::{Limit, Limits};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command,
}

impl Zone {
    /// 400.2
    pub fn is_public(self) -> bool {
        !matches!(self, Zone::Library | Zone::Hand)
    }
}

/// Steps of a turn (500.1), in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    PrecombatMain,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage,
    EndOfCombat,
    PostcombatMain,
    End,
    Cleanup,
}

impl Step {
    pub const TURN: [Step; 12] = [
        Step::Untap,
        Step::Upkeep,
        Step::Draw,
        Step::PrecombatMain,
        Step::BeginningOfCombat,
        Step::DeclareAttackers,
        Step::DeclareBlockers,
        Step::CombatDamage,
        Step::EndOfCombat,
        Step::PostcombatMain,
        Step::End,
        Step::Cleanup,
    ];

    pub fn is_main(self) -> bool {
        matches!(self, Step::PrecombatMain | Step::PostcombatMain)
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Object {
    pub card: CardId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub zone: Zone,
    pub tapped: bool,
    pub damage: u32,
    /// 613.7d
    pub timestamp: u64,
    /// Turn number at which the current controller gained control (302.6); 0 = before the game.
    pub control_turn: u32,
    /// Players who know which card this is (P8).
    pub known_to: PlayerSet,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Player {
    pub life: i64,
    /// Top of library is the last element.
    pub library: Vec<ObjectId>,
    pub hand: Vec<ObjectId>,
    /// Top is the last element.
    pub graveyard: Vec<ObjectId>,
    pub lost: Option<LossReason>,
    /// 704.5b
    pub drew_from_empty: bool,
    pub lands_played: u32,
    pub mulligans: u32,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Combat {
    pub attackers: Vec<(ObjectId, PlayerId)>,
    /// (blocker, attacker)
    pub blocks: Vec<(ObjectId, ObjectId)>,
    /// 509.1h: attackers that became blocked stay blocked.
    pub blocked: Vec<ObjectId>,
}

/// The rules state: everything that is hashed, snapshotted and rolled back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Core {
    objects: Arena<Object>,
    players: Vec<Player>,
    /// In the order permanents entered.
    battlefield: Vec<ObjectId>,
    exile: Vec<ObjectId>,
    stack: Vec<ObjectId>,
    turn_number: u32,
    active: PlayerId,
    step: Option<Step>,
    starting: Option<PlayerId>,
    combat: Option<Combat>,
    batches_this_turn: u32,
    rng: Pcg64,
    next_timestamp: u64,
    next_event: u64,
    next_batch: u64,
    outcome: Option<Outcome>,
}

#[derive(Clone, Debug)]
pub(crate) struct State {
    core: Core,
    log: Vec<LogEntry>,
    scopes: Vec<Core>,
    limits: Limits,
}

impl State {
    pub fn new(players: u8, seed: u64, limits: Limits) -> State {
        let player = Player {
            life: 20, // 103.4
            library: Vec::new(),
            hand: Vec::new(),
            graveyard: Vec::new(),
            lost: None,
            drew_from_empty: false,
            lands_played: 0,
            mulligans: 0,
        };
        State {
            core: Core {
                objects: Arena::new(),
                players: (0..players).map(|_| player.clone()).collect(),
                battlefield: Vec::new(),
                exile: Vec::new(),
                stack: Vec::new(),
                turn_number: 0,
                active: PlayerId(0),
                step: None,
                starting: None,
                combat: None,
                batches_this_turn: 0,
                rng: Pcg64::new(u128::from(seed), 0x7463_672d_656e_6769_6e65), // stream: "tcg-engine"
                next_timestamp: 1,
                next_event: 0,
                next_batch: 0,
                outcome: None,
            },
            log: Vec::new(),
            scopes: Vec::new(),
            limits,
        }
    }

    // -----------------------------------------------------------------------------------------
    // Reads

    pub fn object(&self, id: ObjectId) -> Option<&Object> {
        self.core.objects.get(id.0)
    }
    pub fn players(&self) -> u8 {
        self.core.players.len() as u8
    }
    pub fn player(&self, p: PlayerId) -> &Player {
        &self.core.players[p.0 as usize]
    }
    pub fn battlefield(&self) -> &[ObjectId] {
        &self.core.battlefield
    }
    pub fn stack(&self) -> &[ObjectId] {
        &self.core.stack
    }
    pub fn turn_number(&self) -> u32 {
        self.core.turn_number
    }
    pub fn active(&self) -> PlayerId {
        self.core.active
    }
    pub fn step(&self) -> Option<Step> {
        self.core.step
    }
    pub fn starting_player(&self) -> Option<PlayerId> {
        self.core.starting
    }
    pub fn combat(&self) -> Option<&Combat> {
        self.core.combat.as_ref()
    }
    /// 103.1: the player determined to choose who plays first.
    pub fn chooser(&self) -> Option<PlayerId> {
        self.log.iter().rev().find_map(|e| match e.env.event {
            Event::ChooserDetermined { player } => Some(player),
            _ => None,
        })
    }
    pub fn outcome(&self) -> Option<Outcome> {
        self.core.outcome
    }
    pub fn log(&self) -> &[LogEntry] {
        &self.log
    }
    pub fn limits(&self) -> &Limits {
        &self.limits
    }
    pub fn object_count(&self) -> u32 {
        self.core.objects.len()
    }

    /// Players still in the game, in turn order starting with `from`.
    pub fn turn_order_from(&self, from: PlayerId) -> Vec<PlayerId> {
        let n = self.players();
        (0..n).map(|i| PlayerId((from.0 + i) % n)).filter(|p| self.player(*p).lost.is_none()).collect()
    }

    // -----------------------------------------------------------------------------------------
    // Identity for new events and batches

    pub fn new_batch(&mut self) -> BatchId {
        self.core.next_batch += 1;
        BatchId(self.core.next_batch)
    }

    pub fn envelope(&mut self, batch: BatchId, cause: Cause, event: Event) -> EventEnv {
        self.core.next_event += 1;
        let id = EventId(self.core.next_event);
        EventEnv { id, batch, lineage: id, cause, event }
    }

    // -----------------------------------------------------------------------------------------
    // Setup-only writes (before the first event)

    pub fn setup_card(&mut self, card: CardId, owner: PlayerId, zone: Zone) -> Option<ObjectId> {
        let ts = self.timestamp();
        let known_to = if zone.is_public() { PlayerSet::all(self.players()) } else { PlayerSet::EMPTY };
        let id = ObjectId(self.core.objects.insert(Object {
            card,
            owner,
            controller: owner,
            zone,
            tapped: false,
            damage: 0,
            timestamp: ts,
            control_turn: 0,
            known_to,
        })?);
        match zone {
            Zone::Library => self.core.players[owner.0 as usize].library.push(id),
            Zone::Battlefield => self.core.battlefield.push(id),
            _ => unreachable!("setup places cards only in libraries and on the battlefield"),
        }
        Some(id)
    }

    fn timestamp(&mut self) -> u64 {
        let t = self.core.next_timestamp;
        self.core.next_timestamp += 1;
        t
    }

    // -----------------------------------------------------------------------------------------
    // Journal (v0.5 §5.2)

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn open_scope(&mut self) {
        self.scopes.push(self.core.clone());
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn commit_scope(&mut self) {
        self.scopes.pop();
    }

    /// 734: restore the rules state as it was when the scope opened. The log is append-only
    /// (v0.5 §6, Q12): the caller appends a rollback record.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn rollback_scope(&mut self) {
        if let Some(saved) = self.scopes.pop() {
            self.core = saved;
        }
    }

    // -----------------------------------------------------------------------------------------
    // The writer

    /// Counts a batch against `max_batches_per_turn`. Returns the limit if it is reached.
    pub fn count_batch(&mut self) -> Option<Limit> {
        self.core.batches_this_turn += 1;
        (self.core.batches_this_turn > self.limits.max_batches_per_turn).then_some(Limit::BatchesPerTurn)
    }

    /// Apply one event (P6). Fills in what only applying reveals (the drawn card, the new object
    /// of a move), appends it to the log, and returns `Err(limit)` if a limit was reached.
    pub fn apply(&mut self, _db: &CardDb, mut env: EventEnv) -> Result<(), Limit> {
        let mut visibility = Visibility::Public;
        // Owner of a card that moved between hidden zones: only they see which card it was.
        let mut hidden_move: Option<PlayerId> = None;
        match &mut env.event {
            // 103.1: the engine's agreed method is random.
            Event::ChooserDetermined { player } => {
                *player = PlayerId(self.core.rng.below(u64::from(self.players())) as u8)
            }
            Event::StartingPlayer { player } => {
                self.core.starting = Some(*player);
                self.core.active = *player;
            }
            Event::Shuffle { player } => {
                let p = &mut self.core.players[player.0 as usize];
                self.core.rng.shuffle(&mut p.library);
                for id in p.library.clone() {
                    if let Some(o) = self.core.objects.get_mut(id.0) {
                        o.known_to = PlayerSet::EMPTY; // library order is never known (P8)
                    }
                }
            }
            Event::Draw { player, card } => {
                let pl = &mut self.core.players[player.0 as usize];
                match pl.library.last().copied() {
                    None => pl.drew_from_empty = true,
                    Some(top) => {
                        let new = self.relocate(top, Zone::Hand, Position::Top, false)?;
                        *card = Some(new);
                        visibility = Visibility::Private {
                            to: PlayerSet::only(*player),
                            redacted: Event::Draw { player: *player, card: None },
                        };
                    }
                }
            }
            Event::Move { object, card, from, to, position, tapped, new } => {
                let o = self.core.objects.get(object.0).expect("proposed move of a live object");
                *card = Some(o.card);
                *from = o.zone;
                let moved = self.relocate(*object, *to, *position, *tapped)?;
                *new = Some(moved);
                if let Cause::PlayLand = env.cause {
                    let owner = self.core.objects.get(moved.0).map(|o| o.owner).unwrap_or(PlayerId(0));
                    self.core.players[owner.0 as usize].lands_played += 1;
                }
                if !from.is_public() && !to.is_public() {
                    hidden_move = self.core.objects.get(moved.0).map(|o| o.owner);
                }
            }
            Event::Mulligan { player, count } => self.core.players[player.0 as usize].mulligans = *count,
            Event::Tap { object } => self.object_mut(*object).tapped = true,
            Event::Untap { object } => self.object_mut(*object).tapped = false,
            Event::Damage { to, amount, .. } => {
                // 120.3e; damage to a player causes its result event, proposed in the same batch.
                if let DamageTarget::Object(o) = to {
                    let max = self.limits.max_magnitude;
                    let obj = self.object_mut(*o);
                    obj.damage = obj.damage.saturating_add(*amount);
                    if i64::from(obj.damage) > max {
                        return Err(Limit::Magnitude);
                    }
                }
            }
            Event::LifeLoss { player, amount } => {
                let p = &mut self.core.players[player.0 as usize];
                p.life -= i64::from(*amount);
                if p.life.abs() > self.limits.max_magnitude {
                    return Err(Limit::Magnitude);
                }
            }
            Event::DamageRemoved { object } => self.object_mut(*object).damage = 0,
            Event::TurnBegan { player, number } => {
                self.core.turn_number = *number;
                self.core.active = *player;
                self.core.batches_this_turn = 0;
                for p in &mut self.core.players {
                    p.lands_played = 0;
                }
            }
            Event::StepBegan { step } => self.core.step = Some(*step),
            Event::AttackerDeclared { attacker, defender } => {
                self.core.combat.get_or_insert_with(Combat::default).attackers.push((*attacker, *defender));
            }
            Event::BlockerDeclared { blocker, attacker } => {
                let c = self.core.combat.get_or_insert_with(Combat::default);
                c.blocks.push((*blocker, *attacker));
                if !c.blocked.contains(attacker) {
                    c.blocked.push(*attacker);
                }
            }
            Event::CombatEnded => self.core.combat = None,
            Event::LoseGame { player, reason } => {
                let p = &mut self.core.players[player.0 as usize];
                p.lost = Some(*reason);
                p.drew_from_empty = false; // K4 (Forbid on losing) needs a per-check reset here.
            }
            Event::GameOver { outcome } => self.core.outcome = Some(*outcome),
        }
        if let Some(owner) = hidden_move {
            let mut redacted = env.event.clone();
            if let Event::Move { card, .. } = &mut redacted {
                *card = None;
            }
            visibility = Visibility::Private { to: PlayerSet::only(owner), redacted };
        }
        self.log.push(LogEntry { env, visibility });
        Ok(())
    }

    /// Kernel bookkeeping outside events: the game ended on a limit.
    pub fn end_on_limit(&mut self, limit: Limit) {
        if self.core.outcome.is_none() {
            let outcome = Outcome::LimitDraw { limit, turn: self.core.turn_number };
            self.core.outcome = Some(outcome);
            let batch = self.new_batch();
            let env = self.envelope(batch, Cause::Procedure, Event::GameOver { outcome });
            self.log.push(LogEntry { env, visibility: Visibility::Public });
        }
    }

    fn object_mut(&mut self, id: ObjectId) -> &mut Object {
        self.core.objects.get_mut(id.0).expect("event on a live object")
    }

    /// 400.7: the object leaves its zone and a new object enters `to`.
    fn relocate(&mut self, id: ObjectId, to: Zone, position: Position, tapped: bool) -> Result<ObjectId, Limit> {
        let old = self.core.objects.remove(id.0).expect("relocate a live object");
        let list = match old.zone {
            Zone::Library => &mut self.core.players[old.owner.0 as usize].library,
            Zone::Hand => &mut self.core.players[old.owner.0 as usize].hand,
            Zone::Graveyard => &mut self.core.players[old.owner.0 as usize].graveyard,
            Zone::Battlefield => &mut self.core.battlefield,
            Zone::Exile => &mut self.core.exile,
            Zone::Stack => &mut self.core.stack,
            Zone::Command => unreachable!("no command zone objects in K1"),
        };
        list.retain(|&x| x != id);
        let ts = self.timestamp();
        let all = PlayerSet::all(self.players());
        let known_to = match to {
            z if z.is_public() => all,
            Zone::Hand => PlayerSet::only(old.owner),
            _ => PlayerSet::EMPTY,
        };
        // 110.2a: a permanent enters under the control of the player who put it there; in K1
        // that is always its owner (playing a land, setup).
        let new = Object {
            card: old.card,
            owner: old.owner,
            controller: old.owner,
            zone: to,
            tapped: tapped && to == Zone::Battlefield,
            damage: 0,
            timestamp: ts,
            control_turn: self.core.turn_number,
            known_to,
        };
        if self.core.objects.len() >= self.limits.max_objects {
            return Err(Limit::Objects);
        }
        let new_id = ObjectId(self.core.objects.insert(new).ok_or(Limit::Objects)?);
        let owner = old.owner.0 as usize;
        let list = match to {
            Zone::Library => &mut self.core.players[owner].library,
            Zone::Hand => &mut self.core.players[owner].hand,
            Zone::Graveyard => &mut self.core.players[owner].graveyard,
            Zone::Battlefield => &mut self.core.battlefield,
            Zone::Exile => &mut self.core.exile,
            Zone::Stack => &mut self.core.stack,
            Zone::Command => unreachable!("no command zone objects in K1"),
        };
        match position {
            Position::Top => list.push(new_id),
            Position::Bottom => list.insert(0, new_id),
        }
        Ok(new_id)
    }

    // -----------------------------------------------------------------------------------------
    // Hashing

    /// Canonical encoding of the rules state. `knowledge` includes who knows which hidden card.
    pub fn encode<S: Sink>(&self, s: &mut S, knowledge: bool) {
        let c = &self.core;
        s.len(c.objects.len() as usize);
        for (id, o) in c.objects.iter() {
            id.canon(s);
            o.card.canon(s);
            o.owner.canon(s);
            o.controller.canon(s);
            s.u8(o.zone as u8);
            s.bool(o.tapped);
            s.u32(o.damage);
            s.u64(o.timestamp);
            s.u32(o.control_turn);
            if knowledge {
                o.known_to.canon(s);
            }
        }
        s.len(c.players.len());
        for p in &c.players {
            s.i64(p.life);
            for zone in [&p.library, &p.hand, &p.graveyard] {
                s.len(zone.len());
                for id in zone {
                    id.canon(s);
                }
            }
            s.u8(p.lost.map_or(0, |r| r as u8 + 1));
            s.bool(p.drew_from_empty);
            s.u32(p.lands_played);
            s.u32(p.mulligans);
        }
        for zone in [&c.battlefield, &c.exile, &c.stack] {
            s.len(zone.len());
            for id in zone {
                id.canon(s);
            }
        }
        s.u32(c.turn_number);
        c.active.canon(s);
        s.u8(c.step.map_or(0, |st| st as u8 + 1));
        c.starting.canon(s);
        match &c.combat {
            None => s.u8(0),
            Some(cb) => {
                s.u8(1);
                s.len(cb.attackers.len());
                for (a, d) in &cb.attackers {
                    a.canon(s);
                    d.canon(s);
                }
                s.len(cb.blocks.len());
                for (b, a) in &cb.blocks {
                    b.canon(s);
                    a.canon(s);
                }
                s.len(cb.blocked.len());
                for a in &cb.blocked {
                    a.canon(s);
                }
            }
        }
        s.u32(c.batches_this_turn);
        c.rng.canon(s);
        s.u64(c.next_timestamp);
        s.u64(c.next_event);
        s.u64(c.next_batch);
        s.u8(match c.outcome {
            None => 0,
            Some(Outcome::Win(_)) => 1,
            Some(Outcome::Draw) => 2,
            Some(Outcome::LimitDraw { .. }) => 3,
        });
    }
}
