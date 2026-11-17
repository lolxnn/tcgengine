//! `tcg-harness`: card pool for tests, a random agent, a scripted driver and a single-threaded
//! game runner. Not linked into embedders.

use std::sync::Arc;

use tcg_engine::{
    CardDb, DecisionKind, Game, GameSetup, ObjView, Pending, PlayerId, PlayerSetup, Response, Status, TargetRef,
    capabilities, util::Pcg64,
};
use tcg_ir::build::*;
use tcg_ir::{Action, CardDef, CardSet, Keyword, PlayerRef, Ref, Selector, Subtype};

/// The MVP card pool (§10.2) plus a few invented cards using the other MVP actions.
pub fn mvp_cards() -> Vec<CardDef> {
    use Keyword::*;
    vec![
        creature("Bramble Bear", "{1}{G}", "bear", 2, 2, &[]),
        creature("Cliffside Roc", "{3}{W}", "bird", 2, 3, &[Flying, Vigilance]),
        creature("Ashen Pup", "{R}", "dog", 1, 1, &[Haste]),
        creature("Brinewatch Sentry", "{1}{U}", "wall", 0, 4, &[Defender, Reach]),
        creature("Hill Ogre", "{2}{R}", "ogre", 3, 3, &[]),
        creature("Mossback Wurm", "{4}{G}{G}", "wurm", 6, 6, &[]),
        instant(
            "Ember Bolt",
            "{R}",
            vec![target("t", any_target())],
            vec![act(Action::DealDamage { amount: tcg_ir::Quantity::Const(3), to: Ref::Target(0) })],
        ),
        instant(
            "Hard No",
            "{U}{U}",
            vec![target("t", Selector::Spell)],
            vec![act(Action::Counter { what: Ref::Target(0) })],
        ),
        instant(
            "Snuff the Spark",
            "{1}{U}",
            vec![target("t", Selector::And(vec![Selector::Spell, Selector::Type(tcg_ir::CardType::Creature)]))],
            vec![act(Action::Counter { what: Ref::Target(0) })],
        ),
        sorcery(
            "Tidal Insight",
            "{2}{U}",
            vec![],
            vec![act(Action::Draw { who: PlayerRef::You, n: tcg_ir::Quantity::Const(2) })],
        ),
        sorcery(
            "Grave Verdict",
            "{2}{B}",
            vec![target("t", creature_permanent())],
            vec![act(Action::Destroy { what: Ref::Target(0) })],
        ),
        instant(
            "Dawn Mending",
            "{W}",
            vec![],
            vec![act(Action::GainLife { who: PlayerRef::You, n: tcg_ir::Quantity::Const(4) })],
        ),
        sorcery(
            "Soul Siphon",
            "{1}{B}",
            vec![target("p", Selector::Player)],
            vec![
                act(Action::LoseLife { who: PlayerRef::Target(0), n: tcg_ir::Quantity::Const(2) }),
                act(Action::GainLife { who: PlayerRef::You, n: tcg_ir::Quantity::Const(2) }),
            ],
        ),
        basic("Plains", Subtype::Plains),
        basic("Island", Subtype::Island),
        basic("Swamp", Subtype::Swamp),
        basic("Mountain", Subtype::Mountain),
        basic("Forest", Subtype::Forest),
    ]
}

fn basic(name: &str, t: Subtype) -> CardDef {
    let mut c = basic_land(name, t);
    c.oracle_id = BASIC_ORACLE_IDS.iter().find(|b| b.0 == name).map(|b| b.1.to_string());
    c
}

