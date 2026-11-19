//! Base game state (v0.5 §5.1) and its only writer, [`State::apply`] (P6). Fields are private
//! to this module; everything else reads through accessors.
//!
//! The undo journal (v0.5 §5.2) keeps, per open scope, a copy of the rules state; rolling back
//! restores it exactly. This is the coarse form v0.5 Q3 asks for first. 734 doesn't un-reveal
//! (v0.5 §6, Q12): cards that entered a public zone inside a scope stay known to everyone after a
//! rollback, tracked by physical card (`instance`).

use alloc::string::String;
use alloc::vec::Vec;

use tcg_base::{Arena, Canon, Pcg64, Sink};

use crate::db::{CardDb, CardId};
use crate::event::{Cause, DamageTarget, Event, EventEnv, LogEntry, LossReason, Position, Visibility};
use crate::ids::{BatchId, EventId, ObjectId, PlayerId, PlayerSet};
use crate::interp::Ctx;
use crate::protocol::{Outcome, TargetChoice};
use crate::setup::{Limit, Limits};
use crate::value::Value;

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

/// Physical-card identity of abilities on the stack (they aren't cards).
pub(crate) const NO_INSTANCE: u32 = u32::MAX;

#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Object {
    pub card: CardId,
    /// The physical card; constant across zone changes (`NO_INSTANCE` for abilities).
    pub instance: u32,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub zone: Zone,
    pub tapped: bool,
    pub damage: u32,
    /// 613.7d
    pub timestamp: u64,
    /// Turn number at which the current controller gained control (302.6); 0 = before the game.
    pub control_turn: u32,
    /// 303.4, 301.5: the object this Aura or Equipment is attached to.
    pub attached: Option<ObjectId>,
    /// 122.1: counters by kind, sorted by kind.
    pub counters: Vec<(String, u32)>,
    /// 111.1
    pub token: bool,
    /// 114.1: an emblem, a marker in the command zone (not a card).
    pub emblem: bool,
    /// 702.2b: dealt damage by a deathtouch source since damage was last removed.
    pub deathtouched: bool,
    /// Players who know which card this is (P8).
    pub known_to: PlayerSet,
    /// 406.3, 708: face down (no characteristics; only `known_to` may look at it).
    pub face_down: bool,
    /// 712.6d, 701.27h: a double-faced permanent with its back face up.
    pub transformed: bool,
    /// 701.27g: the timestamp it last transformed at (0: never).
    pub transformed_at: u64,
    /// 111.3, 707.2: a token's power and toughness set by the effect that created it ("an X/X
    /// token"): part of its copiable values, instead of its definition's.
    pub base_pt: Option<(i32, i32)>,
    /// 303.4: the player this Aura is attached to ("Enchant player").
    pub attached_player: Option<PlayerId>,
}

/// What a spell or ability on the stack carries besides its card (v0.5 §5.7.2, S14).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct StackData {
    /// For an activated ability: (source object, ability index). `None` for a spell.
    pub ability: Option<(ObjectId, u16)>,
    pub targets: Vec<Option<TargetChoice>>,
    /// Header bindings (targets, cost results), by binding slot.
    pub env: Vec<Value>,
    /// S4: a "for as long as" condition of its effect failed while it was on the stack.
    pub watch_failed: bool,
    /// 107.3, 601.2b: the value chosen for X.
    pub x: u32,
    /// A delayed trigger's program (603.7).
    pub program: Option<alloc::sync::Arc<tcg_ir::Program>>,
    /// 702.34a: cast with flashback (exiled instead of going anywhere else).
    pub flashback: bool,
}

/// A triggered ability waiting to be put on the stack (603.3), with the bindings its pattern made.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct PendingTrigger {
    pub source: ObjectId,
    pub card: CardId,
    pub ability: u16,
    pub controller: PlayerId,
    pub env: Vec<Value>,
    /// A delayed trigger's program (603.7).
    pub program: Option<alloc::sync::Arc<tcg_ir::Program>>,
}

/// 603.7: a delayed triggered ability waiting for its event.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct DelayedTrigger {
    pub id: u32,
    pub source: ObjectId,
    pub controller: PlayerId,
    pub pattern: tcg_ir::EventPattern,
    pub once: bool,
    pub this_turn: bool,
    pub program: alloc::sync::Arc<tcg_ir::Program>,
    pub env: Vec<Value>,
}

/// A recorded continuous effect (611.2): its rules, and the sets they affect, fixed when it began
/// (611.2c).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct RecordedEffect {
    pub id: u32,
    /// 613.7b
    pub timestamp: u64,
    pub ctx: Ctx,
    pub duration: tcg_ir::Duration,
    pub rules: Vec<tcg_ir::Rule>,
    pub sets: Vec<Vec<ObjectId>>,
    pub players: Vec<Vec<PlayerId>>,
    /// The program's bindings when the effect began (611.2d: values fixed then).
    pub env: Vec<crate::value::Value>,
    /// A delayed-start duration has begun.
    pub started: bool,
    /// 615.7: damage a prevention shield has already prevented.
    pub used: u32,
    /// 611.2d: X as it was when the effect began.
    pub x: u32,
    /// 611.2c: the arguments of its grants, per (rule, modification, object), fixed when it
    /// began.
    pub grant_args: Vec<(u32, u32, ObjectId, Vec<crate::value::Value>)>,
    /// 614.12a: created as this object entered: its sets follow it onto the battlefield.
    pub follows: Option<ObjectId>,
}

/// 106.6: what restricted mana may be spent on: spells matching `only`, or abilities whose
/// source matches it, evaluated for the mana ability's source and controller.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Restriction {
    pub only: tcg_ir::Pred,
    pub this: ObjectId,
    pub you: PlayerId,
}

