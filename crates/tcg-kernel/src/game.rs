//! The public game API (arch: engine.api.protocol, engine.api.views): sans-I/O, host-driven (P2). The host reads
//! the pending decision, submits a response, and reads views and events.

use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

use tcg_base::{Hash128, SipHasher128};

use core::cell::RefCell;

use crate::chars::Projection;
use crate::db::CardDb;
use crate::events::{Cause, Event, LogEntry, LossReason, visible_to};
use crate::frames::{Frame, Next};
use crate::ids::{DecisionId, ObjectId, PlayerId, PlayerSet};
use crate::protocol::{Audience, Outcome, Pending, Response, RulesError};
use crate::setup::{Setup, SetupError};
use crate::state::{State, Step, Zone};

/// A host command: everything a replay needs besides the setup.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Command {
    Respond(DecisionId, Response),
    /// 104.3a: a player concedes; allowed at any time.
    Concede(PlayerId),
}

/// A game is a pure function of (card database, setup, commands) (P4).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Replay {
    pub setup: Setup,
    pub db_hash: Hash128,
    pub commands: Vec<Command>,
    /// Rules-state hash at the end, for desync detection.
    pub final_hash: Hash128,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ReplayError {
    CardDbMismatch,
    Setup(SetupError),
    /// Command `index` didn't match the game at that point.
    Desync {
        index: usize,
    },
    FinalHash,
}

