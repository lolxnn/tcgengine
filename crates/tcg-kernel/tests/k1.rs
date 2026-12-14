//! K1 kernel tests through the public API. Cards here are invented test cards; the harness
//! plays the real K1 pool from `cards/raw/`.

use std::sync::Arc;

use tcg_base::Pcg64;
use tcg_ir::{CardDef, CardType, Supertype};
use tcg_kernel::*;

fn land(name: &str, subtype: &str) -> CardDef {
    CardDef {
        name: name.into(),
        oracle_id: None,
        mana_cost: None,
        supertypes: vec![Supertype::Basic],
        types: vec![CardType::Land],
        subtypes: vec![subtype.into()],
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
    }
}

fn creature(name: &str, p: i32, t: i32) -> CardDef {
    CardDef {
        name: name.into(),
        oracle_id: None,
        mana_cost: tcg_ir::ManaCost::parse("{1}{G}"),
        supertypes: vec![],
        types: vec![CardType::Creature],
        subtypes: vec!["bear".into()],
        power: Some(p),
        toughness: Some(t),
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
    }
}

fn db() -> Arc<CardDb> {
    Arc::new(
        CardDb::new(vec![land("Test Forest", "forest"), creature("Test Bear", 2, 2), creature("Test Giant", 4, 4)])
            .unwrap(),
    )
}

const FOREST: CardId = CardId(0);
const BEAR: CardId = CardId(1);
const GIANT: CardId = CardId(2);

fn setup(seed: u64, p0_board: Vec<CardId>, p1_board: Vec<CardId>) -> Setup {
    let deck = |n| (0..n).map(|i| if i % 3 == 0 { BEAR } else { FOREST }).collect();
    Setup {
        players: vec![
            PlayerSetup {
                deck: deck(40),
                battlefield: p0_board,
                hand: vec![],
                graveyard: vec![],
                exile: Vec::new(),
                commanders: Vec::new(),
            },
            PlayerSetup {
                deck: deck(40),
                battlefield: p1_board,
                hand: vec![],
                graveyard: vec![],
                exile: Vec::new(),
                commanders: Vec::new(),
            },
        ],
        seed,
        limits: Limits::default(),
        options: Options::default(),
    }
}

/// A deterministic random agent over `legal()`.
fn play_random(g: &mut Game, rng: &mut Pcg64, max_decisions: usize) -> usize {
    let mut legal = Vec::new();
    let mut n = 0;
    while let Some(p) = g.pending().cloned() {
        g.legal(&mut legal);
        assert!(!legal.is_empty(), "a pending decision always has a legal response");
        let r = legal[rng.below(legal.len() as u64) as usize].clone();
        g.respond(p.id, r).expect("every legal response is accepted");
        n += 1;
        if n >= max_decisions {
            break;
        }
    }
    n
}

/// Close a declaration if one is still open (a declaration with nothing left to declare closes
/// by itself).
fn done_declaring(g: &mut Game) {
    let p = g.pending().unwrap().clone();
    if matches!(p.kind, DecisionKind::Declare(_)) {
        g.respond(p.id, Response::Done).unwrap();
    }
}

/// Skip to P0's first declare-attackers decision by keeping hands and passing.
fn to_attack(g: &mut Game) {
    let mut legal = Vec::new();
    while let Some(p) = g.pending().cloned() {
        if p.kind == DecisionKind::Declare(DeclareKind::Attackers) {
            return;
        }
        g.legal(&mut legal);
        let r = match &p.kind {
            DecisionKind::ChoosePlayer { .. } => Response::Player(PlayerId(0)),
            DecisionKind::YesNo { .. } => Response::Bool(false),
            _ => legal
                .iter()
                .find(|r| **r == Response::Pass || **r == Response::Done)
                .cloned()
                .unwrap_or(legal[0].clone()),
        };
        g.respond(p.id, r).unwrap();
    }
    panic!("no attack decision");
}

/// CR: 103.1, 103.3, 103.5, 117.4, 104.2a
#[test]
fn random_games_terminate_with_an_outcome() {
    for seed in 0..40 {
        let mut g = Game::new(db(), setup(seed, vec![BEAR, GIANT], vec![BEAR])).unwrap();
        let mut rng = Pcg64::new(u128::from(seed), 99);
        play_random(&mut g, &mut rng, 200_000);
        assert!(g.outcome().is_some(), "seed {seed}: game didn't end");
    }
}

/// CR: 508.1a, 508.1f, 510.1a, 510.2, 120.3a
#[test]
fn unblocked_attacker_deals_damage_to_the_defending_player() {
    let mut g = Game::new(db(), setup(1, vec![GIANT], vec![])).unwrap();
    to_attack(&mut g);
    let giant = g.battlefield()[0];
    let p = g.pending().unwrap().clone();
    g.respond(p.id, Response::Attack { attacker: giant, defender: PlayerId(1) }).unwrap();
    done_declaring(&mut g);
    assert!(g.view(Audience::Omniscient).battlefield[0].tapped, "508.1f");
    // Pass until the damage is dealt.
    while g.life(PlayerId(1)) == 20 {
        let p = g.pending().unwrap().clone();
        let r = if matches!(p.kind, DecisionKind::Declare(_)) { Response::Done } else { Response::Pass };
        g.respond(p.id, r).unwrap();
    }
    assert_eq!(g.life(PlayerId(1)), 16);
}

