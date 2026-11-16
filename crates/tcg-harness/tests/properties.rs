//! Property tests (§12) driven by random agents.

use tcg_assist as _;
use tcg_engine::{DecisionKind, Game, Response, Status};
use tcg_harness::*;

const MIXED: &[(&str, u32)] = &[
    ("Mountain", 7),
    ("Forest", 6),
    ("Island", 7),
    ("Ember Bolt", 4),
    ("Bramble Bear", 4),
    ("Ashen Pup", 3),
    ("Hard No", 3),
    ("Snuff the Spark", 2),
    ("Hill Ogre", 2),
    ("Brinewatch Sentry", 2),
];
const OTHER: &[(&str, u32)] = &[
    ("Plains", 8),
    ("Swamp", 7),
    ("Forest", 5),
    ("Cliffside Roc", 4),
    ("Grave Verdict", 3),
    ("Soul Siphon", 3),
    ("Dawn Mending", 3),
    ("Bramble Bear", 4),
    ("Mossback Wurm", 1),
    ("Tidal Insight", 2),
];

#[test]
fn random_games_terminate_and_hold_invariants() {
    let db = mvp_db();
    let mut finished = 0;
    for seed in 0..60 {
        let s = setup(&db, MIXED, OTHER, seed);
        let g = play_random(db.clone(), s, seed, 20_000, |g| {
            g.check_invariants().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        });
        if matches!(g.status(), Status::Over(_)) {
            finished += 1;
        }
    }
    assert_eq!(finished, 60, "every random game should end (by damage or decking)");
}

#[test]
fn every_legal_response_is_accepted() {
    let db = mvp_db();
    for seed in 0..8 {
        let s = setup(&db, MIXED, OTHER, seed);
        let mut checked = 0;
        play_random(db.clone(), s, seed, 3_000, |g| {
            let Status::Pending(p) = g.status() else { return };
            let mut legal = Vec::new();
            g.legal(&mut legal);
            assert!(!legal.is_empty());
            for r in legal {
                let mut c = g.clone();
                c.respond(p.id, r).unwrap_or_else(|e| panic!("{r:?} rejected: {e:?}"));
                checked += 1;
            }
        });
        assert!(checked > 100);
    }
}

#[test]
fn invalid_responses_leave_state_unchanged() {
    let db = mvp_db();
    let s = setup(&db, MIXED, OTHER, 5);
    let mut g = play_random(db.clone(), s, 5, 200, |_| {});
    let Status::Pending(p) = g.status() else { panic!() };
    let p = p.clone();
    let h = g.state_hash();
    assert!(g.respond(tcg_engine::DecisionId(p.id.0 + 1), Response::Pass).is_err());
    assert!(g.respond(p.id, Response::Number(999)).is_err());
    assert!(g.respond(p.id, Response::Concede(p.player)).is_err());
    assert_eq!(g.state_hash(), h);
}

#[test]
fn replays_round_trip() {
    let db = mvp_db();
    for seed in 0..20 {
        let s = setup(&db, MIXED, OTHER, seed);
        let g = play_random(db.clone(), s, seed, 20_000, |_| {});
        let r = g.replay();
        assert!(!r.checkpoints.is_empty());
        let g2 = Game::from_replay(db.clone(), &r).expect("replay reproduces");
        assert_eq!(g.state_hash(), g2.state_hash(), "seed {seed}");
        assert_eq!(g.replay(), g2.replay());
    }
}

#[test]
fn tampered_replay_is_detected() {
    let db = mvp_db();
    let s = setup(&db, MIXED, OTHER, 3);
    let g = play_random(db.clone(), s, 3, 20_000, |_| {});
    let mut r = g.replay();
    r.setup.seed ^= 1;
    assert!(Game::from_replay(db.clone(), &r).is_err());
}

#[test]
fn same_seed_same_game() {
    let db = mvp_db();
    let a = play_random(db.clone(), setup(&db, MIXED, OTHER, 9), 9, 20_000, |_| {});
    let b = play_random(db.clone(), setup(&db, MIXED, OTHER, 9), 9, 20_000, |_| {});
    assert_eq!(a.state_hash(), b.state_hash());
    let c = play_random(db.clone(), setup(&db, MIXED, OTHER, 10), 10, 20_000, |_| {});
    assert_ne!(a.state_hash(), c.state_hash());
}

