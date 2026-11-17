//! The kernel: an interpreter over a stack of explicit procedure frames (§4.2, ADR-001), and the
//! public `Game` API (§11).

use alloc::borrow::Cow;
use alloc::sync::Arc;
use alloc::vec::Vec;

use tcg_ir::{CardType, Hash128, Hasher128, ManaCost, ManaType, Sink};

use crate::abilities;
use crate::chars::kw;
use crate::combat;
use crate::db::{CardDb, Op, Who};
use crate::event::{Audience, EventCursor, Events, LossReason, MoveCause, Retention, Step};
use crate::ids::{CardInstanceId, DecisionId, ObjectId, PlayerId, PlayerSet, TargetRef};
use crate::mana;
use crate::protocol::*;
use crate::sba;
use crate::select;
use crate::state::{Dest, State};

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
enum StartStage {
    Init,
    Choose,
    Declare,
    Bottom { who: PlayerId, left: u32 },
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
struct Start {
    stage: StartStage,
    mulligans: Vec<u32>,
    kept: Vec<bool>,
    /// This round's declarations: Some(true) = mulligan.
    declared: Vec<Option<bool>>,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
struct Prio {
    holder: PlayerId,
    passes: u8,
    /// SBA and triggers have been handled since the last change (117.5).
    checked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
enum CastStage {
    Announce,
    Target(u16),
    Pay,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
struct Cast {
    player: PlayerId,
    card: ObjectId,
    spell: ObjectId,
    stage: CastStage,
    remaining: ManaCost,
    /// Activating an ability (602.2) instead of casting: (source, activated ability index).
    ability: Option<(ObjectId, u16)>,
    /// Non-mana costs ({T}, sacrifice) have been paid.
    costs_paid: bool,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
enum Frame {
    Start(Start),
    Turns,
    Step { step: Step, stage: u8 },
    Priority(Prio),
    Cast(Cast),
    Resolve,
    Attack { declared: Vec<(ObjectId, PlayerId)> },
    Block { defenders: Vec<PlayerId>, idx: usize, declared: Vec<(ObjectId, ObjectId)> },
    Damage(combat::Dmg),
    Cleanup { stage: u8 },
}

enum Flow {
    Continue,
    Decide(PlayerId, DecisionKind),
}

pub const RULES_VERSION: tcg_ir::Version = tcg_ir::Version { major: 0, minor: 1, patch: 0 };
pub const REPLAY_FORMAT: u32 = 1;

/// A command-sourced replay (§9, ADR-002).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Replay {
    pub format_version: u32,
    pub rules_version: tcg_ir::Version,
    pub card_db_hash: Hash128,
    pub setup: GameSetup,
    pub responses: Vec<(DecisionId, Response)>,
    pub entropy: Vec<u64>,
    /// State hash at the first decision of every turn: desync detection.
    pub checkpoints: Vec<(DecisionId, Hash128)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReplayError {
    FormatVersion(u32),
    RulesVersion(tcg_ir::Version),
    CardDbMismatch,
    Setup(SetupError),
    Rejected { index: u32, error: RulesError },
    Desync { at: DecisionId },
}

/// Everything in a `Game` except the shared `CardDb`. Resumable anywhere, including mid-cast or
/// mid-combat (P3). With the `serde` feature it can be serialized.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Snapshot {
    card_db_hash: Hash128,
    rules_version: tcg_ir::Version,
    setup: GameSetup,
    st: State,
    frames: Vec<Frame>,
    pending: Option<Pending>,
    next_decision: u32,
    outcome: Option<Outcome>,
    fault: Option<EngineFault>,
    responses: Vec<(DecisionId, Response)>,
    checkpoints: Vec<(DecisionId, Hash128)>,
    checkpoint_due: bool,
}

/// One game. Plain data: `Clone` is one pass over flat arrays.
#[derive(Clone, Debug)]
pub struct Game {
    db: Arc<CardDb>,
    setup: GameSetup,
    st: State,
    frames: Vec<Frame>,
    pending: Option<Pending>,
    next_decision: u32,
    outcome: Option<Outcome>,
    fault: Option<EngineFault>,
    responses: Vec<(DecisionId, Response)>,
    checkpoints: Vec<(DecisionId, Hash128)>,
    checkpoint_due: bool,
}

impl Game {
    pub fn new(db: Arc<CardDb>, setup: GameSetup) -> Result<Game, SetupError> {
        let n = setup.players.len();
        if n != 2 {
            return Err(SetupError::UnsupportedPlayerCount(n as u32));
        }
        if setup.external_entropy {
            return Err(SetupError::ExternalEntropyUnsupported);
        }
        for p in &setup.players {
            for &c in &p.deck {
                if c.0 >= db.len() {
                    return Err(SetupError::UnknownCard(c));
                }
                if db.unsupported(c).is_some() {
                    return Err(SetupError::UnplayableCard(c));
                }
            }
        }
        let total: usize = setup.players.iter().map(|p| p.deck.len()).sum();
        if total >= (u32::MAX / 4) as usize {
            return Err(SetupError::TooManyObjects);
        }
        let mut st = State::new(n as u8, setup.format.starting_life, setup.seed);
        let mut inst = 0u32;
        for (pi, p) in setup.players.iter().enumerate() {
            for &c in &p.deck {
                st.setup_card(&db, c, CardInstanceId(inst), PlayerId(pi as u8));
                inst += 1;
            }
        }
        let start = Start {
            stage: StartStage::Init,
            mulligans: alloc::vec![0; n],
            kept: alloc::vec![false; n],
            declared: alloc::vec![None; n],
        };
        let mut g = Game {
            db,
            setup,
            st,
            frames: alloc::vec![Frame::Start(start)],
            pending: None,
            next_decision: 0,
            outcome: None,
            fault: None,
            responses: Vec::new(),
            checkpoints: Vec::new(),
            checkpoint_due: false,
        };
        g.run();
        Ok(g)
    }

    pub fn status(&self) -> Status<'_> {
        if let Some(f) = &self.fault {
            return Status::Faulted(f);
        }
        if let Some(o) = &self.outcome {
            return Status::Over(o);
        }
        match &self.pending {
            Some(p) => Status::Pending(p),
            None => Status::Faulted(&NO_DECISION),
        }
    }

    pub fn db(&self) -> &CardDb {
        &self.db
    }