/// Last known information (608.2h) of an object that left the battlefield or the stack.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Lki {
    pub card: CardId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub mana_value: u32,
    /// What was attached to it (Auras, Equipment) when it left (Kemba, Kha Regent).
    pub attachments: Vec<ObjectId>,
    /// What it was attached to when it left (it became unattached from it).
    pub attached_to: Option<ObjectId>,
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
    /// 106.4: mana by color, W U B R G C.
    pub pool: [u32; 6],
    /// 106.6: mana with a spending restriction: a color (W U B R G C = 0..5) per unit.
    pub restricted: Vec<(u8, Restriction)>,
    /// 122.1: counters on the player (poison, 122.1f), by kind, sorted.
    pub counters: Vec<(alloc::string::String, u32)>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct Combat {
    pub attackers: Vec<(ObjectId, PlayerId)>,
    /// (blocker, attacker)
    pub blocks: Vec<(ObjectId, ObjectId)>,
    /// 509.1h: attackers that became blocked stay blocked.
    pub blocked: Vec<ObjectId>,
    /// 510.4: the creatures that had first or double strike as the first-strike step began.
    pub first_strike: Option<Vec<ObjectId>>,
    pub second_step: bool,
    /// 508.1b: (attacker, planeswalker it attacks).
    pub at_planeswalker: Vec<(ObjectId, ObjectId)>,
}

/// The rules state: everything that is hashed, snapshotted and rolled back.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Core {
    objects: Arena<Object>,
    players: Vec<Player>,
    /// In the order permanents entered.
    battlefield: Vec<ObjectId>,
    exile: Vec<ObjectId>,
    /// 114: emblems.
    command: Vec<ObjectId>,
    /// Bottom first.
    stack: Vec<ObjectId>,
    stack_data: Vec<(ObjectId, StackData)>,
    /// 725.1c: skipping to the cleanup step.
    ending: bool,
    /// 603.7: delayed triggered abilities.
    delayed: Vec<DelayedTrigger>,
    next_delayed: u32,
    /// 500.11: players who skip their next combat phase; whether this turn's is skipped.
    skip_combat: Vec<PlayerId>,
    skipping_combat: bool,
    /// 724.1: (player, controller, the turn it applies to once it began).
    player_control: Vec<(PlayerId, PlayerId, Option<u32>)>,
    /// 702.26: phased-out permanents (zone battlefield, not in `battlefield`).
    phased: Vec<ObjectId>,
    /// 610.3: (source, exiled object): the object returns when the source leaves the battlefield.
    links: Vec<(ObjectId, ObjectId, bool)>,
    /// Kept for the current turn (bindings never outlive a turn in K2).
    lki: Vec<(ObjectId, Lki)>,
    effects: Vec<RecordedEffect>,
    next_effect: u32,
    /// 603.3: triggered abilities waiting to be put on the stack, in trigger order.
    triggers: Vec<PendingTrigger>,
    /// Turn history (S8, S13): cards drawn and abilities triggered this turn.
    drawn_this_turn: Vec<ObjectId>,
    triggered_this_turn: Vec<(ObjectId, u16)>,
    /// 116.2d: (player, source, static ability) effects a player ignores this turn.
    ignoring: Vec<(PlayerId, ObjectId, u32)>,
    /// 606.3: permanents whose loyalty ability was activated this turn; (source, ability)
    /// activated this turn ("only once each turn").
    loyalty_used: Vec<ObjectId>,
    activated: Vec<(ObjectId, u16)>,
    /// Turn history: (source, object) for damage dealt to objects this turn.
    damage_history: Vec<(ObjectId, ObjectId)>,
    /// Turn history: players dealt damage this turn (bloodthirst).
    damaged_players: Vec<PlayerId>,
    /// 400.7f: (old, new) for zone changes this turn.
    successors: Vec<(ObjectId, ObjectId)>,
    /// 614.12a: what objects remember (as-enters choices).
    memory: Vec<(ObjectId, Value)>,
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
    next_instance: u32,
    outcome: Option<Outcome>,
}