/// The M5 architecture-probe cards (§14), as in `cards/probe.card`.
pub fn probe_cards() -> Vec<CardDef> {
    use tcg_ir::*;
    let draw1 = || Effect {
        body: vec![act(Action::Draw { who: PlayerRef::You, n: Quantity::Const(1) })],
        ..Default::default()
    };
    let mut owl = creature("Lantern Owl", "{2}{U}", "bird", 1, 1, &[Keyword::Flying]);
    owl.faces[0].abilities.push(AbilityDef::Triggered {
        trigger: TriggerSpec::ThisEnters,
        condition: None,
        effect: draw1(),
    });
    let surge = instant(
        "Surge of Vigor",
        "{G}",
        vec![target("t", creature_permanent())],
        vec![act(Action::PumpUntilEndOfTurn { what: Ref::Target(0), power: 3, toughness: 3 })],
    );
    let mut sigil = basic_land("Stoneward Sigil", Subtype::Plains);
    {
        let f = &mut sigil.faces[0];
        f.supertypes = TypeBits::EMPTY;
        f.types = TypeBits::of(CardType::Enchantment);
        f.subtypes = vec![];
        f.mana_cost = Some(mana("{1}{W}").unwrap());
        f.abilities = vec![AbilityDef::Static(StaticSpec::Replacement {
            event: EventKind::DamageDealt,
            to: Selector::Is(PlayerRef::You),
            replacement: Replacement::PreventDamage { n: 1 },
            info: EffectInfo::default(),
        })];
    }
    let mut herald = creature("Mournful Herald", "{2}{B}", "spirit", 2, 2, &[]);
    herald.faces[0].abilities.push(AbilityDef::Triggered {
        trigger: TriggerSpec::ThisDies,
        condition: None,
        effect: draw1(),
    });
    let mut set = CardSet::new(vec![owl, surge, sigil, herald]);
    analysis::finalize(&mut set);
    set.cards
}

/// Every real card under `cards/oracle/` plus the MVP and probe sources, compiled by the DSL.
pub fn oracle_db() -> Arc<CardDb> {
    oracle_db_with(Vec::new())
}

/// `oracle_db` plus the lab test creatures.
pub fn oracle_lab_db() -> Arc<CardDb> {
    oracle_db_with(lab_cards())
}

fn oracle_db_with(extra: Vec<CardDef>) -> Arc<CardDb> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../cards");
    let mut files: Vec<String> = std::fs::read_dir(format!("{root}/oracle"))
        .expect("cards/oracle exists")
        .filter_map(|e| e.ok().map(|e| e.path().to_string_lossy().into_owned()))
        .filter(|p| p.ends_with(".card"))
        .collect();
    files.sort();
    files.push(format!("{root}/mvp.card"));
    files.push(format!("{root}/probe.card"));
    let srcs: Vec<(String, String)> =
        files.iter().map(|f| (f.clone(), std::fs::read_to_string(f).expect("readable"))).collect();
    let refs: Vec<(&str, &str)> = srcs.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let mut set = tcg_dsl::compile_with_prelude(&refs).unwrap_or_else(|e| panic!("{}", e[0]));
    set.cards.extend(extra);
    Arc::new(CardDb::from_ir(set, &capabilities()).expect("all card sources are supported"))
}

/// One-mana test creatures, one per combat keyword, for scenario tests ("lab" cards are not
/// real cards and have no Oracle ID).
pub fn lab_cards() -> Vec<CardDef> {
    use Keyword::*;
    use tcg_ir::*;
    let mut v = vec![
        creature("Lab Bear", "{G}", "bear", 2, 2, &[]),
        creature("Lab Red Bear", "{R}", "bear", 2, 2, &[]),
        creature("Lab Blue Bear", "{U}", "bear", 2, 2, &[]),
        creature("Lab Wall", "{W}", "wall", 0, 4, &[]),
        creature("Lab First Striker", "{W}", "soldier", 2, 1, &[FirstStrike]),
        creature("Lab Double Striker", "{W}", "soldier", 2, 2, &[DoubleStrike]),
        creature("Lab Trampler", "{G}", "beast", 4, 4, &[Trample]),
        creature("Lab Deathtoucher", "{B}", "snake", 1, 1, &[Deathtouch]),
        creature("Lab Trample Deathtoucher", "{G}", "beast", 3, 3, &[Trample, Deathtouch]),
        creature("Lab Lifelinker", "{W}", "cleric", 2, 2, &[Lifelink]),
        creature("Lab Menace", "{R}", "devil", 2, 2, &[Menace]),
        creature("Lab Indestructible", "{W}", "golem", 1, 1, &[Indestructible]),
        creature("Lab Pro Red", "{W}", "knight", 2, 2, &[Protection(ProtectionFrom::Color(Color::Red))]),
        creature("Lab Islandwalker", "{U}", "merfolk", 2, 2, &[Landwalk(Subtype::Island)]),
        creature("Lab Hexproof", "{G}", "elf", 1, 1, &[Hexproof]),
    ];
    v.push(instant(
        "Lab Shock",
        "{R}",
        vec![target("t", any_target())],
        vec![act(Action::DealDamage { amount: Quantity::Const(2), to: Ref::Target(0) })],
    ));
    let mut set = CardSet::new(v);
    analysis::finalize(&mut set);
    set.cards
}