/// Journal rollback restores the exact state hash (§12).
#[test]
fn rollback_restores_exact_hash() {
    let db = mvp_db();
    let mut rollbacks = 0;
    for seed in 0..30 {
        let s = setup(&db, MIXED, OTHER, seed);
        let mut g = Game::new(db.clone(), s).unwrap();
        let mut agent = RandomAgent::new(seed);
        let mut legal = Vec::new();
        let mut before_cast = None;
        for _ in 0..20_000 {
            let Status::Pending(p) = g.status() else { break };
            let p = p.clone();
            g.legal(&mut legal);
            let r = agent.choose(&p, &legal);
            if matches!(r, Response::Cast(_)) {
                before_cast = Some(g.state_hash());
            }
            // Whenever a cast is in progress, try cancelling it on a clone.
            if matches!(p.kind, DecisionKind::ChooseTarget { .. } | DecisionKind::PayCost { .. }) {
                let mut c = g.clone();
                c.respond(p.id, Response::Cancel).unwrap();
                assert_eq!(Some(c.state_hash()), before_cast, "seed {seed}");
                c.check_invariants().unwrap();
                rollbacks += 1;
            }
            g.respond(p.id, r).unwrap();
        }
    }
    assert!(rollbacks > 50, "only {rollbacks} rollbacks exercised");
}

#[test]
fn physical_cards_are_conserved() {
    let db = mvp_db();
    let s = setup(&db, MIXED, OTHER, 21);
    let total: usize = 80;
    play_random(db.clone(), s, 21, 20_000, |g| {
        let v = g.view(tcg_engine::Audience::Omniscient);
        let n: usize = v.players.iter().map(|p| p.library as usize + p.hand.len() + p.graveyard.len()).sum::<usize>()
            + v.battlefield.len()
            + v.stack.len()
            + v.exile.len();
        assert_eq!(n, total);
    });
}

#[test]
fn opponents_never_see_hidden_cards() {
    let db = mvp_db();
    let s = setup(&db, MIXED, OTHER, 4);
    let g = play_random(db.clone(), s, 4, 400, |_| {});
    let v = g.view(tcg_engine::Audience::Player(tcg_engine::PlayerId(1)));
    assert!(v.players[0].hand.iter().all(|o| *o == tcg_engine::ObjView::Hidden));
    assert!(v.players[1].hand.iter().all(|o| *o != tcg_engine::ObjView::Hidden));
    // Draw events are redacted for the opponent.
    for (_, e) in g.events(Default::default(), tcg_engine::Audience::Player(tcg_engine::PlayerId(1))) {
        if let tcg_engine::Event::Drew { player, new, .. } = e {
            assert_eq!(new == tcg_engine::ObjectId::HIDDEN, player.0 == 0);
        }
    }
}

/// Snapshots resume anywhere, including mid-cast and mid-combat (P3).
#[test]
fn snapshots_resume_mid_procedure() {
    let db = mvp_db();
    let s = setup(&db, MIXED, OTHER, 13);
    let mut g = Game::new(db.clone(), s).unwrap();
    let mut agent = RandomAgent::new(13);
    let mut legal = Vec::new();
    let mut resumed = 0;
    for i in 0..3_000 {
        let Status::Pending(p) = g.status() else { break };
        let p = p.clone();
        g.legal(&mut legal);
        let r = agent.choose(&p, &legal);
        if i % 7 == 0 || matches!(p.kind, DecisionKind::PayCost { .. } | DecisionKind::DeclareBlocker) {
            #[cfg(feature = "serde")]
            let snap: tcg_engine::Snapshot =
                serde_json::from_str(&serde_json::to_string(&g.snapshot()).unwrap()).unwrap();
            #[cfg(not(feature = "serde"))]
            let snap = g.snapshot();
            let mut h = Game::resume(db.clone(), snap).unwrap();
            assert_eq!(h.state_hash(), g.state_hash());
            h.respond(p.id, r).unwrap();
            let mut g2 = g.clone();
            g2.respond(p.id, r).unwrap();
            assert_eq!(h.state_hash(), g2.state_hash());
            resumed += 1;
        }
        g.respond(p.id, r).unwrap();
    }
    assert!(resumed > 100);
}

#[test]
fn event_retention() {
    let db = mvp_db();
    let s = setup(&db, MIXED, OTHER, 14);
    let mut g = play_random(db.clone(), s, 14, 300, |_| {});
    let end = g.event_cursor();
    let all = g.events(Default::default(), tcg_engine::Audience::Omniscient).count() as u64;
    assert_eq!(all, end.0);
    g.set_event_retention(tcg_engine::Retention::Window(10));
    assert_eq!(g.event_cursor(), end);
    let kept: Vec<_> = g.events(Default::default(), tcg_engine::Audience::Omniscient).collect();
    assert_eq!(kept.len(), 10);
    assert_eq!(kept[0].0.0, end.0 - 10);
}

/// Golden hash: pins the canonical encoding, the hash, the PRNG and the rules together. The same
/// value must come out on every platform (§9); CI runs this on x86-64, aarch64 and wasm32.
#[test]
fn golden_hash() {
    let db = mvp_db();
    let g = play_random(db.clone(), setup(&db, MIXED, OTHER, 42), 42, 20_000, |_| {});
    assert_eq!(db.hash().to_string(), GOLDEN_DB);
    assert_eq!(g.state_hash().to_string(), GOLDEN_GAME);
}
const GOLDEN_DB: &str = "0f135ac2ea685f560863ba8f64ee4541";
const GOLDEN_GAME: &str = "2458f29ad950c7ebb7b43e25dbeba6be";