/// What a pending decision is about (`Game::decision_context`).
#[derive(Debug)]
pub enum DecisionContext<'a> {
    /// A spell being cast (`ability: None`) or an ability being activated: its card, and the
    /// ways it may be cast (601.2b: an alternative cost, `None` for its mana cost; whether it's
    /// then exiled, 702.34a), in the order `Reason::CastingCost` numbers them.
    /// `faces`: the face each way casts it as (716.3 an Adventure, 712.8b a back face, 709.3 a
    /// split half), so a host can tell "cast Treats to Share" from "cast Curious Pair".
    Cast {
        card: crate::db::CardId,
        ability: Option<u16>,
        ways: Vec<(Option<&'a tcg_ir::Cost>, bool)>,
        faces: Vec<crate::cast::CastFace>,
        /// Each way's name, when it has one (118.9: "blitz", "dash", "evoke", …).
        labels: Vec<Option<&'a str>>,
        /// Whether each way casts it face down (702.37c morph, 702.168b disguise: for {3}).
        face_down: Vec<bool>,
    },
    /// A cost being paid: its non-mana components still to pay (`Response::PayPart(index)`),
    /// and what it's for (the spell, or the source of the ability).
    Pay { parts: &'a [(u32, tcg_ir::CostPart)], source: Option<ObjectId> },
}

/// One game. `Clone` is a snapshot that resumes anywhere, mid-procedure included (P3).
#[derive(Clone, Debug)]
pub struct Game {
    pub(crate) db: Arc<CardDb>,
    setup: Setup,
    pub(crate) state: State,
    pub(crate) frames: Vec<Frame>,
    pending: Option<Pending>,
    next_decision: u32,
    commands: Vec<Command>,
    /// The result of the last `Pay` frame, read by the frame that called it.
    pub(crate) last_pay: Option<bool>,
    /// What its cost parts bound (118.12: "sacrifice a creature. If you do, … that card"), when
    /// no object on the stack holds the cost's bindings.
    pub(crate) last_bound: Vec<(u16, crate::value::Value)>,
    /// The projection, cached for one epoch (log length; arch: engine.chars.projection). Not part of the state.
    pub(crate) projection: RefCell<Option<(usize, Arc<Projection>)>>,
    /// While the projection is being computed: a nested request (turn history read by a static's
    /// condition) gets no projection, and characteristics fall back to the printed ones, instead
    /// of computing the projection again forever.
    pub(crate) projecting: core::cell::Cell<bool>,
    /// The spell whose castability is being checked, when it has convoke (702.51a): its
    /// payment may tap creatures (read by `afford_env`). Not part of the state.
    pub(crate) convoking: core::cell::Cell<Option<ObjectId>>,
    /// 702.126a: the same for improvise.
    pub(crate) improvising: core::cell::Cell<Option<ObjectId>>,
    /// While a hypothetical projection is computed (614.12): the object treated as being on the
    /// battlefield.
    pub(crate) hypothetical: core::cell::Cell<Option<ObjectId>>,
    /// While deciding whether a card could be cast (its total cost, 601.2f): the card treated as
    /// the spell it would become, so "spells cost less" rules see it.
    pub(crate) casting_probe: core::cell::Cell<Option<ObjectId>>,
    /// 800.4i: turn history is being read: players who left the game count. Not part of the state.
    pub(crate) departed: core::cell::Cell<bool>,
    /// 800.4i: an expression read turn history (set by those that do; `some-player` asks it of a
    /// condition about a player who left). Not part of the state.
    pub(crate) history_read: core::cell::Cell<bool>,
    /// The way the probed card would be cast, when it changes its characteristics (719.3b: a
    /// prototype's mana cost, color, power and toughness), and who would cast (and control) it.
    pub(crate) probe_face: core::cell::Cell<Option<(crate::cast::CastFace, PlayerId)>>,
    /// "[PRED] spells you cast have [keyword]" is being judged for the probed card: its predicate reads
    /// the card without those keywords (`spells_have`). Not part of the state.
    pub(crate) spells_have_guard: core::cell::Cell<bool>,
    /// The probed card would be cast face down, as this (708.4, 702.37c): judged as that face-down
    /// spell. Not part of the state.
    pub(crate) probe_down: core::cell::Cell<Option<crate::state::FaceDown>>,
    /// 702.190a: the way being judged may be used any time an instant could be cast (`CastMode::instant`).
    /// Not part of the state.
    pub(crate) instant_way: core::cell::Cell<bool>,
    /// While deciding whether a card could be cast with its optional additional costs paid
    /// (601.2b: bargain's "costs {2} less if it's bargained"): those costs' names, read by
    /// `(cast-via NAME)` on that card. Not part of the state.
    pub(crate) optional_probe: RefCell<Option<(ObjectId, Vec<alloc::string::String>)>>,
    /// 601.2b: a hypothetical X for an object being checked for castability (its targets may
    /// depend on X).
    /// While pricing a card not yet cast (601.2f) for the best targets it could have: its player;
    /// `target_probe` is set while a reduction is judged so (`targets` then asks whether the card
    /// could target such an object).
    pub(crate) target_pricing: core::cell::Cell<Option<PlayerId>>,
    pub(crate) target_probe: core::cell::Cell<bool>,
    /// 603.10f: while a "loses the game" pattern is matched: a player who lost and hasn't left the
    /// game yet is still a player, and an opponent.
    pub(crate) losers_are_players: core::cell::Cell<bool>,
    pub(crate) x_probe: core::cell::Cell<Option<(ObjectId, u32)>>,
    /// `legal()` for the pending decision, cached for one epoch (respond() reuses it).
    legal_cache: RefCell<Option<(usize, DecisionId, Vec<Response>)>>,
    /// Step 4 of arch: engine.events.pipeline: events proposed right after a batch (610.3 returns).
    pub(crate) follow_up: Vec<Event>,
    /// 605.4a: triggered mana abilities waiting to resolve where they triggered.
    pub(crate) immediate: Vec<crate::interp::ProgFrame>,
    /// 605.4a: mana abilities being activated: the triggered mana abilities they trigger wait for
    /// them to resolve ("add one mana of any type that land produced" sees what it produced).
    pub(crate) mana_activations: u32,
    /// 702.145: whether a card of this game has or gives daybound or nightbound (from its setup:
    /// every object of a game is one of its cards or made from one). Without one, the permanents
    /// aren't watched for day and night after each batch. Not part of the state.
    pub(crate) day_night_game: bool,
}

impl Game {
    /// The setup the game was started with (players, seed, limits, multiplayer options).
    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    pub fn new(db: Arc<CardDb>, setup: Setup) -> Result<Game, SetupError> {
        // 800.1: a game may begin with two players or more (a player set holds 64).
        if !(2..=64).contains(&setup.players.len()) {
            return Err(SetupError::PlayerCount);
        }
        let mut state = State::new(setup.players.len() as u8, setup.seed, setup.limits);
        for (seat, p) in setup.players.iter().enumerate() {
            let owner = PlayerId(seat as u8);
            // 903.3: commanders only in a Commander game, one or two.
            if !p.commanders.is_empty() && setup.options.commander.is_none() {
                return Err(SetupError::Commander("commanders without the Commander variant".into()));
            }
            if p.commanders.len() > 2 {
                return Err(SetupError::Commander("more than two commanders (702.124g)".into()));
            }
            for &card in p.deck.iter().chain(&p.battlefield).chain(&p.hand).chain(&p.graveyard).chain(&p.commanders) {
                match db.support(card) {
                    None => return Err(SetupError::UnknownCard(card)),
                    Some(Err(_)) => return Err(SetupError::Unsupported(card)),
                    Some(Ok(())) => {}
                }
            }
            for &card in &p.deck {
                state.setup_card(card, owner, Zone::Library).ok_or(SetupError::TooManyObjects)?;
            }
            for &card in &p.battlefield {
                if !db.def(card).types.iter().any(|t| t.is_permanent()) {
                    return Err(SetupError::NotAPermanent(card));
                }
                let o = state.setup_card(card, owner, Zone::Battlefield).ok_or(SetupError::TooManyObjects)?;
                // 306.5b: a planeswalker on the battlefield from the start has its printed
                // loyalty (it would have entered with it).
                if let Some(n) = db.def(card).loyalty.filter(|n| *n > 0) {
                    state.setup_counters(o, "loyalty", n as u32);
                }
                // 614.1c, 122.6: likewise the counters it would have entered with, by its own
                // unconditional "enters with N counters" (a constant N; found by XMage's
                // ArgentDaisTest: a permanent placed for a test had none).
                for (kind, n) in enters_with_counters(&db, db.def(card)) {
                    state.setup_counters(o, &kind, n);
                }
            }
            for &card in &p.hand {
                state.setup_card(card, owner, Zone::Hand).ok_or(SetupError::TooManyObjects)?;
            }
            for &card in &p.graveyard {
                state.setup_card(card, owner, Zone::Graveyard).ok_or(SetupError::TooManyObjects)?;
            }
            for &card in &p.exile {
                state.setup_card(card, owner, Zone::Exile).ok_or(SetupError::TooManyObjects)?;
            }
            // 903.6: each commander begins the game face up in the command zone.
            for &card in &p.commanders {
                let o = state.setup_card(card, owner, Zone::Command).ok_or(SetupError::TooManyObjects)?;
                state.setup_commander(o, owner);
            }
        }
        // 903.5: Commander deck construction, when the variant asks for it.
        if let Some(c) = setup.options.commander
            && c.check_decks
        {
            for p in &setup.players {
                commander_deck(&db, p).map_err(SetupError::Commander)?;
            }
        }
        // 903.7: each player's life total begins at the variant's starting life.
        if let Some(c) = setup.options.commander {
            state.setup_life(c.starting_life);
        }
        if state.object_count() > setup.limits.max_objects {
            return Err(SetupError::TooManyObjects);
        }
        state.seal_setup();
        let day_night_game = setup.players.iter().any(|p| {
            p.deck
                .iter()
                .chain(&p.battlefield)
                .chain(&p.hand)
                .chain(&p.graveyard)
                .chain(&p.exile)
                .chain(&p.commanders)
                .any(|&c| db.day_night_card(c))
        });
        let mut game = Game {
            db,
            setup,
            state,
            frames: vec![Frame::Turns, Frame::Start { stage: 0 }],
            pending: None,
            next_decision: 0,
            commands: Vec::new(),
            last_pay: None,
            last_bound: Vec::new(),
            projection: RefCell::new(None),
            projecting: core::cell::Cell::new(false),
            improvising: core::cell::Cell::new(None),
            convoking: core::cell::Cell::new(None),
            hypothetical: core::cell::Cell::new(None),
            casting_probe: core::cell::Cell::new(None),
            departed: core::cell::Cell::new(false),
            history_read: core::cell::Cell::new(false),
            probe_face: core::cell::Cell::new(None),
            spells_have_guard: core::cell::Cell::new(false),
            probe_down: core::cell::Cell::new(None),
            instant_way: core::cell::Cell::new(false),
            optional_probe: RefCell::new(None),
            target_pricing: core::cell::Cell::new(None),
            target_probe: core::cell::Cell::new(false),
            losers_are_players: core::cell::Cell::new(false),
            x_probe: core::cell::Cell::new(None),
            legal_cache: RefCell::new(None),
            follow_up: Vec::new(),
            immediate: Vec::new(),
            mana_activations: 0,
            day_night_game,
        };
        game.run();
        Ok(game)
    }

    /// Advance frames until a decision is needed or the game is over.
    fn run(&mut self) {
        while self.pending.is_none() && self.state.outcome().is_none() {
            let Some(frame) = self.frames.pop() else { return };
            let next = self.step_frame(frame);
            self.push(next);
        }
        if self.state.outcome().is_some() {
            self.pending = None;
        }
    }

    fn push(&mut self, next: Next) {
        match next {
            Next::Pop => {}
            Next::Keep(f) => self.frames.push(f),
            Next::Call(f, child) => {
                self.frames.push(f);
                self.frames.push(child);
            }
            Next::Then(child) => self.frames.push(child),
            Next::Ask(f, player, kind) => {
                self.frames.push(f);
                self.next_decision += 1;
                // 800.4h: a choice a player who left would make is made by the next player in
                // turn order. Recorded bound: 800.4g (an object's choice: its controller picks
                // another player, an opponent if it was an opponent's) uses the same rule.
                let player = if self.state.player(player).lost.is_some() {
                    self.state.turn_order_from(player).first().copied().unwrap_or(player)
                } else {
                    player
                };
                // 724.1: a player controlled by another has their decisions made by that player.
                let decider = self.state.controlled_by(player).unwrap_or(player);
                self.pending = Some(Pending { id: DecisionId(self.next_decision), decider, for_player: player, kind });
            }
        }
    }

    pub fn pending(&self) -> Option<&Pending> {
        self.pending.as_ref()
    }

    pub fn outcome(&self) -> Option<Outcome> {
        self.state.outcome()
    }

    /// Every acceptable response to the pending decision, in a canonical order (arch: engine.api.legal).
    pub fn legal(&self, out: &mut Vec<Response>) {
        crate::stats::LEGAL.bump();
        out.clear();
        let Some(p) = &self.pending else { return };
        let epoch = self.state.log().len();
        if let Some((e, id, cached)) = self.legal_cache.borrow().as_ref()
            && *e == epoch
            && *id == p.id
        {
            out.extend(cached.iter().cloned());
            return;
        }
        if let Some(frame) = self.frames.last() {
            self.legal_into(frame, &p.kind, out);
        }
        *self.legal_cache.borrow_mut() = Some((epoch, p.id, out.clone()));
    }

    /// Answer the pending decision. On error the game is unchanged.
    pub fn respond(&mut self, id: DecisionId, r: Response) -> Result<(), RulesError> {
        crate::stats::RESPOND.bump();
        let pending = self.pending.as_ref().ok_or(RulesError::GameOver)?;
        if pending.id != id {
            return Err(RulesError::WrongDecision { expected: pending.id });
        }
        let mut legal = Vec::new();
        self.legal(&mut legal);
        if !legal.contains(&r) {
            return Err(RulesError::IllegalResponse);
        }
        self.commands.push(Command::Respond(id, r.clone()));
        self.pending = None;
        let frame = self.frames.pop().expect("the frame that asked");
        let next = self.handle(frame, r);
        self.push(next);
        self.run();
        self.after_action();
        Ok(())
    }

    /// How many host commands the game has taken (a replay's length).
    pub(crate) fn commands_len(&self) -> usize {
        self.commands.len()
    }

    /// 104.3a: a player may concede at any time. Applied outside replacement and `Forbid`
    /// (stress catalog S15).
    pub fn concede(&mut self, p: PlayerId) -> Result<(), RulesError> {
        if self.state.outcome().is_some() {
            return Err(RulesError::GameOver);
        }
        if p.0 >= self.state.players() || self.state.player(p).lost.is_some() {
            return Err(RulesError::NotAPlayer);
        }
        self.commands.push(Command::Concede(p));
        // 603.2: a loss like any other for triggered abilities. 800.4a: the game goes on without
        // them. A decision that was theirs passes on (800.4a priority, 800.4h choices): the frame
        // that asked is stepped again.
        let loss = Event::LoseGame { player: p, reason: LossReason::Concession };
        self.apply_events(alloc::vec![(Cause::Procedure, loss, None)]);
        if self.state.outcome().is_some() {
            self.pending = None;
            self.after_action();
            return Ok(());
        }
        // What leaving caused is carried out before play goes on: returns (610.3), then, as a
        // player would receive priority again, state-based actions and triggers (117.5, 603.3).
        let follow = core::mem::take(&mut self.follow_up);
        let priority = matches!(self.frames.last(), Some(Frame::Priority { .. }));
        let theirs = self.pending.as_ref().is_some_and(|q| q.for_player == p || q.decider == p);
        if priority || theirs || !follow.is_empty() {
            self.pending = None;
            if let Some(Frame::Priority { sba, .. }) = self.frames.last_mut() {
                *sba = true;
            }
            if !follow.is_empty() {
                self.frames.push(crate::events::propose(Cause::Procedure, follow));
            }
            self.run();
        }
        self.after_action();
        Ok(())
    }

    // -----------------------------------------------------------------------------------------
    // Reading

    pub fn db(&self) -> &CardDb {
        &self.db
    }
    pub fn players(&self) -> u8 {
        self.state.players()
    }
    /// 726: the monarch, if there is one.
    pub fn monarch(&self) -> Option<PlayerId> {
        self.state.monarch()
    }
    /// 732.1: day or night (`None`: neither).
    pub fn day_night(&self) -> Option<crate::state::DayNight> {
        self.state.day_night()
    }

    pub fn turn_number(&self) -> u32 {
        self.state.turn_number()
    }
    pub fn active_player(&self) -> PlayerId {
        self.state.active()
    }
    pub fn step(&self) -> Option<Step> {
        self.state.step()
    }
    pub fn life(&self, p: PlayerId) -> i64 {
        self.state.player(p).life
    }
    pub fn battlefield_len(&self) -> usize {
        self.state.battlefield().len()
    }

    pub fn stack_len(&self) -> usize {
        self.state.stack().len()
    }
    /// The object on top of the stack.
    pub fn stack_top(&self) -> Option<ObjectId> {
        self.state.stack().last().copied()
    }
    /// 401.1: a player's library in order, bottom first (the top card last), every card known.
    /// Omniscient, for tests and scenario runners: hidden information, so outside `View` (P8),
    /// which shows only its size and a revealed top.
    pub fn library(&self, p: PlayerId) -> &[ObjectId] {
        &self.state.player(p).library
    }
    /// 106.4: a player's mana pool, by color W U B R G C.
    pub fn pool(&self, p: PlayerId) -> [u32; 6] {
        self.state.player(p).pool()
    }
    /// 106.4: a player's mana unit by unit (`Spend(6 + i)` spends unit i): its color, whether
    /// it's restricted (106.6), and the object that produced it (106.3).
    pub fn mana_units(&self, p: PlayerId) -> Vec<(u8, bool, Option<ObjectId>)> {
        self.state
            .player(p)
            .mana
            .iter()
            .map(|u| (u.color, u.only.is_some(), u.source.as_ref().map(|s| s.object)))
            .collect()
    }
    /// While a cost is being paid: the mana still owed (generic, W U B R G).
    /// The mana still owed by the cost being paid (601.2g–h), also while a mana ability
    /// activated during the payment asks a question.
    pub fn paying(&self) -> Option<(u32, [u32; 5])> {
        self.frames.iter().rev().find_map(|f| match f {
            Frame::Pay(f) => Some(f.owed()),
            _ => None,
        })
    }
    /// What each open payment still owes, outermost first: more than one while a mana ability's own
    /// cost is paid in the middle of another payment (a filter's {1}, 605.3a); `paying` is the last.
    pub fn payments(&self) -> Vec<(u32, [u32; 5])> {
        self.frames
            .iter()
            .filter_map(|f| match f {
                Frame::Pay(f) => Some(f.owed()),
                _ => None,
            })
            .collect()
    }
    /// Whether all the mana of the cost being paid is paid (601.2h), its hybrid symbols matched with
    /// the mana spent on them (107.4e); its other parts may be left. (`paying` at zero doesn't say it:
    /// `paying_hybrid` keeps listing the symbols the spent mana pays.)
    pub fn paying_mana_paid(&self) -> bool {
        self.frames.iter().rev().find_map(|f| match f {
            Frame::Pay(f) => Some(Self::mana_paid(f)),
            _ => None,
        }) == Some(true)
    }
    /// 107.4e: the hybrid symbols of the cost being paid, as color masks (W U B R G from bit 0):
    /// `paying` counts them with the generic mana, but only mana of one of their colors pays them.
    /// ({2/c} symbols aren't listed: any mana can pay them. Nor is anything while mana may be
    /// spent as though it were of any color.)
    pub fn paying_hybrid(&self) -> Vec<u8> {
        self.frames
            .iter()
            .rev()
            .find_map(|f| match f {
                Frame::Pay(f) if f.wild > 0 => Some(Vec::new()),
                Frame::Pay(f) => Some(f.hybrid.iter().copied().filter(|h| h & 0x80 == 0).collect()),
                _ => None,
            })
            .unwrap_or_default()
    }
    /// What the pending decision is about, for hosts describing its options (read-only): the
    /// innermost spell or ability being cast or activated, or the cost being paid.
    /// 601.2f: the mana each way of casting the card being cast would cost now, cost changes
    /// included (a host shows "blitz for {4}{G}{G}" after Henzie's reduction), in the order
    /// `Reason::CastingCost` numbers them.
    pub fn way_costs(&self) -> Vec<tcg_ir::ManaCost> {
        self.frames
            .iter()
            .rev()
            .find_map(|f| match f {
                Frame::Cast(c) => Some(c.way_costs(self)),
                _ => None,
            })
            .unwrap_or_default()
    }

    pub fn decision_context(&self) -> Option<DecisionContext<'_>> {
        self.frames.iter().rev().find_map(|f| match f {
            Frame::Pay(p) => Some(DecisionContext::Pay { parts: p.parts(), source: p.source() }),
            Frame::Cast(c) => Some(c.context()),
            _ => None,
        })
    }
    pub fn battlefield(&self) -> &[ObjectId] {
        self.state.battlefield()
    }
    /// Physical cards in all zones (abilities on the stack aren't cards); for card conservation.
    pub fn card_count(&self) -> u32 {
        self.state.card_count()
    }

    /// The log as seen by an audience (P8): private events are redacted for everyone else.
    pub fn events(&self, a: Audience) -> Vec<Event> {
        visible_to(self.state.log(), self.viewer(a))
    }

    /// The continuation stack, bottom first, as debug text (arch: engine.state-and-events), for host debuggers.
    /// Omniscient: it shows what every frame holds, hidden information included.
    pub fn debug_frames(&self) -> Vec<alloc::string::String> {
        self.frames.iter().map(|f| alloc::format!("{f:?}")).collect()
    }

    pub fn log(&self) -> &[LogEntry] {
        self.state.log()
    }

    /// Why `p` couldn't play the card `o` (in their hand) if they had priority now: the first
    /// rule that stops it (`None`: they could). For hosts explaining greyed-out cards; `legal()`
    /// stays the authority, and is built from the same checks.
    pub fn unplayable(&self, p: PlayerId, o: ObjectId) -> Option<crate::cast::Unplayable> {
        let x = self.state.object(o)?;
        if self.db.def(x.card).has_type(tcg_ir::CardType::Land) {
            let forbidden = self.land_forbidden(p, o, crate::cast::CastFace::Front);
            self.land_check(p).err().or(forbidden.then_some(crate::cast::Unplayable::CantPlayLand))
        } else {
            self.cast_check(p, o).err()
        }
    }

    pub(crate) fn viewer(&self, a: Audience) -> Option<PlayerSet> {
        match a {
            Audience::Omniscient => None,
            Audience::Spectator => Some(PlayerSet::EMPTY),
            Audience::Player(p) => Some(PlayerSet::only(p)),
        }
    }

    /// Hash of the rules state: what rollback restores exactly (arch: engine.api.replay).
    pub fn state_hash(&self) -> Hash128 {
        let mut h = SipHasher128::default();
        self.state.encode(&mut h, false);
        h.finish()
    }

    /// Hash including who knows which hidden card; replays check it too.
    pub fn full_hash(&self) -> Hash128 {
        let mut h = SipHasher128::default();
        self.state.encode(&mut h, true);
        h.finish()
    }

    pub fn replay(&self) -> Replay {
        Replay {
            setup: self.setup.clone(),
            db_hash: self.db.hash(),
            commands: self.commands.clone(),
            final_hash: self.state_hash(),
        }
    }

    pub fn from_replay(db: Arc<CardDb>, r: &Replay) -> Result<Game, ReplayError> {
        if db.hash() != r.db_hash {
            return Err(ReplayError::CardDbMismatch);
        }
        let mut g = Game::new(db, r.setup.clone()).map_err(ReplayError::Setup)?;
        for (index, c) in r.commands.iter().enumerate() {
            let ok = match c {
                Command::Respond(id, resp) => g.respond(*id, resp.clone()).is_ok(),
                Command::Concede(p) => g.concede(*p).is_ok(),
            };
            if !ok {
                return Err(ReplayError::Desync { index });
            }
        }
        if g.state_hash() != r.final_hash {
            return Err(ReplayError::FinalHash);
        }
        Ok(g)
    }

    /// Test support: open, commit and roll back a journal scope (arch: engine.state.scopes).
    #[cfg(test)]
    pub(crate) fn state_mut(&mut self) -> &mut State {
        &mut self.state
    }
}