/// MVP pool, basics and lab cards.
pub fn lab_db() -> Arc<CardDb> {
    let mut cards = mvp_cards();
    cards.extend(lab_cards());
    Arc::new(CardDb::from_ir(CardSet::new(cards), &capabilities()).expect("lab pool is supported"))
}

/// MVP pool plus the probe cards.
pub fn full_db() -> Arc<CardDb> {
    let mut cards = mvp_cards();
    cards.extend(probe_cards());
    Arc::new(CardDb::from_ir(CardSet::new(cards), &capabilities()).expect("pool is supported"))
}

/// Oracle IDs of the basic lands (Scryfall).
pub const BASIC_ORACLE_IDS: [(&str, &str); 5] = [
    ("Plains", "bc71ebf6-2056-41f7-be35-b2e5c34afa99"),
    ("Island", "b2c6aa39-2d2a-459c-a555-fb48ba993373"),
    ("Swamp", "56719f6a-1a6c-4c0a-8d21-18f7d7350b68"),
    ("Mountain", "a3fb7228-e76b-4e96-a40e-20b5fed75685"),
    ("Forest", "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6"),
];

pub fn mvp_db() -> Arc<CardDb> {
    Arc::new(CardDb::from_ir(CardSet::new(mvp_cards()), &capabilities()).expect("MVP pool is supported"))
}

/// Build a deck from `(name, count)` pairs.
pub fn deck(db: &CardDb, spec: &[(&str, u32)]) -> Vec<tcg_ir::CardId> {
    let mut d = Vec::new();
    for &(name, n) in spec {
        let id = db.find(name).unwrap_or_else(|| panic!("unknown card {name}"));
        d.extend(std::iter::repeat_n(id, n as usize));
    }
    d
}

pub fn setup(db: &CardDb, p0: &[(&str, u32)], p1: &[(&str, u32)], seed: u64) -> GameSetup {
    GameSetup::new(vec![PlayerSetup::new(deck(db, p0)), PlayerSetup::new(deck(db, p1))], seed)
}

/// Picks uniformly among legal responses, with mild biases so games progress.
pub struct RandomAgent {
    rng: Pcg64,
}

impl RandomAgent {
    pub fn new(seed: u64) -> RandomAgent {
        RandomAgent { rng: Pcg64::new(seed as u128, 1) }
    }

    pub fn choose(&mut self, p: &Pending, legal: &[Response]) -> Response {
        if matches!(p.kind, DecisionKind::Mulligan) && self.rng.below(10) < 8 {
            return Response::Keep;
        }
        if matches!(p.kind, DecisionKind::ChooseTarget { .. } | DecisionKind::PayCost { .. })
            && legal.len() > 1
            && self.rng.below(20) != 0
        {
            // Rarely cancel, so rollbacks are exercised but casts usually complete.
            let non_cancel: Vec<_> = legal.iter().filter(|r| **r != Response::Cancel).collect();
            return *non_cancel[self.rng.below(non_cancel.len() as u64) as usize];
        }
        legal[self.rng.below(legal.len() as u64) as usize]
    }
}

/// Run a game between random agents. Calls `each` after every response.
pub fn play_random(db: Arc<CardDb>, setup: GameSetup, seed: u64, max: u32, mut each: impl FnMut(&Game)) -> Game {
    let mut g = Game::new(db, setup).expect("valid setup");
    let mut agent = RandomAgent::new(seed);
    let mut legal = Vec::new();
    for _ in 0..max {
        let Status::Pending(p) = g.status() else { break };
        let p = p.clone();
        g.legal(&mut legal);
        assert!(!legal.is_empty(), "legal() is empty for {p:?}");
        let r = agent.choose(&p, &legal);
        g.respond(p.id, r).expect("legal response accepted");
        each(&g);
    }
    g
}

