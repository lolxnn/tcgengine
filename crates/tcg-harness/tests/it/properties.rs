//! K1 exit properties (arch: verification.principle) over the real K1 pool from `cards/raw/`.

use tcg_base::Pcg64;
use tcg_harness::{db, play_out, random_response, random_setup, random_setup_n, repo_root, vanilla_pool};
use tcg_kernel::{
    AttackOption, Audience, DecisionId, Game, Limits, ObjectId, Options, Outcome, PlayerId, Response, RulesError,
};

/// The pool's vanilla cards, read from data: the 5 basic lands, the 11 vanilla creatures of M12,
/// the 7 of Scars of Mirrodin, the 6 of Innistrad, the 3 of Mirrodin Besieged and the 4 of New
/// Phyrexia, 2 drawn by the K8 probe (Expedition Envoy, Horned Turtle), 1 by census r2 (Cylian
/// Elf), 2 by census r3 (Fearless Halberdier, Meng Huo's Horde), 75 imported for the XMage
/// card tests that use them and 237 by scripts/template-cards.py.
#[test]
fn vanilla_pool_is_read_from_oracle_data() {
    let names: Vec<String> = vanilla_pool(&repo_root()).into_iter().map(|c| c.name).collect();
    assert_eq!(names.len(), 353, "{names:?}");
    for n in [
        "Forest",
        "Island",
        "Mountain",
        "Plains",
        "Swamp",
        "Runeclaw Bear",
        "Goblin Piker",
        "Memnite",
        "Alpha Tyrranax",
    ] {
        assert!(names.iter().any(|x| x == n), "{n} missing");
    }
}

/// A vanilla card's color indicator is read: Kobolds of Kher Keep, with no mana symbol, is red.
/// CR: 204.1, 105.2
#[test]
fn vanilla_color_indicator() {
    let pool = vanilla_pool(&repo_root());
    let k = pool.iter().find(|c| c.name == "Kobolds of Kher Keep").unwrap();
    assert_eq!(k.colors, vec![3]);
}