/// Every cast offered by `legal()` can be paid (engine's Hall check vs. tcg-assist's matching).
#[test]
fn every_offered_cast_is_payable() {
    let db = mvp_db();
    let mut paid = 0;
    for seed in 0..40 {
        let mut g = Game::new(db.clone(), setup(&db, MIXED, OTHER, seed)).unwrap();
        let mut agent = RandomAgent::new(seed);
        let mut legal = Vec::new();
        for _ in 0..20_000 {
            let Status::Pending(p) = g.status() else { break };
            let p = p.clone();
            g.legal(&mut legal);
            let r = agent.choose(&p, &legal);
            g.respond(p.id, r).unwrap();
            if matches!(r, Response::Cast(_)) {
                // Choose targets, then pay entirely with the assistant.
                while let Status::Pending(q) = g.status() {
                    let q = q.clone();
                    match q.kind {
                        DecisionKind::ChooseTarget { .. } => {
                            g.legal(&mut legal);
                            g.respond(q.id, legal[0]).unwrap();
                        }
                        DecisionKind::PayCost { .. } => {
                            tcg_assist::auto_pay(&mut g)
                                .unwrap_or_else(|e| panic!("seed {seed}: offered cast not payable: {e:?}"));
                            paid += 1;
                        }
                        _ => break,
                    }
                }
            }
        }
    }
    assert!(paid > 200, "{paid}");
}

const PROBE_A: &[(&str, u32)] = &[
    ("Island", 6),
    ("Forest", 6),
    ("Mountain", 6),
    ("Lantern Owl", 4),
    ("Surge of Vigor", 4),
    ("Bramble Bear", 4),
    ("Ember Bolt", 4),
    ("Hard No", 2),
    ("Hill Ogre", 4),
];
const PROBE_B: &[(&str, u32)] = &[
    ("Plains", 7),
    ("Swamp", 7),
    ("Forest", 4),
    ("Stoneward Sigil", 3),
    ("Mournful Herald", 6),
    ("Surge of Vigor", 3),
    ("Grave Verdict", 3),
    ("Cliffside Roc", 3),
    ("Bramble Bear", 4),
];

/// M5 gate: triggers, durations, replacement and LKI under random play, all oracles on.
#[test]
fn probe_cards_under_random_play() {
    let db = full_db();
    let mut seen = [0u32; 5];
    for seed in 0..60 {
        let s = setup(&db, PROBE_A, PROBE_B, seed);
        let g = play_random(db.clone(), s, seed, 30_000, |g| {
            g.check_invariants().unwrap_or_else(|e| panic!("seed {seed}: {e}"));
        });
        assert!(matches!(g.status(), Status::Over(_)), "seed {seed} unfinished");
        for (_, e) in g.events(Default::default(), tcg_engine::Audience::Omniscient) {
            match e {
                tcg_engine::Event::AbilityTriggered { .. } => seen[0] += 1,
                tcg_engine::Event::EffectCreated { .. } => seen[1] += 1,
                tcg_engine::Event::EffectsEnded => seen[2] += 1,
                tcg_engine::Event::DamagePrevented { .. } => seen[3] += 1,
                tcg_engine::Event::AbilityRemoved { .. } => seen[4] += 1,
                _ => {}
            }
        }
        // Replays and snapshots still round-trip with triggers and effects in play.
        let r = g.replay();
        assert_eq!(Game::from_replay(db.clone(), &r).unwrap().state_hash(), g.state_hash());
    }
    assert!(seen.iter().all(|&n| n > 20), "{seen:?}");
}

#[test]
fn probe_rollback_and_snapshots() {
    let db = full_db();
    for seed in 0..15 {
        let mut g = Game::new(db.clone(), setup(&db, PROBE_A, PROBE_B, seed)).unwrap();
        let mut agent = RandomAgent::new(seed);
        let mut legal = Vec::new();
        let mut before_cast = None;
        for i in 0..30_000 {
            let Status::Pending(p) = g.status() else { break };
            let p = p.clone();
            g.legal(&mut legal);
            let r = agent.choose(&p, &legal);
            if matches!(r, Response::Cast(_)) {
                before_cast = Some(g.state_hash());
            }
            if matches!(p.kind, DecisionKind::ChooseTarget { .. } | DecisionKind::PayCost { .. }) {
                let mut c = g.clone();
                c.respond(p.id, Response::Cancel).unwrap();
                assert_eq!(Some(c.state_hash()), before_cast, "seed {seed}");
            }
            if i % 11 == 0 || matches!(p.kind, DecisionKind::OrderTriggers { .. }) {
                let mut h = Game::resume(db.clone(), g.snapshot()).unwrap();
                h.respond(p.id, r).unwrap();
                let mut g2 = g.clone();
                g2.respond(p.id, r).unwrap();
                assert_eq!(h.state_hash(), g2.state_hash());
            }
            g.respond(p.id, r).unwrap();
        }
    }
}