/// A scripted driver for scenario tests.
pub struct Driver {
    pub g: Game,
    legal: Vec<Response>,
}

impl Driver {
    /// Set up a board: each player gets the listed creatures onto the battlefield by playing
    /// lands and casting them normally (decks are lands plus copies of the wanted cards; seeds are
    /// searched until both opening hands contain what's needed). Stops at player 0's first main
    /// phase once every wanted creature is on the battlefield and player 0's can attack.
    pub fn board(db: Arc<CardDb>, want: [&[&str]; 2], lands: [&str; 2]) -> Driver {
        let decks: Vec<Vec<(&str, u32)>> = (0..2)
            .map(|p| {
                let mut d = vec![(lands[p], 20u32)];
                for &w in want[p] {
                    match d.iter_mut().find(|x| x.0 == w) {
                        Some(x) => x.1 += 4,
                        None => d.push((w, 4)),
                    }
                }
                d
            })
            .collect();
        let need = |p: usize, d: &Driver| -> bool {
            let v = d.g.view(tcg_engine::Audience::Omniscient);
            let names: Vec<String> = v.players[p]
                .hand
                .iter()
                .filter_map(|o| match o {
                    ObjView::Known(k) => Some(d.g.db().name(k.card).to_string()),
                    _ => None,
                })
                .collect();
            let lands_in_hand = names.iter().filter(|n| *n == lands[p]).count();
            let mut left = names.clone();
            want[p].iter().all(|w| match left.iter().position(|n| n == w) {
                Some(i) => {
                    left.remove(i);
                    true
                }
                None => false,
            }) && lands_in_hand >= 2
        };
        let mut d = (0..5000u64)
            .map(|seed| Driver::start(db.clone(), setup(&db, &decks[0], &decks[1], seed)))
            .find(|d| need(0, d) && need(1, d))
            .expect("some seed deals the wanted cards");
        // Instants and sorceries in `want` only have to be in the opening hand.
        let permanent = |w: &str| {
            let id = db.find(w).unwrap_or_else(|| panic!("unknown card {w}"));
            db.set().cards[id.0 as usize].faces[0].types.is_permanent()
        };
        let want_bf: [Vec<&str>; 2] = [
            want[0].iter().copied().filter(|w| permanent(w)).collect(),
            want[1].iter().copied().filter(|w| permanent(w)).collect(),
        ];
        let on_bf = |d: &Driver, p: u8| -> bool {
            let mut have = d.battlefield_names(p);
            want_bf[p as usize].iter().all(|w| match have.iter().position(|n| n == w) {
                Some(i) => {
                    have.remove(i);
                    true
                }
                None => false,
            })
        };
        let mut p0_ready_turn = u32::MAX;
        for _ in 0..40 {
            let p = d.pending().player.0;
            d.advance_until(|d| d.at(p, tcg_engine::Step::Main1));
            d.play_named_land(lands[p as usize]);
            for &w in &want_bf[p as usize] {
                if d.battlefield_names(p).iter().filter(|n| *n == w).count()
                    < want_bf[p as usize].iter().filter(|x| **x == w).count()
                    && d.cast(w, |_| true)
                {
                    d.respond(Response::Pass);
                    d.advance_until(|d| {
                        d.g.view(tcg_engine::Audience::Omniscient).stack.is_empty()
                            && d.pending().kind == DecisionKind::Priority
                    });
                }
            }
            if p == 0 && on_bf(&d, 0) && p0_ready_turn == u32::MAX {
                p0_ready_turn = d.g.turn_number();
            }
            if on_bf(&d, 0) && on_bf(&d, 1) && p == 0 && d.g.turn_number() > p0_ready_turn {
                return d;
            }
            d.respond(Response::Pass);
            let next = 1 - p;
            d.advance_until(|d| d.at(next, tcg_engine::Step::Main1));
        }
        panic!("board not reached");
    }