/// 702.124k: a legendary Background enchantment.
fn is_background(d: &tcg_ir::CardDef) -> bool {
    d.supertypes.contains(&tcg_ir::Supertype::Legendary)
        && d.has_type(tcg_ir::CardType::Enchantment)
        && d.subtypes.iter().any(|s| s == "background")
}

/// One player's commander, as the rules track it (903.8, 903.10a).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CommanderInfo {
    pub owner: PlayerId,
    /// The physical card (`ObjectView::key`).
    pub key: u32,
    /// 903.8: how many times it was cast from the command zone (the tax is {2} for each).
    pub casts: u32,
    /// 903.10a: the combat damage it dealt to each player.
    pub damage: Vec<(PlayerId, u32)>,
}

impl Game {
    /// 903: the commanders of this game (none outside the variant), in seat order.
    pub fn commanders(&self) -> Vec<CommanderInfo> {
        let mut out: Vec<CommanderInfo> = self
            .state
            .commander_cards()
            .iter()
            .map(|&(key, owner)| CommanderInfo {
                owner,
                key,
                casts: self.state.commander_casts_of(key),
                damage: self
                    .state
                    .commander_damage()
                    .iter()
                    .filter(|(i, _, n)| *i == key && *n > 0)
                    .map(|&(_, p, n)| (p, n))
                    .collect(),
            })
            .collect();
        out.sort_by_key(|c| c.owner);
        out
    }
}

