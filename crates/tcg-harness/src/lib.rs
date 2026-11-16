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
        basic_land("Plains", Subtype::Plains),
        basic_land("Island", Subtype::Island),
        basic_land("Swamp", Subtype::Swamp),
        basic_land("Mountain", Subtype::Mountain),
        basic_land("Forest", Subtype::Forest),
    ]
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

/// MVP pool plus the probe cards.
pub fn full_db() -> Arc<CardDb> {
    let mut cards = mvp_cards();
    cards.extend(probe_cards());
    Arc::new(CardDb::from_ir(CardSet::new(cards), &capabilities()).expect("pool is supported"))
}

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
                DecisionKind::AssignCombatDamage { remaining, .. } => Response::Number(remaining),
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