    /// Start a game where player 0 takes the first turn and both players keep.
    pub fn start(db: Arc<CardDb>, setup: GameSetup) -> Driver {
        let mut d = Driver { g: Game::new(db, setup).expect("valid setup"), legal: Vec::new() };
        d.respond(Response::Player(PlayerId(0)));
        while matches!(d.pending().kind, DecisionKind::Mulligan) {
            d.respond(Response::Keep);
        }
        d
    }

    pub fn pending(&self) -> Pending {
        match self.g.status() {
            Status::Pending(p) => p.clone(),
            s => panic!("no pending decision: {s:?}"),
        }
    }

    pub fn over(&self) -> bool {
        matches!(self.g.status(), Status::Over(_))
    }

    pub fn legal(&mut self) -> Vec<Response> {
        self.g.legal(&mut self.legal);
        self.legal.clone()
    }

    pub fn respond(&mut self, r: Response) {
        let p = self.pending();
        self.g.respond(p.id, r).unwrap_or_else(|e| panic!("{r:?} rejected at {p:?}: {e:?}"));
        self.g.check_invariants().expect("invariants hold");
    }

    /// Respond with the first legal response matching `f`. Returns false if none matches.
    pub fn pick(&mut self, f: impl Fn(&Response) -> bool) -> bool {
        match self.legal().into_iter().find(|r| f(r)) {
            Some(r) => {
                self.respond(r);
                true
            }
            None => false,
        }
    }

    /// Pass priority (and decline attacks/blocks) until `stop` holds or the game ends.
    pub fn advance_until(&mut self, mut stop: impl FnMut(&Driver) -> bool) {
        for _ in 0..10_000 {
            if self.over() || stop(self) {
                return;
            }
            let p = self.pending();
            let r = match p.kind {
                DecisionKind::Priority | DecisionKind::DeclareAttacker | DecisionKind::DeclareBlocker => {
                    if p.kind == DecisionKind::Priority { Response::Pass } else { Response::Done }
                }
                DecisionKind::ChooseObjects { .. } | DecisionKind::OrderTriggers { .. } => self.legal()[0],
                DecisionKind::AssignCombatDamage { max, .. } => Response::Number(max),
                ref k => panic!("advance_until can't answer {k:?}"),
            };
            self.respond(r);
        }
        panic!("advance_until did not converge");
    }

    pub fn at(&self, player: u8, step: tcg_engine::Step) -> bool {
        let v = self.g.view(tcg_engine::Audience::Omniscient);
        let p = self.pending();
        v.step == step
            && p.player == PlayerId(player)
            && p.kind == DecisionKind::Priority
            && v.active == PlayerId(player)
    }

    pub fn card_name(&self, r: &Response) -> Option<String> {
        let id = match *r {
            Response::Cast(o) | Response::PlayLand(o) | Response::Object(o) => o,
            _ => return None,
        };
        let v = self.g.view(tcg_engine::Audience::Omniscient);
        let all =
            v.players.iter().flat_map(|p| p.hand.iter().chain(&p.graveyard)).chain(&v.battlefield).chain(&v.stack);
        all.filter_map(|o| match o {
            ObjView::Known(k) if k.id == id => Some(self.g.db().name(k.card).to_string()),
            _ => None,
        })
        .next()
    }

    /// Play a land with the given name from hand.
    pub fn play_named_land(&mut self, name: &str) -> bool {
        let r = self
            .legal()
            .into_iter()
            .find(|r| matches!(r, Response::PlayLand(_)) && self.card_name(r).as_deref() == Some(name));
        match r {
            Some(r) => {
                self.respond(r);
                true
            }
            None => false,
        }
    }

    /// Answer `Done` if a declaration is still open (it closes itself once nothing else is legal).
    pub fn done_declaring(&mut self) {
        if matches!(self.pending().kind, DecisionKind::DeclareAttacker | DecisionKind::DeclareBlocker) {
            self.respond(Response::Done);
        }
    }

    pub fn play_land(&mut self) -> bool {
        self.pick(|r| matches!(r, Response::PlayLand(_)))
    }