#[derive(Clone, Debug)]
pub(crate) struct State {
    core: Core,
    log: Vec<LogEntry>,
    scopes: Vec<Core>,
    /// Physical cards that entered a public zone inside the open scopes (734 doesn't un-reveal).
    revealed: Vec<u32>,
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
            pool: [0; 6],
            restricted: Vec::new(),
            counters: Vec::new(),
        };
        State {
            core: Core {
                objects: Arena::new(),
                players: (0..players).map(|_| player.clone()).collect(),
                battlefield: Vec::new(),
                exile: Vec::new(),
                command: Vec::new(),
                stack: Vec::new(),
                stack_data: Vec::new(),
                links: Vec::new(),
                phased: Vec::new(),
                ending: false,
                delayed: Vec::new(),
                next_delayed: 0,
                skip_combat: Vec::new(),
                skipping_combat: false,
                player_control: Vec::new(),
                lki: Vec::new(),
                effects: Vec::new(),
                next_effect: 0,
                triggers: Vec::new(),
                drawn_this_turn: Vec::new(),
                triggered_this_turn: Vec::new(),
                ignoring: Vec::new(),
                successors: Vec::new(),
                damaged_players: Vec::new(),
                damage_history: Vec::new(),
                loyalty_used: Vec::new(),
                activated: Vec::new(),
                memory: Vec::new(),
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
                next_instance: 0,
                outcome: None,
            },
            log: Vec::new(),
            scopes: Vec::new(),
            revealed: Vec::new(),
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
    pub fn exile(&self) -> &[ObjectId] {
        &self.core.exile
    }
    pub fn command(&self) -> &[ObjectId] {
        &self.core.command
    }
    pub fn stack(&self) -> &[ObjectId] {
        &self.core.stack
    }
    /// 724.1: the player controlling `p` right now, if any.
    pub fn controlled_by(&self, p: PlayerId) -> Option<PlayerId> {
        let turn = self.core.turn_number;
        self.core.player_control.iter().find(|(x, _, t)| *x == p && *t == Some(turn)).map(|(_, c, _)| *c)
    }
    pub fn delayed(&self) -> &[DelayedTrigger] {
        &self.core.delayed
    }
    pub fn skipping_combat(&self) -> bool {
        self.core.skipping_combat
    }
    pub fn ending_turn(&self) -> bool {
        self.core.ending
    }
    pub fn phased(&self) -> &[ObjectId] {
        &self.core.phased
    }
    pub fn links(&self) -> &[(ObjectId, ObjectId, bool)] {
        &self.core.links
    }
    pub fn stack_data(&self, id: ObjectId) -> Option<&StackData> {
        self.core.stack_data.iter().find(|(o, _)| *o == id).map(|(_, d)| d)
    }
    pub fn effects(&self) -> &[RecordedEffect] {
        &self.core.effects
    }
    pub fn triggers(&self) -> &[PendingTrigger] {
        &self.core.triggers
    }
    /// 400.7f: the object `id` became by its most recent zone change, if that object still exists.
    pub fn successor(&self, id: ObjectId) -> Option<ObjectId> {
        self.core.successors.iter().rev().find(|(a, _)| *a == id).map(|(_, b)| *b).filter(|b| self.object(*b).is_some())
    }
    pub fn memory(&self, id: ObjectId) -> Option<&Value> {
        self.core.memory.iter().find(|(o, _)| *o == id).map(|(_, v)| v)
    }
    pub fn loyalty_used(&self, o: ObjectId) -> bool {
        self.core.loyalty_used.contains(&o)
    }
    pub fn activated_this_turn(&self, o: ObjectId, ability: u16) -> bool {
        self.core.activated.contains(&(o, ability))
    }
    pub fn dealt_damage(&self, source: ObjectId, to: ObjectId) -> bool {
        self.core.damage_history.contains(&(source, to))
    }
    pub fn damaged_this_turn(&self, p: PlayerId) -> bool {
        self.core.damaged_players.contains(&p)
    }
    pub fn drawn_this_turn(&self, id: ObjectId) -> bool {
        self.core.drawn_this_turn.contains(&id)
    }
    pub fn triggered_this_turn(&self, source: ObjectId, ability: u16) -> bool {
        self.core.triggered_this_turn.contains(&(source, ability))
    }
    /// 608.2h: remember an object's last known information before it leaves (the caller reads the
    /// projection as it was before the batch).
    pub fn remember_lki(&mut self, id: ObjectId, lki: Lki) {
        self.core.lki.push((id, lki));
    }
    pub fn lki(&self, id: ObjectId) -> Option<&Lki> {
        self.core.lki.iter().rev().find(|(o, _)| *o == id).map(|(_, l)| l)
    }
    /// 116.2d: whether a player ignores this static ability's effect this turn.
    pub fn ignores(&self, p: PlayerId, source: ObjectId, ability: u32) -> bool {
        self.core.ignoring.contains(&(p, source, ability))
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
    /// 103.1: the player determined to choose who plays first.
    pub fn chooser(&self) -> Option<PlayerId> {
        self.log.iter().rev().find_map(|e| match e.env.event {
            Event::ChooserDetermined { player } => Some(player),
            _ => None,
        })
    }
    pub fn combat(&self) -> Option<&Combat> {
        self.core.combat.as_ref()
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
    /// Objects that are physical cards (abilities on the stack excluded).
    pub fn card_count(&self) -> u32 {
        // Physical cards: not abilities on the stack, not tokens (111.1), not emblems (114.1).
        self.core.objects.iter().filter(|(_, o)| o.instance != NO_INSTANCE && !o.token && !o.emblem).count() as u32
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

    /// The id of an event that is replaced and never happens: the lineage of its descendants
    /// (614.5, v0.5 §5.3.3).
    pub fn new_lineage(&mut self) -> EventId {
        self.core.next_event += 1;
        EventId(self.core.next_event)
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
        let instance = self.core.next_instance;
        self.core.next_instance += 1;
        let known_to = match zone {
            z if z.is_public() => PlayerSet::all(self.players()),
            Zone::Hand => PlayerSet::only(owner),
            _ => PlayerSet::EMPTY,
        };
        let id = ObjectId(self.core.objects.insert(Object {
            card,
            instance,
            owner,
            controller: owner,
            zone,
            tapped: false,
            damage: 0,
            timestamp: ts,
            control_turn: 0,
            attached: None,
            counters: Vec::new(),
            token: false,
            emblem: false,
            deathtouched: false,
            face_down: false,
            transformed: false,
            transformed_at: 0,
            base_pt: None,
            attached_player: None,
            known_to,
        })?);
        match zone {
            Zone::Library => self.core.players[owner.0 as usize].library.push(id),
            Zone::Battlefield => self.core.battlefield.push(id),
            Zone::Hand => self.core.players[owner.0 as usize].hand.push(id),
            Zone::Graveyard => self.core.players[owner.0 as usize].graveyard.push(id),
            _ => unreachable!("setup places cards in libraries, hands, graveyards and on the battlefield"),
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

    /// Whether an announcement or payment is in progress (734 scopes open).
    pub fn in_scope(&self) -> bool {
        !self.scopes.is_empty()
    }

    pub fn open_scope(&mut self) {
        self.scopes.push(self.core.clone());
    }

    pub fn commit_scope(&mut self) {
        self.scopes.pop();
        if self.scopes.is_empty() {
            self.revealed.clear();
        }
    }

    /// 734: restore the rules state as it was when the scope opened, keeping what players saw.
    /// The log is append-only (v0.5 §6, Q12): a `RolledBack` record is appended.
    pub fn rollback_scope(&mut self) {
        let Some(saved) = self.scopes.pop() else { return };
        self.core = saved;
        let all = PlayerSet::all(self.players());
        let revealed = core::mem::take(&mut self.revealed);
        for (id, _) in self
            .core
            .objects
            .iter()
            .filter(|(_, o)| revealed.contains(&o.instance))
            .map(|(i, o)| (i, o.instance))
            .collect::<Vec<_>>()
        {
            if let Some(o) = self.core.objects.get_mut(id) {
                o.known_to = all;
            }
        }
        if !self.scopes.is_empty() {
            self.revealed = revealed;
        }
        // The record takes no ids from the rules state: rollback restores it exactly.
        let env = EventEnv {
            id: EventId(0),
            batch: BatchId(0),
            lineage: EventId(0),
            cause: Cause::Procedure,
            event: Event::RolledBack,
        };
        self.log.push(LogEntry { env, visibility: Visibility::Public });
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
    pub fn apply(&mut self, db: &CardDb, mut env: EventEnv) -> Result<(), Limit> {
        let mut visibility = Visibility::Public;
        // Owner of a card that moved between hidden zones: only they see which card it was.
        let mut hidden_move: Option<PlayerId> = None;
        let max = self.limits.max_magnitude;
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
                        let new = self.relocate(db, top, Zone::Hand, Position::Top, false, None)?;
                        *card = Some(new);
                        self.core.drawn_this_turn.push(new);
                        visibility = Visibility::Private {
                            to: PlayerSet::only(*player),
                            redacted: alloc::boxed::Box::new(Event::Draw { player: *player, card: None }),
                        };
                    }
                }
            }
            Event::Move { object, card, from, to, position, tapped, controller, new } => {
                let o = self.core.objects.get(object.0).expect("proposed move of a live object");
                // 610.3: a linked object that moves is no longer linked; nor is a leaving source's.
                let gone = *object;
                self.core.links.retain(|(_, x, _)| *x != gone);
                *card = Some(o.card);
                *from = o.zone;
                let moved = self.relocate(db, *object, *to, *position, *tapped, *controller)?;
                *new = Some(moved);
                self.core.successors.push((*object, moved));
                // 614.12a: what was chosen or set up as it entered belongs to the permanent.
                let old = *object;
                if *to == Zone::Battlefield {
                    for m in &mut self.core.memory {
                        if m.0 == old {
                            m.0 = moved;
                        }
                    }
                    // What it linked as it entered (607) stays linked to the permanent.
                    for l in &mut self.core.links {
                        if l.0 == old {
                            l.0 = moved;
                        }
                    }
                    for e in &mut self.core.effects {
                        // Created as it entered, by another source (Essence of the Wild): the
                        // effect still applies to the permanent it became.
                        if e.follows == Some(old) {
                            e.follows = Some(moved);
                            for set in &mut e.sets {
                                for x in set.iter_mut() {
                                    if *x == old {
                                        *x = moved;
                                    }
                                }
                            }
                            for g in &mut e.grant_args {
                                if g.2 == old {
                                    g.2 = moved;
                                }
                            }
                        }
                        if e.ctx.this == old {
                            e.ctx.this = moved;
                            for set in &mut e.sets {
                                for x in set.iter_mut() {
                                    if *x == old {
                                        *x = moved;
                                    }
                                }
                            }
                        }
                    }
                } else {
                    self.core.memory.retain(|(o, _)| *o != old);
                }
                let owner = self.core.objects.get(moved.0).map(|o| o.owner).unwrap_or(PlayerId(0));
                if let Cause::PlayLand = env.cause {
                    self.core.players[owner.0 as usize].lands_played += 1;
                }
                if !from.is_public() && !to.is_public() {
                    hidden_move = Some(owner);
                }
            }
            Event::Mulligan { player, count } => self.core.players[player.0 as usize].mulligans = *count,
            Event::Tap { object } => self.object_mut(*object).tapped = true,
            Event::Untap { object } => self.object_mut(*object).tapped = false,
            Event::Damage { source, to, amount, deathtouch, wither, infect, .. } => {
                if let DamageTarget::Object(o) = to
                    && *amount > 0
                {
                    self.core.damage_history.push((*source, *o));
                }
                // 120.3e; damage to a player causes its result event, proposed in the same batch.
                if let DamageTarget::Player(p) = to
                    && !self.core.damaged_players.contains(p)
                {
                    self.core.damaged_players.push(*p);
                }
                if let DamageTarget::Object(o) = to
                    && let Some(obj) = self.core.objects.get_mut(o.0)
                {
                    // 120.3d, 702.90c: from a source with wither or infect it isn't marked (its
                    // result is -1/-1 counters, a result event).
                    if !(*wither || *infect) {
                        obj.damage = obj.damage.saturating_add(*amount);
                    }
                    obj.deathtouched |= *deathtouch && *amount > 0;
                    if i64::from(obj.damage) > max {
                        return Err(Limit::Magnitude);
                    }
                }
            }
            Event::LifeLoss { player, amount } => {
                let p = &mut self.core.players[player.0 as usize];
                p.life -= i64::from(*amount);
                if p.life.abs() > max {
                    return Err(Limit::Magnitude);
                }
            }
            Event::LifeGain { player, amount } => {
                let p = &mut self.core.players[player.0 as usize];
                p.life += i64::from(*amount);
                if p.life.abs() > max {
                    return Err(Limit::Magnitude);
                }
            }
            Event::DamageRemoved { object } => {
                let o = self.object_mut(*object);
                o.damage = 0;
                o.deathtouched = false;
            }
            Event::TurnBegan { player, number } => {
                self.core.turn_number = *number;
                self.core.active = *player;
                // 500.11: a skipped combat phase is used up by this turn.
                self.core.skipping_combat = match self.core.skip_combat.iter().position(|p| p == player) {
                    Some(i) => {
                        self.core.skip_combat.remove(i);
                        true
                    }
                    None => false,
                };
                // 724.1: control of a player starts with their next turn and ends with it.
                let n = *number;
                let p = *player;
                self.core.player_control.retain(|(_, _, t)| t.is_none_or(|t| t == n));
                for c in &mut self.core.player_control {
                    if c.0 == p && c.2.is_none() {
                        c.2 = Some(n);
                    }
                }
                self.core.batches_this_turn = 0;
                self.core.lki.clear();
                self.core.drawn_this_turn.clear();
                self.core.triggered_this_turn.clear();
                self.core.ignoring.clear();
                self.core.successors.clear();
                self.core.damaged_players.clear();
                self.core.damage_history.clear();
                self.core.loyalty_used.clear();
                self.core.activated.clear();
                for p in &mut self.core.players {
                    p.lands_played = 0;
                }
            }
            Event::StepBegan { step } => {
                self.core.step = Some(*step);
                if *step == Step::Cleanup {
                    self.core.ending = false;
                }
            }
            Event::AttackerDeclared { attacker, defender, planeswalker } => {
                let c = self.core.combat.get_or_insert_with(Combat::default);
                c.attackers.push((*attacker, *defender));
                if let Some(pw) = planeswalker {
                    c.at_planeswalker.push((*attacker, *pw));
                }
            }
            // 509.3c: a trigger point; the blocks themselves are recorded by BlockerDeclared.
            Event::AttackerBlocked { .. } | Event::Blocks { .. } => {}
            Event::BlockerDeclared { blocker, attacker } => {
                let c = self.core.combat.get_or_insert_with(Combat::default);
                c.blocks.push((*blocker, *attacker));
                if !c.blocked.contains(attacker) {
                    c.blocked.push(*attacker);
                }
            }
            Event::CombatEnded => self.core.combat = None,
            Event::RemovedFromCombat { object } => {
                if let Some(c) = self.core.combat.as_mut() {
                    c.attackers.retain(|a| a.0 != *object);
                    c.blocks.retain(|b| b.0 != *object && b.1 != *object);
                }
            }
            Event::CombatDamageStep { first, had } => {
                let c = self.core.combat.get_or_insert_with(Combat::default);
                if *first {
                    c.first_strike = Some(had.clone());
                } else {
                    c.second_step = true;
                }
            }
            Event::AddMana { player, color, amount } => {
                let pool = &mut self.core.players[player.0 as usize].pool;
                pool[*color as usize] = pool[*color as usize].saturating_add(*amount);
                if i64::from(pool[*color as usize]) > max {
                    return Err(Limit::Magnitude);
                }
            }
            Event::SpendMana { player, color } => {
                let pool = &mut self.core.players[player.0 as usize].pool;
                pool[*color as usize] = pool[*color as usize].checked_sub(1).expect("spending mana in the pool");
            }
            Event::PoolEmptied { player } => {
                let p = &mut self.core.players[player.0 as usize];
                p.pool = [0; 6];
                p.restricted.clear();
            }
            Event::AddRestrictedMana { player, color, amount, only } => {
                let r = &mut self.core.players[player.0 as usize].restricted;
                if r.len() as i64 + i64::from(*amount) > max {
                    return Err(Limit::Magnitude);
                }
                r.extend(core::iter::repeat_n((*color, only.clone()), *amount as usize));
            }
            Event::SpendRestricted { player, index } => {
                self.core.players[player.0 as usize].restricted.remove(*index as usize);
            }
            Event::AbilityOnStack { source, card, ability, controller, object, program } => {
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                let ts = self.timestamp();
                let all = PlayerSet::all(self.players());
                let id = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            card: *card,
                            instance: NO_INSTANCE,
                            owner: *controller,
                            controller: *controller,
                            zone: Zone::Stack,
                            tapped: false,
                            damage: 0,
                            timestamp: ts,
                            control_turn: self.core.turn_number,
                            attached: None,
                            counters: Vec::new(),
                            token: false,
                            emblem: false,
                            deathtouched: false,
                            face_down: false,
                            transformed: false,
                            transformed_at: 0,
                            base_pt: None,
                            attached_player: None,
                            known_to: all,
                        })
                        .ok_or(Limit::Objects)?,
                );
                self.core.stack.push(id);
                self.core.stack_data.push((
                    id,
                    StackData { ability: Some((*source, *ability)), program: program.clone(), ..StackData::default() },
                ));
                *object = Some(id);
            }
            Event::AbilityRemoved { object } => {
                self.core.stack.retain(|x| x != object);
                self.core.stack_data.retain(|(x, _)| x != object);
                self.core.objects.remove(object.0);
            }
            // 707.10: the copy has the original's characteristics and choices (S14); it isn't a
            // card (a token-like object that ceases to exist off the stack, 704.5e).
            Event::CopySpell { original, controller, object } => {
                let Some(o) = self.core.objects.get(original.0).cloned() else { return Ok(()) };
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                let ts = self.timestamp();
                let instance = self.core.next_instance;
                self.core.next_instance += 1;
                let id = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            instance,
                            controller: *controller,
                            owner: *controller,
                            timestamp: ts,
                            token: true,
                            emblem: false,
                            deathtouched: false,
                            face_down: false,
                            transformed: false,
                            transformed_at: 0,
                            base_pt: None,
                            attached_player: None,
                            ..o
                        })
                        .ok_or(Limit::Objects)?,
                );
                let data = self.stack_data(*original).cloned().unwrap_or_default();
                self.core.stack.push(id);
                self.core.stack_data.push((id, StackData { flashback: false, ..data }));
                *object = Some(id);
            }
            Event::BecameTarget { object, slot, target } => {
                let d = self.stack_data_mut(*object);
                let i = *slot as usize;
                if d.targets.len() <= i {
                    d.targets.resize(i + 1, None);
                }
                d.targets[i] = Some(*target);
            }
            Event::Bound { object, slot, value } => {
                let d = self.stack_data_mut(*object);
                let i = *slot as usize;
                if d.env.len() <= i {
                    d.env.resize(i + 1, Value::None);
                }
                d.env[i] = value.clone();
            }
            Event::CreateEffect {
                source,
                controller,
                duration,
                rules,
                sets,
                players,
                env,
                x,
                grant_args,
                follows,
                id,
            } => {
                let ts = self.timestamp();
                self.core.next_effect += 1;
                let eid = self.core.next_effect;
                *id = Some(eid);
                self.core.effects.push(RecordedEffect {
                    id: eid,
                    timestamp: ts,
                    ctx: Ctx { this: *source, you: *controller, it: None },
                    duration: duration.clone(),
                    rules: rules.clone(),
                    sets: sets.clone(),
                    players: players.clone(),
                    started: false,
                    used: 0,
                    env: env.clone(),
                    x: *x,
                    grant_args: grant_args.clone(),
                    follows: *follows,
                });
            }
            Event::EndEffect { id } => self.core.effects.retain(|e| e.id != *id),
            Event::ShieldUsed { id, amount } => {
                if let Some(e) = self.core.effects.iter_mut().find(|e| e.id == *id) {
                    e.used = e.used.saturating_add(*amount);
                }
            }
            Event::Ignore { player, source, ability } => self.core.ignoring.push((*player, *source, *ability)),
            Event::EffectStarted { id } => {
                if let Some(e) = self.core.effects.iter_mut().find(|e| e.id == *id) {
                    e.started = true;
                }
            }
            Event::AbilityTriggered { source, card, ability, controller, env, program } => {
                self.core.triggered_this_turn.push((*source, *ability));
                self.core.triggers.push(PendingTrigger {
                    source: *source,
                    card: *card,
                    ability: *ability,
                    controller: *controller,
                    env: env.clone(),
                    program: program.clone(),
                });
            }
            Event::CreateDelayed { source, controller, pattern, once, this_turn, program, env, id } => {
                self.core.next_delayed += 1;
                *id = Some(self.core.next_delayed);
                self.core.delayed.push(DelayedTrigger {
                    id: self.core.next_delayed,
                    source: *source,
                    controller: *controller,
                    pattern: pattern.clone(),
                    once: *once,
                    this_turn: *this_turn,
                    program: program.clone(),
                    env: env.clone(),
                });
            }
            Event::EndDelayed { id } => self.core.delayed.retain(|d| d.id != *id),
            Event::RandomObjects { among, count, chosen } => {
                let mut pool = among.clone();
                chosen.clear();
                while chosen.len() < *count as usize && !pool.is_empty() {
                    let i = self.core.rng.below(pool.len() as u64) as usize;
                    chosen.push(pool.remove(i));
                }
            }
            Event::RandomPlayer { among, chosen } => {
                if !among.is_empty() {
                    *chosen = Some(among[self.core.rng.below(among.len() as u64) as usize]);
                }
            }
            Event::SkipCombat { player } => self.core.skip_combat.push(*player),
            Event::Reveal { objects, to } => {
                for o in objects {
                    if let Some(x) = self.core.objects.get_mut(o.0) {
                        x.known_to = PlayerSet(x.known_to.0 | to.0);
                    }
                }
            }
            Event::Link { source, object, auto } => self.core.links.push((*source, *object, *auto)),
            // 702.26b: treated as though it doesn't exist; no zone change.
            Event::EndTurn => self.core.ending = true,
            Event::CoinFlip { won, .. } => *won = Some(self.core.rng.below(2) == 0),
            // 724.1a: a later effect overwrites an earlier one that hasn't started.
            Event::ControlPlayer { player, controller } => {
                self.core.player_control.retain(|(p, _, t)| !(*p == *player && t.is_none()));
                self.core.player_control.push((*player, *controller, None));
            }
            Event::PhaseOut { object } => {
                self.core.battlefield.retain(|x| x != object);
                self.core.phased.push(*object);
            }
            Event::PhaseIn { object } => {
                self.core.phased.retain(|x| x != object);
                self.core.battlefield.push(*object);
            }
            // 406.3: face down, known only to `known`; 708.8-style: face up, known to everyone.
            Event::TurnFace { object, down, known } => {
                // The card itself, or what it became if it moved earlier in this batch (122.6-style).
                let id =
                    if self.core.objects.get(object.0).is_some() { Some(*object) } else { self.successor(*object) };
                let all = PlayerSet::all(self.players());
                if let Some(id) = id {
                    let o = self.object_mut(id);
                    o.face_down = *down;
                    o.known_to = if *down { *known } else { all };
                }
            }
            // 701.27a, 701.27c, 613.7g: the other face up, the same object, a new timestamp.
            Event::Transform { object } => {
                let ts = self.timestamp();
                let o = self.object_mut(*object);
                o.transformed = !o.transformed;
                o.timestamp = ts;
                o.transformed_at = ts;
            }
            Event::Attach { object, to, .. } => self.object_mut(*object).attached = Some(*to),
            // 303.4, 613.7e: attached to a player, with a new timestamp.
            Event::AttachPlayer { object, to } => {
                let ts = self.timestamp();
                let o = self.object_mut(*object);
                o.attached_player = Some(*to);
                o.timestamp = ts;
            }
            Event::Unattach { object, .. } => self.object_mut(*object).attached = None,
            Event::ChooseX { object, x } => self.stack_data_mut(*object).x = *x,
            Event::LoyaltyActivated { object } => self.core.loyalty_used.push(*object),
            Event::RemoveCounters { object, kind, amount } => {
                if let Some(o) = self.core.objects.get_mut(object.0) {
                    if let Some((_, n)) = o.counters.iter_mut().find(|(k, _)| k == kind) {
                        *n = n.saturating_sub(*amount);
                    }
                    o.counters.retain(|(_, n)| *n > 0);
                }
            }
            Event::Flashback { object } => self.stack_data_mut(*object).flashback = true,
            Event::Remember { object, value } => {
                self.core.memory.retain(|(o, _)| o != object);
                self.core.memory.push((*object, value.clone()));
            }
            // 122.1: counters on a player.
            Event::PutPlayerCounters { player, kind, amount } => {
                let max = self.limits.max_magnitude as u32;
                let p = &mut self.core.players[player.0 as usize];
                match p.counters.iter_mut().find(|(k, _)| k == kind) {
                    Some((_, n)) => *n = n.saturating_add(*amount).min(max),
                    None => {
                        p.counters.push((kind.clone(), *amount));
                        p.counters.sort();
                    }
                }
            }
            // 122.6: counters put on an object entering in the same batch go on what it became.
            Event::PutCounters { object, kind, amount } => {
                let id =
                    if self.core.objects.get(object.0).is_some() { Some(*object) } else { self.successor(*object) };
                if let Some(id) = id {
                    let max = self.limits.max_magnitude;
                    let o = self.object_mut(id);
                    match o.counters.iter_mut().find(|(k, _)| k == kind) {
                        Some((_, n)) => *n = n.saturating_add(*amount).min(max as u32),
                        None => {
                            o.counters.push((kind.clone(), *amount));
                            o.counters.sort();
                        }
                    }
                }
            }
            // 111.1: tokens enter the battlefield under that player's control.
            Event::CreateTokens { card, controller, count, tapped, attacking, pt, created } => {
                let attacking = *attacking;
                for _ in 0..*count {
                    if self.core.objects.len() >= self.limits.max_objects {
                        return Err(Limit::Objects);
                    }
                    let ts = self.timestamp();
                    let instance = self.core.next_instance;
                    self.core.next_instance += 1;
                    let id = ObjectId(
                        self.core
                            .objects
                            .insert(Object {
                                card: *card,
                                instance,
                                owner: *controller,
                                controller: *controller,
                                zone: Zone::Battlefield,
                                tapped: *tapped || attacking.is_some(),
                                damage: 0,
                                timestamp: ts,
                                control_turn: self.core.turn_number,
                                attached: None,
                                counters: Vec::new(),
                                token: true,
                                emblem: false,
                                deathtouched: false,
                                face_down: false,
                                transformed: false,
                                transformed_at: 0,
                                base_pt: *pt,
                                attached_player: None,
                                known_to: PlayerSet::all(self.players()),
                            })
                            .ok_or(Limit::Objects)?,
                    );
                    self.core.battlefield.push(id);
                    created.push(id);
                    if let (Some(p), Some(c)) = (attacking, self.core.combat.as_mut()) {
                        c.attackers.push((id, p));
                    }
                }
            }
            // 114.1: an emblem in its owner's command zone.
            Event::CreateEmblem { card, controller, created } => {
                for _ in 0..1 {
                    if self.core.objects.len() >= self.limits.max_objects {
                        return Err(Limit::Objects);
                    }
                    let ts = self.timestamp();
                    let instance = self.core.next_instance;
                    self.core.next_instance += 1;
                    let id = ObjectId(
                        self.core
                            .objects
                            .insert(Object {
                                card: *card,
                                instance,
                                owner: *controller,
                                controller: *controller,
                                zone: Zone::Command,
                                tapped: false,
                                damage: 0,
                                timestamp: ts,
                                control_turn: self.core.turn_number,
                                attached: None,
                                counters: Vec::new(),
                                token: false,
                                emblem: true,
                                deathtouched: false,
                                face_down: false,
                                transformed: false,
                                transformed_at: 0,
                                base_pt: None,
                                attached_player: None,
                                known_to: PlayerSet::all(self.players()),
                            })
                            .ok_or(Limit::Objects)?,
                    );
                    self.core.command.push(id);
                    created.push(id);
                }
            }
            // 704.5d, 111.7: a token that left the battlefield ceases to exist.
            Event::CeaseToExist { object } => {
                if let Some(o) = self.core.objects.remove(object.0) {
                    let owner = o.owner.0 as usize;
                    let list = match o.zone {
                        Zone::Library => &mut self.core.players[owner].library,
                        Zone::Hand => &mut self.core.players[owner].hand,
                        Zone::Graveyard => &mut self.core.players[owner].graveyard,
                        Zone::Battlefield => &mut self.core.battlefield,
                        Zone::Exile => &mut self.core.exile,
                        Zone::Stack => &mut self.core.stack,
                        Zone::Command => &mut self.core.command,
                    };
                    list.retain(|x| x != object);
                }
            }
            Event::ControlChanged { object, .. } => {
                // 302.6: control since the most recent turn began starts over.
                let turn = self.core.turn_number;
                if let Some(o) = self.core.objects.get_mut(object.0) {
                    o.control_turn = turn;
                }
            }
            Event::WatchFailed { object } => self.stack_data_mut(*object).watch_failed = true,
            Event::TriggerStacked { index } => {
                self.core.triggers.remove(*index as usize);
            }
            // "Only once each turn": the activation is remembered for the turn.
            Event::Activated { ability } => {
                if let Some(a) = self.stack_data(*ability).and_then(|d| d.ability) {
                    self.core.activated.push(a);
                }
            }
            Event::Cast { .. } | Event::RolledBack => {}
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
            visibility = Visibility::Private { to: PlayerSet::only(owner), redacted: alloc::boxed::Box::new(redacted) };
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

    fn stack_data_mut(&mut self, id: ObjectId) -> &mut StackData {
        let at = match self.core.stack_data.iter().position(|(o, _)| *o == id) {
            Some(at) => at,
            None => {
                self.core.stack_data.push((id, StackData::default()));
                self.core.stack_data.len() - 1
            }
        };
        &mut self.core.stack_data[at].1
    }

    /// 400.7: the object leaves its zone and a new object enters `to`.
    fn relocate(
        &mut self,
        _db: &CardDb,
        id: ObjectId,
        to: Zone,
        position: Position,
        tapped: bool,
        controller: Option<PlayerId>,
    ) -> Result<ObjectId, Limit> {
        let old = self.core.objects.remove(id.0).expect("relocate a live object");
        self.core.stack_data.retain(|(x, _)| *x != id);
        let list = match old.zone {
            Zone::Library => &mut self.core.players[old.owner.0 as usize].library,
            Zone::Hand => &mut self.core.players[old.owner.0 as usize].hand,
            Zone::Graveyard => &mut self.core.players[old.owner.0 as usize].graveyard,
            Zone::Battlefield => &mut self.core.battlefield,
            Zone::Exile => &mut self.core.exile,
            Zone::Stack => &mut self.core.stack,
            Zone::Command => &mut self.core.command,
        };
        list.retain(|&x| x != id);
        let ts = self.timestamp();
        let all = PlayerSet::all(self.players());
        let known_to = match to {
            z if z.is_public() => all,
            Zone::Hand => PlayerSet::only(old.owner),
            _ => PlayerSet::EMPTY,
        };
        if to.is_public() && !self.scopes.is_empty() {
            self.revealed.push(old.instance);
        }
        // 110.2a: the player who puts it onto the battlefield (or casts it) controls it.
        let new = Object {
            card: old.card,
            instance: old.instance,
            owner: old.owner,
            controller: controller.unwrap_or(old.owner),
            zone: to,
            tapped: tapped && to == Zone::Battlefield,
            damage: 0,
            timestamp: ts,
            control_turn: self.core.turn_number,
            attached: None,
            counters: Vec::new(),
            token: old.token,
            emblem: false,
            deathtouched: false,
            face_down: false,
            transformed: false,
            transformed_at: 0,
            base_pt: None,
            attached_player: None,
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
            Zone::Command => &mut self.core.command,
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
            s.u32(o.instance);
            o.owner.canon(s);
            o.controller.canon(s);
            s.u8(o.zone as u8);
            s.bool(o.tapped);
            s.u32(o.damage);
            s.u64(o.timestamp);
            s.u32(o.control_turn);
            o.attached.canon(s);
            s.len(o.counters.len());
            for (k, n) in &o.counters {
                k.canon(s);
                s.u32(*n);
            }
            s.bool(o.token);
            s.bool(o.emblem);
            s.bool(o.deathtouched);
            s.bool(o.face_down);
            if let Some(p) = o.attached_player {
                s.u8(0x50);
                p.canon(s);
            }
            if let Some((p, t)) = o.base_pt {
                s.u8(0x58);
                s.i64(i64::from(p));
                s.i64(i64::from(t));
            }
            if o.transformed_at != 0 {
                s.u8(0x54);
                s.bool(o.transformed);
                s.u64(o.transformed_at);
            }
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
            for n in p.pool {
                s.u32(n);
            }
            s.len(p.restricted.len());
            for (c, r) in &p.restricted {
                s.u32(u32::from(*c));
                alloc::format!("{r:?}").canon(s);
            }
            s.len(p.counters.len());
            for (k, n) in &p.counters {
                k.canon(s);
                s.u32(*n);
            }
        }
        for zone in [&c.battlefield, &c.exile, &c.stack, &c.command] {
            s.len(zone.len());
            for id in zone {
                id.canon(s);
            }
        }
        c.phased.canon(s);
        s.bool(c.ending);
        alloc::format!("{:?}", c.delayed).canon(s);
        s.u32(c.next_delayed);
        c.skip_combat.canon(s);
        s.bool(c.skipping_combat);
        s.len(c.player_control.len());
        for (p, ctl, t) in &c.player_control {
            p.canon(s);
            ctl.canon(s);
            t.canon(s);
        }
        s.len(c.links.len());
        for (a, b, auto) in &c.links {
            a.canon(s);
            b.canon(s);
            s.bool(*auto);
        }
        s.len(c.stack_data.len());
        for (id, d) in &c.stack_data {
            id.canon(s);
            match d.ability {
                None => s.u8(0),
                Some((src, i)) => {
                    s.u8(1);
                    src.canon(s);
                    s.u16(i);
                }
            }
            s.bool(d.watch_failed);
            s.u32(d.x);
            alloc::format!("{:?}", d.program).canon(s);
            s.bool(d.flashback);
            s.len(d.targets.len());
            for t in &d.targets {
                match t {
                    None => s.u8(0),
                    Some(TargetChoice::Object(o)) => {
                        s.u8(1);
                        o.canon(s);
                    }
                    Some(TargetChoice::Player(p)) => {
                        s.u8(2);
                        p.canon(s);
                    }
                }
            }
            d.env.canon(s);
        }
        s.len(c.lki.len());
        for (id, l) in &c.lki {
            id.canon(s);
            l.card.canon(s);
            l.owner.canon(s);
            l.controller.canon(s);
            l.power.canon(s);
            l.toughness.canon(s);
            s.u32(l.mana_value);
            s.len(l.attachments.len());
            for a in &l.attachments {
                a.canon(s);
            }
            l.attached_to.canon(s);
        }
        s.len(c.effects.len());
        for e in &c.effects {
            s.u32(e.id);
            s.u64(e.timestamp);
            e.ctx.this.canon(s);
            e.ctx.you.canon(s);
            alloc::format!("{:?}{:?}", e.duration, e.rules).canon(s);
            s.len(e.players.len());
            for ps in &e.players {
                ps.canon(s);
            }
            s.len(e.sets.len());
            for set in &e.sets {
                set.canon(s);
            }
            e.env.canon(s);
            s.bool(e.started);
            s.u32(e.used);
            s.u32(e.x);
            if let Some(f) = e.follows {
                s.u8(0x46);
                f.canon(s);
            }
            alloc::format!("{:?}", e.grant_args).canon(s);
        }
        s.u32(c.next_effect);
        s.len(c.triggers.len());
        for t in &c.triggers {
            t.source.canon(s);
            t.card.canon(s);
            s.u32(u32::from(t.ability));
            t.controller.canon(s);
            t.env.canon(s);
            alloc::format!("{:?}", t.program).canon(s);
        }
        c.drawn_this_turn.canon(s);
        s.len(c.memory.len());
        for (o, v) in &c.memory {
            o.canon(s);
            v.canon(s);
        }
        c.damaged_players.canon(s);
        s.len(c.damage_history.len());
        for (a, b) in &c.damage_history {
            a.canon(s);
            b.canon(s);
        }
        c.loyalty_used.canon(s);
        s.len(c.activated.len());
        for (o, a) in &c.activated {
            o.canon(s);
            s.u32(u32::from(*a));
        }
        s.len(c.successors.len());
        for (a, b) in &c.successors {
            a.canon(s);
            b.canon(s);
        }
        s.len(c.triggered_this_turn.len());
        for (o, a) in &c.triggered_this_turn {
            o.canon(s);
            s.u32(u32::from(*a));
        }
        s.len(c.ignoring.len());
        for (p, o, a) in &c.ignoring {
            p.canon(s);
            o.canon(s);
            s.u32(*a);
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
                cb.blocked.canon(s);
                cb.first_strike.canon(s);
                s.bool(cb.second_step);
                s.len(cb.at_planeswalker.len());
                for (a, p) in &cb.at_planeswalker {
                    a.canon(s);
                    p.canon(s);
                }
            }
        }
        s.u32(c.batches_this_turn);
        c.rng.canon(s);
        s.u64(c.next_timestamp);
        s.u64(c.next_event);
        s.u64(c.next_batch);
        s.u32(c.next_instance);
        s.u8(match c.outcome {
            None => 0,
            Some(Outcome::Win(_)) => 1,
            Some(Outcome::Draw) => 2,
            Some(Outcome::LimitDraw { .. }) => 3,
        });
    }
}