/// CR: 509.1a, 510.1c, 704.5g
#[test]
fn blocked_attacker_and_blocker_trade_lethal_damage() {
    let mut g = Game::new(db(), setup(2, vec![BEAR], vec![BEAR])).unwrap();
    to_attack(&mut g);
    let (mine, theirs) = (g.battlefield()[0], g.battlefield()[1]);
    let p = g.pending().unwrap().clone();
    g.respond(p.id, Response::Attack { attacker: mine, defender: PlayerId(1) }).unwrap();
    done_declaring(&mut g);
    while !matches!(g.pending().unwrap().kind, DecisionKind::Declare(DeclareKind::Blockers)) {
        let p = g.pending().unwrap().clone();
        g.respond(p.id, Response::Pass).unwrap();
    }
    let p = g.pending().unwrap().clone();
    assert_eq!(p.decider, PlayerId(1));
    g.respond(p.id, Response::Block { blocker: theirs, attacker: mine }).unwrap();
    done_declaring(&mut g);
    while g.battlefield().iter().any(|&o| g.chars(o).is_some_and(|c| c.is(CardType::Creature))) {
        let p = g.pending().unwrap().clone();
        g.respond(p.id, Response::Pass).unwrap();
    }
    assert_eq!(g.life(PlayerId(1)), 20, "a blocked attacker deals no damage to the player");
    assert_eq!(g.view(Audience::Omniscient).players[1].graveyard.len(), 1);
}

/// CR: 704.5b, 121.4
#[test]
fn drawing_from_an_empty_library_loses() {
    let s = Setup {
        players: vec![
            PlayerSetup {
                deck: vec![FOREST; 8],
                battlefield: vec![],
                hand: vec![],
                graveyard: vec![],
                exile: Vec::new(),
                commanders: Vec::new(),
            },
            PlayerSetup {
                deck: vec![FOREST; 40],
                battlefield: vec![],
                hand: vec![],
                graveyard: vec![],
                exile: Vec::new(),
                commanders: Vec::new(),
            },
        ],
        seed: 5,
        limits: Limits::default(),
        options: Options::default(),
    };
    let mut g = Game::new(db(), s).unwrap();
    let mut legal = Vec::new();
    while let Some(p) = g.pending().cloned() {
        g.legal(&mut legal);
        let r = match &p.kind {
            DecisionKind::ChoosePlayer { .. } => Response::Player(PlayerId(1)),
            DecisionKind::YesNo { .. } => Response::Bool(false),
            _ => {
                legal.iter().find(|r| matches!(r, Response::Pass | Response::Done)).cloned().unwrap_or(legal[0].clone())
            }
        };
        g.respond(p.id, r).unwrap();
    }
    assert_eq!(g.outcome(), Some(Outcome::Win(PlayerId(1))));
}

/// CR: 103.5
#[test]
fn london_mulligan_puts_cards_on_the_bottom() {
    let mut g = Game::new(db(), setup(3, vec![], vec![])).unwrap();
    let p = g.pending().unwrap().clone();
    g.respond(p.id, Response::Player(PlayerId(0))).unwrap();
    let p = g.pending().unwrap().clone();
    assert_eq!((p.decider, p.kind.clone()), (PlayerId(0), DecisionKind::YesNo { reason: Reason::Mulligan }));
    g.respond(p.id, Response::Bool(true)).unwrap();
    let p = g.pending().unwrap().clone();
    g.respond(p.id, Response::Bool(false)).unwrap(); // P1 keeps
    let p = g.pending().unwrap().clone();
    assert!(matches!(p.kind, DecisionKind::ChooseObject { reason: Reason::MulliganBottom, remaining: 1, .. }));
    let mut legal = Vec::new();
    g.legal(&mut legal);
    g.respond(p.id, legal[0].clone()).unwrap();
    let p = g.pending().unwrap().clone();
    assert_eq!(p.kind, DecisionKind::YesNo { reason: Reason::Mulligan }, "P0 declares again");
    g.respond(p.id, Response::Bool(false)).unwrap();
    let v = g.view(Audience::Omniscient);
    assert_eq!((v.players[0].hand.len(), v.players[1].hand.len()), (6, 7));
}

/// CR: 400.2 (P8)
#[test]
fn opponents_dont_see_hands_or_draws() {
    let g = Game::new(db(), setup(4, vec![], vec![])).unwrap();
    let mut g = g;
    let p = g.pending().unwrap().clone();
    g.respond(p.id, Response::Player(PlayerId(0))).unwrap();
    let v1 = g.view(Audience::Player(PlayerId(1)));
    assert!(v1.players[0].hand.iter().all(|o| o.card.is_none()));
    assert!(v1.players[1].hand.iter().all(|o| o.card.is_some()));
    let seen_by_p1 = g.events(Audience::Player(PlayerId(1)));
    assert!(seen_by_p1.iter().any(|e| matches!(e, Event::Draw { player: PlayerId(0), card: None })));
    assert!(!seen_by_p1.iter().any(|e| matches!(e, Event::Draw { player: PlayerId(0), card: Some(_) })));
}