    /// Cast the first card in hand named `name`, choosing targets with `target` and paying
    /// automatically. Returns false if not castable.
    pub fn cast(&mut self, name: &str, target: impl Fn(&TargetRef) -> bool) -> bool {
        let Some(r) = self
            .legal()
            .into_iter()
            .find(|r| matches!(r, Response::Cast(_)) && self.card_name(r).as_deref() == Some(name))
        else {
            return false;
        };
        self.respond(r);
        loop {
            let p = self.pending();
            match p.kind {
                DecisionKind::ChooseTarget { .. } => {
                    let t = self.legal().into_iter().find(|r| matches!(r, Response::Target(t) if target(t)));
                    self.respond(t.expect("a matching target"));
                }
                DecisionKind::PayCost { .. } => self.pay_step(),
                _ => return true,
            }
        }
    }

    /// Activate the first activatable ability of a permanent named `name` controlled by the
    /// deciding player, choosing targets with `target` and paying automatically.
    pub fn activate(&mut self, name: &str, target: impl Fn(&TargetRef) -> bool) -> bool {
        let who = self.pending().player.0;
        let Some(src) = self.find(name, who) else { return false };
        let Some(r) =
            self.legal().into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == src))
        else {
            return false;
        };
        self.respond(r);
        loop {
            let p = self.pending();
            match p.kind {
                DecisionKind::ChooseTarget { .. } => {
                    let t = self.legal().into_iter().find(|r| matches!(r, Response::Target(t) if target(t)));
                    self.respond(t.expect("a matching target"));
                }
                DecisionKind::PayCost { .. } => self.pay_step(),
                _ => return true,
            }
        }
    }

    /// Pass priority until the stack is empty again.
    pub fn resolve_stack(&mut self) {
        self.respond(Response::Pass);
        self.advance_until(|d| {
            d.g.view(tcg_engine::Audience::Omniscient).stack.is_empty() && d.pending().kind == DecisionKind::Priority
        });
    }

    /// One step of an optimal payment (tcg-assist).
    fn pay_step(&mut self) {
        let r = tcg_assist::next_payment_step(&self.g).expect("payable");
        self.respond(r);
    }

    pub fn life(&self, p: u8) -> i32 {
        self.g.view(tcg_engine::Audience::Omniscient).players[p as usize].life
    }

    pub fn battlefield_names(&self, controller: u8) -> Vec<String> {
        let v = self.g.view(tcg_engine::Audience::Omniscient);
        v.battlefield
            .iter()
            .filter_map(|o| match o {
                ObjView::Known(k) if k.controller == PlayerId(controller) => Some(self.g.db().name(k.card).to_string()),
                _ => None,
            })
            .collect()
    }

    pub fn hand_len(&self, p: u8) -> usize {
        self.g.view(tcg_engine::Audience::Omniscient).players[p as usize].hand.len()
    }

    /// (power, toughness, damage) of a battlefield object.
    pub fn pt(&self, id: tcg_engine::ObjectId) -> Option<(i32, i32, u32)> {
        self.g.view(tcg_engine::Audience::Omniscient).battlefield.iter().find_map(|o| match o {
            ObjView::Known(k) if k.id == id => Some((k.power, k.toughness, k.damage)),
            _ => None,
        })
    }

    pub fn graveyard_names(&self, owner: u8) -> Vec<String> {
        let v = self.g.view(tcg_engine::Audience::Omniscient);
        v.players[owner as usize]
            .graveyard
            .iter()
            .filter_map(|o| match o {
                ObjView::Known(k) => Some(self.g.db().name(k.card).to_string()),
                _ => None,
            })
            .collect()
    }

    /// Find a battlefield object by name and controller.
    pub fn find(&self, name: &str, controller: u8) -> Option<tcg_engine::ObjectId> {
        let v = self.g.view(tcg_engine::Audience::Omniscient);
        v.battlefield.iter().find_map(|o| match o {
            ObjView::Known(k) if k.controller == PlayerId(controller) && self.g.db().name(k.card) == name => Some(k.id),
            _ => None,
        })
    }
}