/// 903.3, 903.5, 702.124: whether a player's commanders and deck are a legal Commander deck.
fn commander_deck(db: &CardDb, p: &crate::setup::PlayerSetup) -> Result<(), alloc::string::String> {
    use crate::db::CardId;
    use alloc::format;
    use tcg_ir::{Ability, CardType, Supertype};
    let has = |c: CardId, k: &str| db.def(c).abilities.iter().any(|a| matches!(a, Ability::Keyword(n, _) if n == k));
    let name = |c: CardId| db.def(c).name.clone();
    // 903.3, 903.3a: a legendary creature, Vehicle or Spacecraft with P/T, or a card that says so;
    // 702.124k: a legendary Background beside a commander that may choose one.
    let chooses = p.commanders.iter().any(|&c| has(c, "choose-a-background"));
    for &c in &p.commanders {
        let background = chooses && is_background(db.def(c));
        if !background && !db.can_be_commander(c) {
            return Err(format!("{} can't be a commander (903.3)", name(c)));
        }
    }
    match p.commanders.as_slice() {
        [] => return Err("no commander (903.3)".into()),
        [_] => {}
        // 702.124: two commanders need matching partner abilities.
        &[a, b] => {
            let background = |c: CardId| {
                let d = db.def(c);
                d.supertypes.contains(&Supertype::Legendary)
                    && d.has_type(CardType::Enchantment)
                    && d.subtypes.iter().any(|s| s == "background")
            };
            let doctor = |c: CardId| {
                let d = db.def(c);
                d.supertypes.contains(&Supertype::Legendary)
                    && d.has_type(CardType::Creature)
                    && d.subtypes.len() == 2
                    && d.subtypes.iter().any(|s| s == "time")
                    && d.subtypes.iter().any(|s| s == "doctor")
            };
            // 702.124j: each names the other in its partner-with ability.
            let names_other = |c: CardId, other: CardId| {
                db.def(c).abilities.iter().any(|x| match x {
                    Ability::Keyword(k, args) if k == "partner-with" => {
                        matches!(args.first(), Some(tcg_ir::Expr::PredLit(p)) if **p == tcg_ir::Pred::NameIs(name(other)))
                    }
                    _ => false,
                })
            };
            let same_text =
                ["partner-character-select", "partner-father-and-son", "partner-friends-forever", "partner-survivors"]
                    .iter()
                    .any(|k| has(a, k) && has(b, k));
            let ok = (has(a, "partner") && has(b, "partner"))
                || same_text
                || (names_other(a, b) && names_other(b, a))
                || (has(a, "choose-a-background") && background(b))
                || (has(b, "choose-a-background") && background(a))
                || (has(a, "doctors-companion") && doctor(b))
                || (has(b, "doctors-companion") && doctor(a));
            if !ok {
                return Err(format!("{} and {} aren't partners (702.124)", name(a), name(b)));
            }
        }
        _ => return Err("more than two commanders (702.124g)".into()),
    }
    // 903.5a: exactly 100 cards, the commanders included.
    let total = p.deck.len() + p.commanders.len();
    if total != 100 {
        return Err(format!("{total} cards, not 100 (903.5a)"));
    }
    // 903.5c, 702.124c: within the commanders' combined color identity.
    let identity = p.commanders.iter().fold(0u8, |m, &c| m | db.color_identity(c));
    for &c in &p.deck {
        if db.color_identity(c) & !identity != 0 {
            return Err(format!("{} is outside the commander's color identity (903.5c)", name(c)));
        }
        // 903.5d: a basic land type's mana must be within it too.
        for (k, t) in ["plains", "island", "swamp", "mountain", "forest"].iter().enumerate() {
            if db.def(c).subtypes.iter().any(|s| s == t) && identity & (1 << k) == 0 {
                return Err(format!("{} could produce mana outside the color identity (903.5d)", name(c)));
            }
        }
    }
    // 903.5b: singleton by English name, except basic lands and cards that say otherwise.
    let mut counts: alloc::vec::Vec<(alloc::string::String, u32, CardId)> = alloc::vec::Vec::new();
    for &c in p.deck.iter().chain(&p.commanders) {
        let n = name(c);
        match counts.iter_mut().find(|(x, _, _)| *x == n) {
            Some((_, k, _)) => *k += 1,
            None => counts.push((n, 1, c)),
        }
    }
    for (n, k, c) in counts {
        let d = db.def(c);
        let limit = if d.supertypes.contains(&Supertype::Basic) || has(c, "deck-any-number") {
            u32::MAX
        } else {
            d.abilities
                .iter()
                .find_map(|a| match a {
                    Ability::Keyword(k, args) if k == "deck-up-to" => match args.first() {
                        Some(tcg_ir::Expr::Int(n)) => Some(*n as u32),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap_or(1)
        };
        if k > limit {
            return Err(format!("{k} cards named {n} (903.5b)"));
        }
    }
    Ok(())
}

/// The counters a card's own unconditional replacement "this enters with N counters" gives it
/// (614.1c), for a constant N; a keyword's too ("vanishing 2").
fn enters_with_counters(db: &CardDb, d: &tcg_ir::CardDef) -> Vec<(alloc::string::String, u32)> {
    use tcg_ir::{Ability, Change, EventKind, Expr, Pred, ReplaceAction, Rule, ZoneName};
    let mut out = Vec::new();
    let own = d.abilities.iter().map(|a| (a, &[][..]));
    let of_keywords = d.abilities.iter().flat_map(|a| match a {
        Ability::Keyword(k, args) => db.keyword(k).iter().map(|a| (a, args.as_slice())).collect(),
        _ => Vec::new(),
    });
    for (a, args) in own.chain(of_keywords) {
        let Ability::Static { opts, rules } = a.unhidden() else { continue };
        if opts.cond.is_some() || opts.zone.is_some() {
            continue;
        }
        for r in rules {
            if let Rule::Replace { pattern, cond: None, optional: None, action: ReplaceAction::Modify(changes), .. } = r
                && pattern.kind == EventKind::Move
                && pattern.to == Some(ZoneName::Battlefield)
                && matches!(&pattern.object_pred, Some(Pred::Is(e)) if **e == Expr::This)
            {
                for c in changes {
                    let Change::WithCounters(kind, n) = c else { continue };
                    let n = match n {
                        // A keyword's arguments are its first bindings.
                        Expr::Var(b) => args.get(usize::from(b.0)),
                        n => Some(n),
                    };
                    if let Some(Expr::Int(n)) = n
                        && *n > 0
                    {
                        out.push((kind.clone(), *n as u32));
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::CardId;
    use crate::setup::{Limits, Options, PlayerSetup};
    use tcg_ir::{CardDef, CardType, Supertype};

    /// arch: engine.state.scopes: rolling back a journal scope restores the rules-state hash exactly.
    #[test]
    fn rollback_restores_the_rules_state() {
        let forest = CardDef {
            name: "Test Forest".into(),
            oracle_id: None,
            mana_cost: None,
            supertypes: vec![Supertype::Basic],
            types: vec![CardType::Land],
            subtypes: vec!["forest".into()],
            power: None,
            toughness: None,
            colors: Vec::new(),
            loyalty: None,
            abilities: vec![],
            back: None,
            adventure: None,
            prototype: None,
            bestow: None,
            prepare: None,
            modal: false,
            halves: Vec::new(),
        };
        let db = Arc::new(CardDb::new(vec![forest]).unwrap());
        let deck = vec![CardId(0); 30];
        let setup = Setup {
            players: vec![
                PlayerSetup {
                    deck: deck.clone(),
                    battlefield: vec![],
                    hand: vec![],
                    graveyard: vec![],
                    exile: Vec::new(),
                    commanders: Vec::new(),
                },
                PlayerSetup {
                    deck,
                    battlefield: vec![],
                    hand: vec![],
                    graveyard: vec![],
                    exile: Vec::new(),
                    commanders: Vec::new(),
                },
            ],
            seed: 11,
            limits: Limits::default(),
            options: Options::default(),
        };
        let mut g = Game::new(db, setup).unwrap();
        let before = g.state_hash();
        g.state_mut().open_scope();
        let mut legal = Vec::new();
        for _ in 0..30 {
            let Some(p) = g.pending().cloned() else { break };
            g.legal(&mut legal);
            g.respond(p.id, legal[legal.len() - 1].clone()).unwrap();
        }
        assert_ne!(g.state_hash(), before, "the game moved on");
        g.state_mut().rollback_scope();
        assert_eq!(g.state_hash(), before);
        g.state_mut().open_scope();
        g.state_mut().commit_scope();
        assert_eq!(g.state_hash(), before);
    }
}