#[test]
fn invalid_responses_change_nothing() {
    let mut g = Game::new(db(), setup(6, vec![], vec![])).unwrap();
    let before = g.full_hash();
    let p = g.pending().unwrap().clone();
    assert_eq!(
        g.respond(DecisionId(p.id.0 + 1), Response::Player(PlayerId(0))),
        Err(RulesError::WrongDecision { expected: p.id })
    );
    assert_eq!(g.respond(p.id, Response::Pass), Err(RulesError::IllegalResponse));
    assert_eq!(g.full_hash(), before);
}

/// Replays round-trip; a snapshot taken at any decision resumes to the same game (P3).
#[test]
fn replays_and_snapshots_reproduce_the_game() {
    let mut g = Game::new(db(), setup(7, vec![BEAR], vec![GIANT])).unwrap();
    let mut rng = Pcg64::new(7, 1);
    let mut snapshots = Vec::new();
    let mut legal = Vec::new();
    let mut i = 0;
    while let Some(p) = g.pending().cloned() {
        if i % 7 == 0 {
            snapshots.push((g.clone(), rng));
        }
        g.legal(&mut legal);
        let r = legal[rng.below(legal.len() as u64) as usize].clone();
        g.respond(p.id, r).unwrap();
        i += 1;
    }
    let end = g.full_hash();
    let replayed = Game::from_replay(db(), &g.replay()).unwrap();
    assert_eq!(replayed.full_hash(), end);
    for (mut s, mut r) in snapshots {
        play_random(&mut s, &mut r, usize::MAX);
        assert_eq!(s.full_hash(), end, "a snapshot resumed to a different game");
    }
}

/// arch: engine.api.limits: a limit ends the game in a draw.
#[test]
fn reaching_the_turn_limit_is_a_draw() {
    let mut s = setup(8, vec![], vec![]);
    s.limits.max_turns = 3;
    let mut g = Game::new(db(), s).unwrap();
    let mut legal = Vec::new();
    while let Some(p) = g.pending().cloned() {
        g.legal(&mut legal);
        let r = legal
            .iter()
            .find(|r| matches!(r, Response::Pass | Response::Done | Response::Bool(false)))
            .cloned()
            .unwrap_or(legal[0].clone());
        g.respond(p.id, r).unwrap();
    }
    assert_eq!(g.outcome(), Some(Outcome::LimitDraw { limit: Limit::Turns, turn: 3 }));
}

/// CR: 104.3a
#[test]
fn concession_ends_the_game() {
    let mut g = Game::new(db(), setup(9, vec![], vec![])).unwrap();
    g.concede(PlayerId(0)).unwrap();
    assert_eq!(g.outcome(), Some(Outcome::Win(PlayerId(1))));
    assert!(g.pending().is_none());
    assert_eq!(g.concede(PlayerId(1)), Err(RulesError::GameOver));
}

#[test]
fn unsupported_and_unknown_cards_are_rejected_at_setup() {
    let mut s = setup(10, vec![], vec![]);
    s.players[0].deck.push(CardId(99));
    assert_eq!(Game::new(db(), s).err(), Some(SetupError::UnknownCard(CardId(99))));
    let mut instant = creature("Test Instant", 0, 0);
    instant.types = vec![CardType::Instant];
    instant.power = None;
    let db = Arc::new(CardDb::new(vec![instant]).unwrap());
    assert!(db.support(CardId(0)).unwrap().is_err());
}

/// In a multiplayer game the first mulligan is free: no card goes on the bottom; the second puts
/// one there.
/// CR: 103.5, 103.5c
#[test]
fn the_first_multiplayer_mulligan_is_free() {
    let mut s = setup(3, vec![], vec![]);
    let third = s.players[1].clone();
    s.players.push(third);
    let mut g = Game::new(db(), s).unwrap();
    let p = g.pending().unwrap().clone();
    g.respond(p.id, Response::Player(PlayerId(0))).unwrap();
    // P0 mulligans; P1 and P2 keep.
    let answer = |g: &mut Game, b: bool| {
        let p = g.pending().unwrap().clone();
        assert_eq!(p.kind, DecisionKind::YesNo { reason: Reason::Mulligan });
        g.respond(p.id, Response::Bool(b)).unwrap();
    };
    answer(&mut g, true);
    answer(&mut g, false);
    answer(&mut g, false);
    let p = g.pending().unwrap().clone();
    assert_eq!(p.kind, DecisionKind::YesNo { reason: Reason::Mulligan }, "no card on the bottom: P0 declares again");
    assert_eq!(g.view(Audience::Omniscient).players[0].hand.len(), 7);
    answer(&mut g, true);
    let p = g.pending().unwrap().clone();
    assert!(
        matches!(p.kind, DecisionKind::ChooseObject { reason: Reason::MulliganBottom, remaining: 1, .. }),
        "the second: one"
    );
}