/// Random games terminate with an outcome; at default limits none ends on a limit; card
/// conservation holds (the number of physical cards never changes; tokens aren't cards).
/// How many random games the property tests play: 30 while iterating, `TCG_SEEDS=150` (the
/// commit gate, `scripts/check.sh commit`) for the full sweep.
fn seeds(default: u64) -> u64 {
    std::env::var("TCG_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(default)
}

#[test]
fn random_games_terminate_and_conserve_cards() {
    let db = db();
    // The games run on all cores (tcg_harness::par_seeds): the gate's longest test otherwise.
    let limit_draws = tcg_harness::par_seeds(0..seeds(30), |seed| {
        let mut g = Game::new(db.clone(), random_setup(&db, seed, Limits::default())).unwrap();
        // The runtime invariants after every action (master plan step 6; `tcg run --checked`).
        g.set_checked(true);
        let objects = g.card_count();
        let mut rng = Pcg64::new(u128::from(seed), 3);
        let mut buf = Vec::new();
        let mut n = 0u64;
        let mut last: Vec<String> = Vec::new();
        while let Some(r) = random_response(&g, &mut rng, &mut buf) {
            // A game that stops making progress fails here at once, naming its seed and its last
            // decisions, instead of running until the gate's timeout (a real game takes a few
            // hundred decisions).
            n += 1;
            if n + 16 > tcg_harness::MAX_DECISIONS {
                let p = g.pending().unwrap();
                last.push(format!("turn {} P{} {:?} -> {r:?}", g.turn_number(), p.decider.0, p.kind));
            }
            assert!(
                n < tcg_harness::MAX_DECISIONS,
                "seed {seed}: no end after {n} decisions (a loop?)\n{}",
                last.join("\n")
            );
            let id = g.pending().unwrap().id;
            g.respond(id, r).unwrap();
            assert_eq!(g.card_count(), objects, "seed {seed}: cards appeared or vanished");
        }
        match g.outcome() {
            Some(Outcome::LimitDraw { .. }) => 1,
            Some(_) => 0,
            None => panic!("seed {seed}: no outcome"),
        }
    })
    .into_iter()
    .sum::<u32>();
    assert_eq!(limit_draws, 0, "no real game should reach a default limit");
}

/// The engine assumes nothing about the number of players (800.1): random games with 2 to 6
/// players, under each attack option (802, 803), with players conceding at random moments (800.4),
/// end with an outcome and conserve cards, and replays reproduce them. Multiplayer games are long, so the turns are capped here (a game may
/// end on that limit); `TCG_SEEDS` raises the number of games per player count.
/// CR: 800.1, 800.4a, 802.2, 803.1a, 803.1b, 806.2b, 104.3a
#[test]
fn random_games_with_any_number_of_players() {
    let db = db();
    let attack = [AttackOption::Multiple, AttackOption::Left, AttackOption::Right];
    let limits = Limits { max_turns: 24, ..Limits::default() };
    // Every (players, seed) pair on all cores.
    let n = seeds(3).min(20);
    tcg_harness::par_seeds(0..5 * n, |k| {
        let players = 2 + (k / n) as usize;
        let seed = k % n;
        let options = Options { attack: attack[(seed % 3) as usize], ..Options::default() };
        let mut g = Game::new(db.clone(), random_setup_n(&db, seed, limits, players, options)).unwrap();
        g.set_checked(true);
        let objects = g.card_count();
        let mut rng = Pcg64::new(u128::from(seed), 3);
        let mut buf = Vec::new();
        // 104.3a, 800.4: now and then a random player concedes, whatever is going on.
        let mut quit = Pcg64::new(u128::from(seed), 9);
        while let Some(r) = random_response(&g, &mut rng, &mut buf) {
            if players > 2 && quit.below(400) == 0 {
                let p = PlayerId(quit.below(players as u64) as u8);
                let _ = g.concede(p);
                assert_eq!(g.card_count(), objects, "{players} players, seed {seed}: cards lost on leaving");
                continue;
            }
            let id = g.pending().unwrap().id;
            g.respond(id, r).unwrap();
            assert_eq!(g.card_count(), objects, "{players} players, seed {seed}: cards appeared or vanished");
        }
        assert!(g.outcome().is_some(), "{players} players, seed {seed}: no outcome");
        let again = Game::from_replay(db.clone(), &g.replay()).unwrap();
        assert_eq!(again.full_hash(), g.full_hash(), "{players} players, seed {seed}: replay diverged");
    });
}

/// P3 with four players: a snapshot taken at every decision of the first turns resumes to the
/// same game.
#[test]
fn snapshot_resume_with_four_players() {
    let db = db();
    let limits = Limits { max_turns: 5, ..Limits::default() };
    let mut g = Game::new(db.clone(), random_setup_n(&db, 3, limits, 4, Options::default())).unwrap();
    let mut rng = Pcg64::new(3, 4);
    let mut snaps = Vec::new();
    let mut buf = Vec::new();
    while g.pending().is_some() {
        snaps.push((g.clone(), rng));
        let r = random_response(&g, &mut rng, &mut buf).unwrap();
        let id = g.pending().unwrap().id;
        g.respond(id, r).unwrap();
    }
    let end = g.full_hash();
    assert!(snaps.len() > 50, "too few decisions to be meaningful");
    for (i, (mut s, mut r)) in snaps.into_iter().enumerate() {
        play_out(&mut s, &mut r);
        assert_eq!(s.full_hash(), end, "snapshot {i} diverged");
    }
}

/// P3: a snapshot taken at *every* decision resumes to the same game.
#[test]
fn snapshot_resume_at_every_suspension() {
    let db = db();
    for seed in [1u64, 2] {
        let limits = Limits { max_turns: 6, ..Limits::default() };
        let mut g = Game::new(db.clone(), random_setup(&db, seed, limits)).unwrap();
        let mut rng = Pcg64::new(u128::from(seed), 4);
        let mut snaps = Vec::new();
        let mut buf = Vec::new();
        while g.pending().is_some() {
            // The snapshot includes the agent's RNG as it is *before* this decision.
            snaps.push((g.clone(), rng));
            let r = random_response(&g, &mut rng, &mut buf).unwrap();
            let id = g.pending().unwrap().id;
            g.respond(id, r).unwrap();
        }
        let end = g.full_hash();
        assert!(snaps.len() > 50, "seed {seed}: too few decisions to be meaningful");
        for (i, (mut s, mut r)) in snaps.into_iter().enumerate() {
            play_out(&mut s, &mut r);
            assert_eq!(s.full_hash(), end, "seed {seed}: snapshot {i} diverged");
        }
    }
}

/// Replays reproduce the game exactly; a tampered replay is detected.
#[test]
fn replays_round_trip_and_detect_tampering() {
    let db = db();
    tcg_harness::par_seeds(0..seeds(30).min(30), |seed| {
        let mut g = Game::new(db.clone(), random_setup(&db, seed, Limits::default())).unwrap();
        g.set_checked(true);
        play_out(&mut g, &mut Pcg64::new(u128::from(seed), 5));
        let mut replay = g.replay();
        let again = Game::from_replay(db.clone(), &replay).unwrap();
        assert_eq!(again.full_hash(), g.full_hash());
        replay.setup.seed += 1;
        assert!(Game::from_replay(db.clone(), &replay).is_err(), "seed {seed}: tampering went unnoticed");
    });
}

/// Invalid responses are rejected and change nothing (arch: engine.api.protocol).
#[test]
fn invalid_responses_change_nothing() {
    let db = db();
    let mut g = Game::new(db.clone(), random_setup(&db, 9, Limits::default())).unwrap();
    let mut rng = Pcg64::new(9, 6);
    let mut buf = Vec::new();
    let bogus = [
        Response::Number(999),
        Response::Object(ObjectId(tcg_base::Id { slot: 9999, generation: 0 })),
        Response::Player(PlayerId(7)),
        Response::Attack { attacker: ObjectId(tcg_base::Id { slot: 0, generation: 9 }), defender: PlayerId(0) },
    ];
    for step in 0..400 {
        let Some(r) = random_response(&g, &mut rng, &mut buf) else { break };
        let id = g.pending().unwrap().id;
        let before = g.full_hash();
        let wrong = &bogus[step % bogus.len()];
        if !buf.contains(wrong) {
            assert!(g.respond(id, wrong.clone()).is_err());
        }
        assert_eq!(g.respond(DecisionId(id.0 + 1), r.clone()), Err(RulesError::WrongDecision { expected: id }));
        assert_eq!(g.full_hash(), before);
        g.respond(id, r).unwrap();
    }
}

/// P8: spectators never see a card in a hand; players see their own.
#[test]
fn spectators_never_see_hidden_cards() {
    let db = db();
    let mut g = Game::new(db.clone(), random_setup(&db, 12, Limits::default())).unwrap();
    let mut rng = Pcg64::new(12, 7);
    let mut buf = Vec::new();
    for _ in 0..300 {
        let spectator = g.view(Audience::Spectator);
        assert!(spectator.players.iter().all(|p| p.hand.iter().all(|o| o.card.is_none())));
        let me = g.view(Audience::Player(PlayerId(0)));
        assert!(me.players[0].hand.iter().all(|o| o.card.is_some()));
        let Some(r) = random_response(&g, &mut rng, &mut buf) else { break };
        let id = g.pending().unwrap().id;
        g.respond(id, r).unwrap();
    }
}

/// (arch: verification.golden) The golden game's hash is pinned; CI also checks wasm32 produces the same.
#[test]
fn golden_hash_is_pinned() {
    let hex: String = tcg_golden::golden_hash().iter().map(|b| format!("{b:02x}")).collect();
    // Re-pinned 2026-11-19, twice: the state records creatures removed from combat (802.2a),
    // then players who left the game and the cards that left with them (800.4a). The game itself
    // is unchanged each time (the previous hash returns without the new fields). Re-pinned
    // 2026-11-21: the state records prepared permanents and their copies (723.3); the previous
    // hash returns without them.
    // Re-pinned 2026-11-21 again: the log records excess damage (120.10) and keyword actions
    // (701.22d); the previous hash returns without those events. Again: unblocked attackers
    // (509.1h) are logged; the previous hash returns without them.
    // Re-pinned 2026-11-23: each player's most recent turn is recorded (302.6, summoning
    // sickness); the previous hash returns without that field. Again: the permanents that
    // entered this turn, as they entered (608.2h); the previous hash returns without them.
    // Re-pinned 2026-12-18: compound values hash by their derived encoding instead of their Debug
    // text, and the hashes were completed (engine.state.designed). The game is unchanged: 80 random
    // games' event logs are identical but for a granted ability's identity number.
    assert_eq!(hex, "115736c2c9421756561bd41af58a376d", "if intentional, re-pin here and nowhere else");
}