    // -----------------------------------------------------------------------------------------
    // Interpreter

    fn run(&mut self) {
        loop {
            if self.fault.is_some() || self.outcome.is_some() {
                self.pending = None;
                return;
            }
            if self.check_game_over() {
                continue;
            }
            #[cfg(feature = "checked")]
            if let Err(what) = self.st.oracle_check(&self.db) {
                self.fault = Some(EngineFault { what: Cow::Borrowed(what) });
                continue;
            }
            let Some(frame) = self.frames.pop() else {
                self.fault = Some(EngineFault { what: Cow::Borrowed("frame stack underflow") });
                continue;
            };
            match self.step(frame) {
                Flow::Continue => {}
                Flow::Decide(player, kind) => {
                    let id = DecisionId(self.next_decision);
                    self.next_decision += 1;
                    self.pending = Some(Pending { id, player, kind });
                    #[cfg(feature = "checked")]
                    if matches!(self.pending.as_ref().map(|p| &p.kind), Some(DecisionKind::Priority))
                        && !sba::full_scan(&self.st).is_empty()
                    {
                        self.fault = Some(EngineFault {
                            what: Cow::Borrowed("a player received priority while an SBA applies"),
                        });
                        continue;
                    }
                    if self.checkpoint_due {
                        self.checkpoint_due = false;
                        let h = self.state_hash();
                        self.checkpoints.push((id, h));
                    }
                    return;
                }
            }
        }
    }

    /// 104.2a / 104.4a: the game ends when at most one player remains.
    fn check_game_over(&mut self) -> bool {
        let remaining: Vec<PlayerId> = self.st.players_in_game().collect();
        if remaining.len() > 1 {
            return false;
        }
        let winner = remaining.first().copied();
        let losers = self.st.players().filter_map(|p| self.st.player(p).s.lost.map(|r| (p, r))).collect();
        self.st.ev_game_ended(winner);
        self.outcome = Some(Outcome { winners: remaining, losers });
        true
    }

    /// Advance one frame. The frame was popped; it pushes itself back if it continues.
    fn step(&mut self, frame: Frame) -> Flow {
        let db = &*self.db;
        let st = &mut self.st;
        match frame {
            Frame::Start(mut s) => match s.stage {
                StartStage::Init => {
                    st.ev_game_started();
                    let chooser = PlayerId(st.rng_below(st.num_players() as u64) as u8);
                    s.stage = StartStage::Choose;
                    self.frames.push(Frame::Start(s));
                    Flow::Decide(chooser, DecisionKind::ChooseStartingPlayer)
                }
                StartStage::Choose => {
                    self.fault = Some(EngineFault { what: Cow::Borrowed("start frame stepped while choosing") });
                    Flow::Continue
                }
                StartStage::Declare => {
                    let order = turn_order(st);
                    if let Some(&p) = order.iter().find(|p| !s.kept[p.index()] && s.declared[p.index()].is_none()) {
                        self.frames.push(Frame::Start(s));
                        return Flow::Decide(p, DecisionKind::Mulligan);
                    }
                    // 103.5: everyone has declared; those who chose to mulligan do so at once.
                    for &p in &order {
                        if s.declared[p.index()] == Some(true) {
                            s.mulligans[p.index()] += 1;
                            st.ev_mulliganed(p, s.mulligans[p.index()]);
                            for c in st.player(p).hand.clone() {
                                st.ev_move(db, c, Dest::LibraryTop, MoveCause::Mulligan);
                            }
                            st.ev_shuffle(p);
                            for _ in 0..self.setup.format.opening_hand {
                                st.ev_draw(db, p);
                            }
                        }
                    }
                    s.declared.iter_mut().for_each(|d| *d = None);
                    if s.kept.iter().all(|&k| k) {
                        self.frames.push(Frame::Turns);
                    } else {
                        self.frames.push(Frame::Start(s));
                    }
                    Flow::Continue
                }
                StartStage::Bottom { who, left } => {
                    let left = left.min(st.player(who).hand.len() as u32);
                    if left == 0 {
                        s.stage = StartStage::Declare;
                        self.frames.push(Frame::Start(s));
                        return Flow::Continue;
                    }
                    s.stage = StartStage::Bottom { who, left };
                    self.frames.push(Frame::Start(s));
                    Flow::Decide(who, DecisionKind::PutOnBottom { n: left })
                }
            },
            Frame::Turns => {
                if st.turn().plan.is_empty() {
                    let next = if st.turn().number == 0 {
                        st.turn().starting_player.unwrap_or(PlayerId(0))
                    } else {
                        st.next_player(st.turn().active)
                    };
                    st.ev_turn_began(next);
                    if st.turn().number == 1 && st.num_players() == 2 {
                        st.plan_skip(&[Step::Draw]); // 103.8a
                    }
                    self.checkpoint_due = true;
                }
                self.frames.push(Frame::Turns);
                if let Some(step) = st.ev_step_began() {
                    self.frames.push(Frame::Step { step, stage: 0 });
                }
                Flow::Continue
            }
            Frame::Step { step, stage } => {
                let active = st.turn().active;
                match stage {
                    0 => {
                        self.frames.push(Frame::Step { step, stage: 1 });
                        match step {
                            Step::Untap => {
                                // 502.3
                                let tapped: Vec<ObjectId> = st
                                    .battlefield()
                                    .iter()
                                    .copied()
                                    .filter(|&o| st.is_tapped(o) && st.get(o).is_some_and(|x| x.controller == active))
                                    .collect();
                                for o in tapped {
                                    st.ev_untap(o);
                                }
                            }
                            Step::Draw => {
                                st.ev_draw(db, active); // 504.1
                            }
                            Step::DeclareAttackers => self.frames.push(Frame::Attack { declared: Vec::new() }),
                            Step::DeclareBlockers => {
                                let mut defenders: Vec<PlayerId> = Vec::new();
                                for p in turn_order(st) {
                                    if st.combat().attackers.iter().any(|a| a.1 == p) {
                                        defenders.push(p);
                                    }
                                }
                                self.frames.push(Frame::Block { defenders, idx: 0, declared: Vec::new() });
                            }
                            Step::CombatDamage => self.frames.push(Frame::Damage(combat::Dmg::default())),
                            Step::Cleanup => self.frames.push(Frame::Cleanup { stage: 0 }),
                            _ => {}
                        }
                    }
                    1 => {
                        self.frames.push(Frame::Step { step, stage: 2 });
                        // 502.4 / 514.3: no priority in untap and (normally) cleanup.
                        if !matches!(step, Step::Untap | Step::Cleanup) {
                            self.frames.push(Frame::Priority(Prio { holder: active, passes: 0, checked: false }));
                        }
                    }
                    _ => {
                        if step == Step::EndCombat {
                            st.ev_combat_ended(); // 511.3
                        }
                        st.ev_empty_pools(); // 500.4
                    }
                }
                Flow::Continue
            }
            Frame::Priority(mut p) => {
                // 117.5: SBAs, then triggered abilities to the stack, repeated until neither
                // happens; only then does a player receive priority.
                loop {
                    if !p.checked {
                        sba::fixpoint(st, db);
                        p.checked = true;
                        if st.players_in_game().count() <= 1 {
                            self.frames.push(Frame::Priority(p));
                            return Flow::Continue;
                        }
                    }
                    if st.pending_triggers().is_empty() {
                        break;
                    }
                    // 603.3b: APNAP order. Each player puts theirs on the stack in the order they
                    // choose; a choice is asked only when a player has more than one.
                    let Some(who) = turn_order_from(st, st.turn().active)
                        .into_iter()
                        .find(|q| st.pending_triggers().iter().any(|t| t.controller == *q))
                    else {
                        break;
                    };
                    let mine: Vec<usize> = (0..st.pending_triggers().len())
                        .filter(|&i| st.pending_triggers()[i].controller == who)
                        .collect();
                    if mine.len() > 1 {
                        let ids = mine.iter().map(|&i| st.pending_triggers()[i].source).collect();
                        self.frames.push(Frame::Priority(p));
                        return Flow::Decide(who, DecisionKind::OrderTriggers { ids });
                    }
                    st.ev_trigger_to_stack(db, mine[0]);
                    p.checked = false;
                }
                st.refresh_afford(db, p.holder);
                let holder = p.holder;
                self.frames.push(Frame::Priority(p));
                Flow::Decide(holder, DecisionKind::Priority)
            }
            Frame::Cast(mut c) => match c.stage {
                CastStage::Announce => {
                    // 601.2a / 602.2a: put the spell or ability on the stack. Everything until
                    // 601.2i is journaled, so an illegal action can be undone (734).
                    st.journal_begin();
                    let created = match c.ability {
                        None => st.ev_move(db, c.card, Dest::Stack(c.player), MoveCause::Cast),
                        Some((source, idx)) => st.ev_activation_begins(db, source, idx, c.player),
                    };
                    let Some(spell) = created else {
                        st.journal_rollback(db);
                        return Flow::Continue;
                    };
                    c.spell = spell;
                    c.stage = CastStage::Target(0); // 601.2b: no modes, no X in the MVP.
                    self.frames.push(Frame::Cast(c));
                    Flow::Continue
                }
                CastStage::Target(i) => {
                    let def = st.get(c.spell).map(|o| o.def);
                    let prog = abilities::prog_of(st, db, c.spell);
                    let n = prog.map_or(0, |p| p.targets.len());
                    if (i as usize) < n {
                        let sel = &prog.expect("n > 0").targets[i as usize];
                        if !select::has_legal_target(st, db, sel, c.spell, c.player) {
                            st.journal_rollback(db); // 601.2c cannot be completed
                            return Flow::Continue;
                        }
                        let (of, player) = (c.spell, c.player);
                        self.frames.push(Frame::Cast(c));
                        return Flow::Decide(player, DecisionKind::ChooseTarget { of, slot: i });
                    }
                    // 601.2f: total cost: the mana cost, or the activation cost (602.2b).
                    c.remaining = match c.ability {
                        None => def.and_then(|d| db.set().cards[d.0 as usize].faces[0].mana_cost).unwrap_or_default(),
                        Some((source, idx)) => st
                            .get(source)
                            .and_then(|o| db.info(o.def).activated.get(idx as usize))
                            .map_or_else(ManaCost::default, |a| a.cost.mana),
                    };
                    c.stage = CastStage::Pay;
                    self.frames.push(Frame::Cast(c));
                    Flow::Continue
                }
                CastStage::Pay => {
                    if !c.costs_paid {
                        // 601.2h: non-mana costs ({T}, sacrifice) are paid first, so a source
                        // tapped for its own cost can't also produce mana for it.
                        c.costs_paid = true;
                        if let Some((source, idx)) = c.ability {
                            let cost = st
                                .get(source)
                                .and_then(|o| db.info(o.def).activated.get(idx as usize))
                                .map(|a| a.cost.clone());
                            if let Some(cost) = cost {
                                if cost.tap && !st.ev_tap(source) {
                                    st.journal_rollback(db);
                                    return Flow::Continue;
                                }
                                if cost.sacrifice_self {
                                    st.ev_move(db, source, Dest::Graveyard, MoveCause::Sacrificed);
                                }
                            }
                        }
                    }
                    if mana::is_zero(&c.remaining) {
                        // 601.2i / 602.2i: the spell becomes cast, or the ability activated.
                        st.journal_commit();
                        match c.ability {
                            None => st.ev_spell_cast(c.player, c.spell),
                            Some(_) => st.ev_ability_activated(c.player, c.spell),
                        }
                        if let Some(Frame::Priority(p)) = self.frames.last_mut() {
                            p.passes = 0;
                            p.checked = false;
                        }
                        return Flow::Continue;
                    }
                    let (of, player, remaining) = (c.spell, c.player, c.remaining);
                    self.frames.push(Frame::Cast(c));
                    Flow::Decide(player, DecisionKind::PayCost { of, remaining })
                }
            },
            Frame::Resolve => {
                resolve_top(st, db);
                Flow::Continue
            }
            Frame::Attack { declared } => {
                let active = st.turn().active;
                let mut opts = Vec::new();
                combat::attack_options(st, active, &declared, &mut opts);
                if opts.is_empty() {
                    // 508.1f: tap attackers without vigilance; then they are attacking.
                    for &(a, d) in &declared {
                        if !st.chars(a).is_some_and(|c| c.has(kw::VIGILANCE)) {
                            st.ev_tap(a);
                        }
                        st.ev_attacker(a, d);
                    }
                    if declared.is_empty() {
                        st.plan_skip(&[Step::DeclareBlockers, Step::CombatDamage]); // 508.8
                    }
                    return Flow::Continue;
                }
                self.frames.push(Frame::Attack { declared });
                Flow::Decide(active, DecisionKind::DeclareAttacker)
            }
            Frame::Block { defenders, idx, declared } => {
                let Some(&d) = defenders.get(idx) else {
                    for &(b, a) in &declared {
                        st.ev_blocker(b, a);
                    }
                    return Flow::Continue;
                };
                let mut opts = Vec::new();
                combat::block_options(st, d, &declared, &mut opts);
                if opts.is_empty() && combat::blocks_valid(st, &declared) {
                    self.frames.push(Frame::Block { defenders, idx: idx + 1, declared });
                    return Flow::Continue;
                }
                self.frames.push(Frame::Block { defenders, idx, declared });
                Flow::Decide(d, DecisionKind::DeclareBlocker)
            }
            Frame::Damage(mut d) => {
                if !d.planned {
                    let (who, first) = combat::participants(st);
                    if let Some(had) = first {
                        st.first_strike_step(had); // 702.4b: a second combat damage step follows
                    }
                    combat::plan(st, &who, &mut d);
                    d.planned = true;
                }
                if let Some((attacker, blocker, min, max)) = combat::next_decision(st, &mut d) {
                    let ctrl = st.get(attacker).map_or(st.turn().active, |o| o.controller);
                    self.frames.push(Frame::Damage(d));
                    return Flow::Decide(ctrl, DecisionKind::AssignCombatDamage { attacker, blocker, min, max });
                }
                // 510.2: all combat damage is dealt simultaneously.
                for &(src, to, n) in &d.assigned {
                    st.ev_damage(db, src, to, n, true);
                }
                Flow::Continue
            }
            Frame::Cleanup { stage } => {
                let active = st.turn().active;
                match stage {
                    0 => {
                        let hand = st.player(active).hand.len() as u32;
                        let max = self.setup.format.max_hand_size;
                        if hand > max {
                            self.frames.push(Frame::Cleanup { stage: 0 });
                            let n = hand - max;
                            return Flow::Decide(
                                active,
                                DecisionKind::ChooseObjects { reason: ChoiceReason::DiscardToHandSize, min: n, max: n },
                            );
                        }
                        self.frames.push(Frame::Cleanup { stage: 1 });
                    }
                    1 => {
                        // 514.2: remove damage and end "until end of turn" effects, simultaneously.
                        st.ev_end_eot_effects(db);
                        let damaged: Vec<ObjectId> = st
                            .battlefield()
                            .iter()
                            .copied()
                            .filter(|&o| st.get(o).is_some_and(|x| x.damage > 0))
                            .collect();
                        for o in damaged {
                            st.ev_remove_damage(o);
                        }
                        self.frames.push(Frame::Cleanup { stage: 2 });
                    }
                    _ => {
                        // 514.3a: if SBAs would be performed, they are, players get priority, and
                        // there is another cleanup step.
                        if sba::would_apply(st) || !st.pending_triggers().is_empty() {
                            st.plan_insert_next(Step::Cleanup);
                            self.frames.push(Frame::Priority(Prio { holder: active, passes: 0, checked: false }));
                        }
                    }
                }
                Flow::Continue
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Responses

    pub fn respond(&mut self, id: DecisionId, r: Response) -> Result<(), RulesError> {
        let Some(p) = &self.pending else { return Err(RulesError::NoPendingDecision) };
        if p.id != id {
            return Err(RulesError::StaleDecision { expected: p.id, got: id });
        }
        let mut legal = Vec::new();
        self.legal(&mut legal);
        if matches!(r, Response::Concede(_)) || !legal.contains(&r) {
            return Err(RulesError::IllegalResponse);
        }
        self.responses.push((id, r));
        let Some(p) = self.pending.take() else { return Err(RulesError::NoPendingDecision) };
        let Some(frame) = self.frames.pop() else {
            self.fault = Some(EngineFault { what: Cow::Borrowed("no frame owns the pending decision") });
            return Ok(());
        };
        self.handle(frame, p, r);
        self.run();
        Ok(())
    }

    fn handle(&mut self, frame: Frame, p: Pending, r: Response) {
        let db = &*self.db;
        let st = &mut self.st;
        let who = p.player;
        match (frame, r) {
            (Frame::Start(mut s), Response::Player(first)) => {
                st.ev_starting_player(first);
                for q in turn_order(st) {
                    st.ev_shuffle(q); // 103.2
                }
                for q in turn_order(st) {
                    for _ in 0..self.setup.format.opening_hand {
                        st.ev_draw(db, q); // 103.4
                    }
                }
                s.stage = StartStage::Declare;
                self.frames.push(Frame::Start(s));
            }
            (Frame::Start(mut s), Response::Keep) => {
                s.kept[who.index()] = true;
                s.declared[who.index()] = Some(false);
                let n = s.mulligans[who.index()];
                s.stage = if n > 0 { StartStage::Bottom { who, left: n } } else { StartStage::Declare };
                self.frames.push(Frame::Start(s));
            }
            (Frame::Start(mut s), Response::Mulligan) => {
                s.declared[who.index()] = Some(true);
                self.frames.push(Frame::Start(s));
            }
            (Frame::Start(mut s), Response::Object(c)) => {
                st.ev_move(db, c, Dest::LibraryBottom, MoveCause::BottomOfLibrary);
                if let StartStage::Bottom { left, .. } = &mut s.stage {
                    *left -= 1;
                }
                self.frames.push(Frame::Start(s));
            }
            (Frame::Priority(mut pr), Response::Number(i)) if matches!(p.kind, DecisionKind::OrderTriggers { .. }) => {
                // The i-th of this player's pending triggers goes on the stack next.
                let mine: Vec<usize> =
                    (0..st.pending_triggers().len()).filter(|&j| st.pending_triggers()[j].controller == who).collect();
                if let Some(&j) = mine.get(i as usize) {
                    st.ev_trigger_to_stack(db, j);
                }
                pr.checked = false;
                self.frames.push(Frame::Priority(pr));
            }
            (Frame::Priority(mut pr), r) => {
                match r {
                    Response::Pass => {
                        st.ev_priority_passed(who);
                        pr.passes += 1;
                        let in_game = st.players_in_game().count() as u8;
                        if pr.passes >= in_game {
                            // 117.4: all players passed in succession.
                            if st.stack().is_empty() {
                                return; // the step ends: frame popped
                            }
                            pr = Prio { holder: st.turn().active, passes: 0, checked: false }; // 117.3b
                            self.frames.push(Frame::Priority(pr));
                            self.frames.push(Frame::Resolve);
                            return;
                        }
                        pr.holder = st.next_player(who);
                        pr.checked = false;
                    }
                    Response::PlayLand(c) => {
                        // 305.1: a special action; doesn't use the stack.
                        if let Some(land) = st.ev_move(db, c, Dest::Battlefield(who), MoveCause::PlayLand) {
                            st.ev_land_played(who, land);
                        }
                        pr.passes = 0;
                        pr.checked = false;
                    }
                    Response::Cast(c) => {
                        self.frames.push(Frame::Priority(pr));
                        self.frames.push(Frame::Cast(Cast {
                            player: who,
                            card: c,
                            spell: c,
                            stage: CastStage::Announce,
                            remaining: ManaCost::default(),
                            ability: None,
                            costs_paid: false,
                        }));
                        return;
                    }
                    Response::Activate { source, ability } => {
                        self.frames.push(Frame::Priority(pr));
                        self.frames.push(Frame::Cast(Cast {
                            player: who,
                            card: source,
                            spell: source,
                            stage: CastStage::Announce,
                            remaining: ManaCost::default(),
                            ability: Some((source, ability)),
                            costs_paid: false,
                        }));
                        return;
                    }
                    Response::ActivateMana { source, mana } => {
                        // 605.3a: mana abilities can be activated whenever the player has priority.
                        abilities::activate_mana(st, db, who, source, mana);
                        pr.passes = 0;
                        pr.checked = false;
                    }
                    _ => self.fault = Some(EngineFault { what: Cow::Borrowed("unexpected priority response") }),
                }
                self.frames.push(Frame::Priority(pr));
            }
            (Frame::Cast(mut c), r) => {
                match r {
                    Response::Cancel => {
                        // Illegal-action handling: reverse everything since 601.2a.
                        st.journal_rollback(db);
                        return;
                    }
                    Response::Target(t) => {
                        if let CastStage::Target(i) = c.stage {
                            st.ev_target_chosen(c.spell, i, t);
                            c.stage = CastStage::Target(i + 1);
                        }
                    }
                    Response::ActivateMana { source, mana } => {
                        abilities::activate_mana(st, db, who, source, mana);
                    }
                    Response::Spend { unit, pip } => {
                        if st.ev_spend_mana(who, unit, c.spell).is_some() {
                            match pip {
                                Pip::Typed(m) => c.remaining.pips[m as usize] -= 1,
                                Pip::Generic => c.remaining.generic -= 1,
                            }
                        }
                    }
                    _ => self.fault = Some(EngineFault { what: Cow::Borrowed("unexpected casting response") }),
                }
                self.frames.push(Frame::Cast(c));
            }
            (Frame::Attack { mut declared }, r) => {
                match r {
                    Response::Attack { attacker, defender } => declared.push((attacker, defender)),
                    Response::Done => {
                        for &(a, d) in &declared {
                            if !st.chars(a).is_some_and(|c| c.has(kw::VIGILANCE)) {
                                st.ev_tap(a);
                            }
                            st.ev_attacker(a, d);
                        }
                        if declared.is_empty() {
                            st.plan_skip(&[Step::DeclareBlockers, Step::CombatDamage]);
                        }
                        return;
                    }
                    _ => self.fault = Some(EngineFault { what: Cow::Borrowed("unexpected attack response") }),
                }
                self.frames.push(Frame::Attack { declared });
            }
            (Frame::Block { defenders, mut idx, mut declared }, r) => {
                match r {
                    Response::Block { blocker, attacker } => declared.push((blocker, attacker)),
                    Response::Done => idx += 1,
                    // Start this player's declaration over (734: an illegal declaration is undone).
                    Response::Cancel => declared.retain(|&(b, _)| st.get(b).is_some_and(|o| o.controller != who)),
                    _ => self.fault = Some(EngineFault { what: Cow::Borrowed("unexpected block response") }),
                }
                self.frames.push(Frame::Block { defenders, idx, declared });
            }
            (Frame::Damage(mut d), Response::Number(n)) => {
                combat::assign(st, &mut d, n);
                self.frames.push(Frame::Damage(d));
            }
            (Frame::Cleanup { stage }, Response::Object(c)) => {
                st.ev_move(db, c, Dest::Graveyard, MoveCause::Discard);
                self.frames.push(Frame::Cleanup { stage });
            }
            (f, _) => {
                self.frames.push(f);
                self.fault = Some(EngineFault { what: Cow::Borrowed("response does not fit the active frame") });
            }
        }
    }

    /// 104.3a: a player can concede at any time.
    pub fn concede(&mut self, p: PlayerId) -> Result<(), RulesError> {
        if p.0 >= self.st.num_players() {
            return Err(RulesError::UnknownPlayer);
        }
        if self.outcome.is_some() || self.st.player(p).s.lost.is_some() {
            return Err(RulesError::AlreadyLost);
        }
        let at = self.pending.as_ref().map_or(DecisionId(self.next_decision), |x| x.id);
        self.responses.push((at, Response::Concede(p)));
        if self.st.journal_open() {
            self.st.journal_commit();
        }
        self.st.ev_player_lost(p, LossReason::Conceded);
        self.run();
        Ok(())
    }

    // -----------------------------------------------------------------------------------------
    // Legal responses, in canonical order (§7)

    pub fn legal(&self, out: &mut Vec<Response>) {
        out.clear();
        let Some(p) = &self.pending else { return };
        let st = &self.st;
        let db = &*self.db;
        let who = p.player;
        match (&p.kind, self.frames.last()) {
            (DecisionKind::ChooseStartingPlayer, _) => out.extend(st.players().map(Response::Player)),
            (DecisionKind::Mulligan, _) => out.extend([Response::Keep, Response::Mulligan]),
            (DecisionKind::PutOnBottom { .. }, _) | (DecisionKind::ChooseObjects { .. }, _) => {
                out.extend(st.player(who).hand.iter().map(|&c| Response::Object(c)))
            }
            (DecisionKind::Priority, _) => {
                out.push(Response::Pass);
                let t = st.turn();
                let sorcery_speed = t.active == who && t.step.is_main() && st.stack().is_empty();
                let hand = &st.player(who).hand;
                if sorcery_speed && st.player(who).s.land_drops == 0 {
                    // 305.2: one land per turn.
                    for &c in hand {
                        if st.chars(c).is_some_and(|x| x.is(CardType::Land)) {
                            out.push(Response::PlayLand(c));
                        }
                    }
                }
                for &c in hand {
                    if castable(st, db, who, c, sorcery_speed) {
                        out.push(Response::Cast(c));
                    }
                }
                abilities::activation_options(st, db, who, out);
                abilities::mana_options(st, db, who, out);
            }
            (DecisionKind::ChooseTarget { of, slot }, _) => {
                if let Some(prog) = abilities::prog_of(st, db, *of) {
                    let mut ts = Vec::new();
                    select::legal_targets(st, db, &prog.targets[*slot as usize], *of, who, &mut ts);
                    out.extend(ts.into_iter().map(Response::Target));
                }
                out.push(Response::Cancel);
            }
            (DecisionKind::PayCost { .. }, Some(Frame::Cast(c))) => {
                abilities::mana_options(st, db, who, out);
                let pool = &st.player(who).pool;
                for m in ManaType::ALL {
                    let Some(unit) = pool.iter().position(|u| u.kind == m) else { continue };
                    if c.remaining.pips[m as usize] > 0 {
                        out.push(Response::Spend { unit: unit as u32, pip: Pip::Typed(m) });
                    }
                    if c.remaining.generic > 0 {
                        out.push(Response::Spend { unit: unit as u32, pip: Pip::Generic });
                    }
                }
                out.push(Response::Cancel);
            }
            (DecisionKind::DeclareAttacker, Some(Frame::Attack { declared })) => {
                combat::attack_options(st, who, declared, out);
                out.push(Response::Done);
            }
            (DecisionKind::DeclareBlocker, Some(Frame::Block { declared, .. })) => {
                combat::block_options(st, who, declared, out);
                if combat::blocks_valid(st, declared) {
                    out.push(Response::Done);
                }
                if declared.iter().any(|&(b, _)| st.get(b).is_some_and(|o| o.controller == who)) {
                    out.push(Response::Cancel);
                }
            }
            (DecisionKind::OrderTriggers { ids }, _) => out.extend((0..ids.len() as u32).map(Response::Number)),
            (DecisionKind::AssignCombatDamage { min, max, .. }, _) => out.extend((*min..=*max).map(Response::Number)),
            _ => {}
        }
    }

    // -----------------------------------------------------------------------------------------
    // Views, events, hashing, replays

    pub fn view(&self, a: Audience) -> crate::view::View {
        crate::view::build(&self.st, &self.db, a, self.pending.as_ref())
    }

    pub fn events(&self, since: EventCursor, a: Audience) -> Events<'_> {
        Events { log: self.st.log(), next: since.0, audience: a }
    }

    pub fn event_cursor(&self) -> EventCursor {
        EventCursor(self.st.log().end())
    }

    pub fn set_event_retention(&mut self, r: Retention) {
        self.st.set_retention(r);
    }

    /// Hash of the canonical encoding of the game state and the pending decision's owner and
    /// kind. Decision IDs are protocol sequencing and are not hashed.
    pub fn state_hash(&self) -> Hash128 {
        let mut h = Hasher128::new(0);
        self.st.canon(&mut h);
        match &self.pending {
            None => h.u8(0),
            Some(p) => {
                h.u8(1);
                h.u8(p.player.0);
                canon_kind(&p.kind, &mut h);
            }
        }
        if let Some(o) = &self.outcome {
            h.u8(2);
            h.len(o.winners.len());
            for w in &o.winners {
                h.u8(w.0);
            }
        }
        h.finish()
    }

    pub fn replay(&self) -> Replay {
        Replay {
            format_version: REPLAY_FORMAT,
            rules_version: RULES_VERSION,
            card_db_hash: self.db.hash(),
            setup: self.setup.clone(),
            responses: self.responses.clone(),
            entropy: Vec::new(),
            checkpoints: self.checkpoints.clone(),
        }
    }

    pub fn from_replay(db: Arc<CardDb>, r: &Replay) -> Result<Game, ReplayError> {
        if r.format_version != REPLAY_FORMAT {
            return Err(ReplayError::FormatVersion(r.format_version));
        }
        if r.rules_version != RULES_VERSION {
            return Err(ReplayError::RulesVersion(r.rules_version));
        }
        if r.card_db_hash != db.hash() {
            return Err(ReplayError::CardDbMismatch);
        }
        let mut g = Game::new(db, r.setup.clone()).map_err(ReplayError::Setup)?;
        for (i, &(id, resp)) in r.responses.iter().enumerate() {
            let res = match resp {
                Response::Concede(p) => g.concede(p),
                _ => g.respond(id, resp),
            };
            res.map_err(|error| ReplayError::Rejected { index: i as u32, error })?;
        }
        for (mine, theirs) in g.checkpoints.iter().zip(&r.checkpoints) {
            if mine != theirs {
                return Err(ReplayError::Desync { at: theirs.0 });
            }
        }
        if g.checkpoints.len() < r.checkpoints.len() {
            return Err(ReplayError::Desync { at: r.checkpoints[g.checkpoints.len()].0 });
        }
        Ok(g)
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot {
            card_db_hash: self.db.hash(),
            rules_version: RULES_VERSION,
            setup: self.setup.clone(),
            st: self.st.clone(),
            frames: self.frames.clone(),
            pending: self.pending.clone(),
            next_decision: self.next_decision,
            outcome: self.outcome.clone(),
            fault: self.fault.clone(),
            responses: self.responses.clone(),
            checkpoints: self.checkpoints.clone(),
            checkpoint_due: self.checkpoint_due,
        }
    }

    pub fn resume(db: Arc<CardDb>, s: Snapshot) -> Result<Game, ReplayError> {
        if s.rules_version != RULES_VERSION {
            return Err(ReplayError::RulesVersion(s.rules_version));
        }
        if s.card_db_hash != db.hash() {
            return Err(ReplayError::CardDbMismatch);
        }
        Ok(Game {
            db,
            setup: s.setup,
            st: s.st,
            frames: s.frames,
            pending: s.pending,
            next_decision: s.next_decision,
            outcome: s.outcome,
            fault: s.fault,
            responses: s.responses,
            checkpoints: s.checkpoints,
            checkpoint_due: s.checkpoint_due,
        })
    }

    /// Run every oracle now (P11). Always available, for tests and fuzzing.
    pub fn check_invariants(&self) -> Result<(), &'static str> {
        self.st.oracle_check(&self.db)?;
        if matches!(self.pending.as_ref().map(|p| &p.kind), Some(DecisionKind::Priority))
            && !sba::full_scan(&self.st).is_empty()
        {
            return Err("a player has priority while an SBA applies");
        }
        Ok(())
    }

    #[doc(hidden)]
    pub fn turn_number(&self) -> u32 {
        self.st.turn().number
    }
}

fn canon_kind<S: Sink>(k: &DecisionKind, s: &mut S) {
    use tcg_ir::Canon;
    match k {
        DecisionKind::ChooseStartingPlayer => s.u8(0),
        DecisionKind::Mulligan => s.u8(1),
        DecisionKind::PutOnBottom { n } => {
            s.u8(2);
            s.u32(*n)
        }
        DecisionKind::Priority => s.u8(3),
        DecisionKind::ChooseMode { of } => {
            s.u8(4);
            of.canon(s)
        }
        DecisionKind::ChooseTarget { of, slot } => {
            s.u8(5);
            of.canon(s);
            s.u16(*slot)
        }
        DecisionKind::PayCost { of, remaining } => {
            s.u8(6);
            of.canon(s);
            remaining.canon(s)
        }
        DecisionKind::DeclareAttacker => s.u8(7),
        DecisionKind::DeclareBlocker => s.u8(8),
        DecisionKind::AssignCombatDamage { attacker, blocker, min, max } => {
            s.u8(9);
            attacker.canon(s);
            blocker.canon(s);
            s.u32(*min);
            s.u32(*max)
        }
        DecisionKind::OrderTriggers { ids } => {
            s.u8(10);
            s.len(ids.len());
            ids.iter().for_each(|i| i.canon(s))
        }
        DecisionKind::ChooseReplacement { event } => {
            s.u8(11);
            s.u32(*event)
        }
        DecisionKind::ChooseObjects { reason, min, max } | DecisionKind::ChooseNumber { reason, min, max } => {
            s.u8(if matches!(k, DecisionKind::ChooseObjects { .. }) { 12 } else { 13 });
            s.u8(*reason as u8);
            s.u32(*min);
            s.u32(*max)
        }
    }
}

static NO_DECISION: EngineFault = EngineFault { what: Cow::Borrowed("no pending decision") };

// ---------------------------------------------------------------------------------------------
// Helpers

/// Players still in the game, in turn order starting from `first`.
fn turn_order_from(st: &State, first: PlayerId) -> Vec<PlayerId> {
    let n = st.num_players();
    (0..n).map(|i| PlayerId((first.0 + i) % n)).filter(|&p| st.player(p).s.lost.is_none()).collect()
}

fn turn_order(st: &State) -> Vec<PlayerId> {
    let start = st.turn().starting_player.unwrap_or(PlayerId(0));
    let n = st.num_players();
    (0..n).map(|i| PlayerId((start.0 + i) % n)).filter(|&p| st.player(p).s.lost.is_none()).collect()
}

fn castable(st: &State, db: &CardDb, who: PlayerId, c: ObjectId, sorcery_speed: bool) -> bool {
    let Some(o) = st.get(c) else { return false };
    let Some(ch) = st.chars(c) else { return false };
    if ch.is(CardType::Land) {
        return false; // 305.1
    }
    // 117.1a: instants any time you have priority; everything else at sorcery speed (307.1, 302.1).
    if !ch.is(CardType::Instant) && !sorcery_speed {
        return false;
    }
    // 202.1b: a card with no mana cost can't be cast by paying it.
    let Some(cost) = db.set().cards[o.def.0 as usize].faces[0].mana_cost else { return false };
    if !mana::affordable(&cost, st.afford(who), &st.player(who).pool) {
        return false;
    }
    match &db.info(o.def).spell {
        Some(p) => p.targets.iter().all(|sel| select::has_legal_target(st, db, sel, c, who)),
        None => true,
    }
}

fn who_of(st: &State, w: Who, controller: PlayerId, targets: &[Option<TargetRef>], legal: &[bool]) -> Option<PlayerId> {
    let tgt = |i: u16| -> Option<TargetRef> {
        if *legal.get(i as usize)? { targets.get(i as usize).copied().flatten() } else { None }
    };
    match w {
        Who::You => Some(controller),
        Who::Target(i) => match tgt(i)? {
            TargetRef::Player(p) => Some(p),
            TargetRef::Object(_) => None,
        },
        Who::ControllerOf(i) => match tgt(i)? {
            TargetRef::Object(o) => st.get(o).map(|x| x.controller),
            TargetRef::Player(_) => None,
        },
        Who::OwnerOf(i) => match tgt(i)? {
            TargetRef::Object(o) => st.get(o).map(|x| x.owner),
            TargetRef::Player(_) => None,
        },
    }
}

/// What a resolving effect knows: its own object, its controller, and its (re-checked) targets.
struct Cx<'a> {
    spell: ObjectId,
    /// The source of the effect's damage and `this`: the spell itself, or an ability's source
    /// (which may only exist as LKI by now).
    source: ObjectId,
    controller: PlayerId,
    targets: &'a [Option<TargetRef>],
    legal: &'a [bool],
}

impl Cx<'_> {
    fn target(&self, i: u16) -> Option<TargetRef> {
        if *self.legal.get(i as usize)? { self.targets.get(i as usize).copied().flatten() } else { None }
    }
    fn operand(&self, o: crate::db::Operand, it: Option<ObjectId>) -> Option<TargetRef> {
        match o {
            crate::db::Operand::Target(i) => self.target(i),
            crate::db::Operand::It => it.map(TargetRef::Object),
            crate::db::Operand::This => Some(TargetRef::Object(self.source)),
        }
    }
}

/// 608.2c: perform the instructions in order. Illegal targets are not affected (608.2b).
fn run_ops(st: &mut State, db: &CardDb, cx: &Cx, ops: &[Op], it: Option<ObjectId>) {
    let spell = cx.spell;
    for op in ops {
        match op {
            Op::DealDamage { amount, to } => {
                if let Some(t) = cx.operand(*to, it) {
                    st.ev_damage(db, cx.source, t, *amount, false);
                }
            }
            Op::Counter { what } => {
                if let Some(TargetRef::Object(o)) = cx.target(*what) {
                    st.ev_move(db, o, Dest::Graveyard, MoveCause::Countered); // 701.6a
                }
            }
            Op::Destroy { what } => {
                if let Some(TargetRef::Object(o)) = cx.operand(*what, it) {
                    st.ev_destroy(db, o);
                }
            }
            Op::Pump { what, power, toughness } => {
                if let Some(TargetRef::Object(o)) = cx.operand(*what, it) {
                    let m = tcg_ir::Modification::PtDelta { power: *power, toughness: *toughness };
                    st.ev_until_eot(db, spell, o, m);
                }
            }
            Op::Grant { what, keyword } => {
                if let Some(TargetRef::Object(o)) = cx.operand(*what, it) {
                    st.ev_until_eot(db, spell, o, tcg_ir::Modification::AddKeyword(keyword.clone()));
                }
            }
            Op::Tap { what } => {
                if let Some(TargetRef::Object(o)) = cx.operand(*what, it) {
                    st.ev_tap(o);
                }
            }
            Op::Untap { what } => {
                if let Some(TargetRef::Object(o)) = cx.operand(*what, it) {
                    st.ev_untap(o);
                }
            }
            Op::Bounce { what } => {
                if let Some(TargetRef::Object(o)) = cx.operand(*what, it)
                    && st.get(o).is_some_and(|x| x.zone == crate::event::ZoneKind::Battlefield)
                {
                    st.ev_move(db, o, Dest::Hand, MoveCause::Bounced);
                }
            }
            Op::Exile { what } => {
                if let Some(TargetRef::Object(o)) = cx.operand(*what, it)
                    && st.get(o).is_some_and(|x| x.zone == crate::event::ZoneKind::Battlefield)
                {
                    st.ev_move(db, o, Dest::Exile, MoveCause::Exiled);
                }
            }
            Op::Mill { who, n } => {
                if let Some(p) = who_of(st, *who, cx.controller, cx.targets, cx.legal) {
                    for _ in 0..*n {
                        let Some(&top) = st.player(p).library.last() else { break };
                        st.ev_move(db, top, Dest::Graveyard, MoveCause::Milled);
                    }
                }
            }
            Op::CreateTokens { n, def } => st.ev_create_tokens(db, *def, cx.controller, *n),
            Op::Regenerate { what } => {
                if let Some(TargetRef::Object(o)) = cx.operand(*what, it) {
                    st.ev_regen_shield(o);
                }
            }
            Op::NoRegen { what } => {
                if let Some(TargetRef::Object(o)) = cx.operand(*what, it) {
                    st.ev_no_regen(o);
                }
            }
            Op::Each { over, body } => {
                // The set of affected objects is determined once, as the instruction starts.
                let set: Vec<ObjectId> = st
                    .battlefield()
                    .iter()
                    .copied()
                    .filter(|&o| select::matches(st, db, over, TargetRef::Object(o), cx.controller))
                    .collect();
                for o in set {
                    run_ops(st, db, cx, body, Some(o));
                }
            }
            Op::Draw { who, n } => {
                if let Some(p) = who_of(st, *who, cx.controller, cx.targets, cx.legal) {
                    for _ in 0..*n {
                        st.ev_draw(db, p);
                    }
                }
            }
            Op::GainLife { who, n } => {
                if let Some(p) = who_of(st, *who, cx.controller, cx.targets, cx.legal) {
                    st.ev_life(p, (*n).min(i32::MAX as u32) as i32);
                }
            }
            Op::LoseLife { who, n } => {
                if let Some(p) = who_of(st, *who, cx.controller, cx.targets, cx.legal) {
                    st.ev_life(p, -((*n).min(i32::MAX as u32) as i32));
                }
            }
        }
    }
}

/// 608: resolve the top object of the stack.
fn resolve_top(st: &mut State, db: &CardDb) {
    let Some(&spell) = st.stack().last() else { return };
    let Some(obj) = st.get(spell).copied() else { return };
    let controller = obj.controller;
    let is_ability = obj.ability != crate::state::NOT_ABILITY;
    let prog = abilities::prog_of(st, db, spell);
    let Some(prog) = prog else {
        // 608.3: a permanent spell enters the battlefield under its controller's control.
        st.ev_move(db, spell, Dest::Battlefield(controller), MoveCause::Resolve);
        return;
    };
    let targets = st.cold(spell).map(|c| c.targets.clone()).unwrap_or_default();
    // 608.2b: re-check every target against its predicate with current characteristics.
    let legal: Vec<bool> = prog
        .targets
        .iter()
        .enumerate()
        .map(|(i, sel)| match targets.get(i).copied().flatten() {
            Some(t) => select::legal(st, db, sel, t, spell, controller),
            None => false,
        })
        .collect();
    if !legal.is_empty() && legal.iter().all(|&l| !l) {
        if is_ability {
            st.ev_ability_removed(db, spell);
        } else {
            st.ev_move(db, spell, Dest::Graveyard, MoveCause::Fizzled);
        }
        return;
    }
    let source = if is_ability { st.cold(spell).and_then(|c| c.source).unwrap_or(spell) } else { spell };
    let cx = Cx { spell, source, controller, targets: &targets, legal: &legal };
    run_ops(st, db, &cx, &prog.ops, None);
    if is_ability {
        // 608.2n: an ability is removed from the stack and ceases to exist.
        st.ev_ability_removed(db, spell);
        return;
    }
    // 608.2n: an instant or sorcery is put into its owner's graveyard.
    st.ev_move(db, spell, Dest::Graveyard, MoveCause::Resolve);
}

#[allow(dead_code)]
fn _assert_send() {
    fn is_send<T: Send>() {}
    is_send::<Game>();
    let _ = PlayerSet::NONE;
}
