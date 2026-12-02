//! The Commander variant (903; docs/architectures/commander.md), phase by phase.

use tcg_harness::{Driver, P0, P1, Spec};
use tcg_kernel::*;

fn idle(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
}

fn pt(d: &Driver, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let c = d.game.chars(id).unwrap();
    (c.power, c.toughness)
}

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

/// C0: in the command zone only an emblem's abilities function, and another object's that say
/// so (eminence, `:zone command`). A creature card put there loses its static and triggered
/// abilities' effects; one written to function there keeps them.
/// CR: 114.4, 113.6, 408.1
#[test]
fn command_zone_abilities() {
    let src = r#"(card "Test Lord" (cost {G}) (types creature) (pt 2 2)
  (static (affect (permanents (and creature other (controlled-by you))) (modify-pt 1 1)))
  (triggered (enters _ (and creature other (controlled-by you))) (gain-life you 1)))
(card "Test Eminence" (cost {G}) (types creature) (pt 2 2)
  (static :zone command (affect (permanents (and creature (controlled-by you))) (modify-pt 0 2))))
(card "To Command" (cost {G}) (types sorcery)
  (spell (target t (permanents creature)) (move t :to command)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Test Lord", "Test Eminence", "Runeclaw Bear", "Forest", "Forest", "Forest", "Forest"],
            hand: vec!["To Command", "To Command", "Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let lord = d.find(P0, "Test Lord", true);
    let eminence = d.find(P0, "Test Eminence", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    assert_eq!(pt(&d, bear), (Some(3), Some(3)), "the Lord on the battlefield");
    d.cast(P0, "To Command", &[TargetChoice::Object(lord)], vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, bear), (Some(2), Some(2)), "in the command zone, its static ability doesn't function");
    d.cast(P0, "Runeclaw Bear", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 20, "nor its triggered ability");
    d.cast(P0, "To Command", &[TargetChoice::Object(eminence)], vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, bear), (Some(2), Some(4)), "an ability that functions from the command zone does");
    assert_eq!(d.game.view(Audience::Omniscient).command.len(), 2);
    let _ = P1;
}

fn commander_game() -> Options {
    Options {
        commander: Some(CommanderOptions { check_decks: false, ..CommanderOptions::default() }),
        ..Options::default()
    }
}

/// C1: a Commander game begins with each commander in the command zone and 40 life; its owner
/// may cast it from there, for {2} more for each earlier cast from the command zone.
/// CR: 903.6, 903.7, 903.8
#[test]
fn commander_cast_and_tax() {
    let src = r#"(card "To Command" (cost {G}) (types sorcery)
  (spell (target t (permanents creature)) (move t :to command)))"#;
    let mut d = tcg_harness::scenario_with_n(
        cards(src),
        vec![
            Spec {
                battlefield: vec!["Forest"; 7],
                hand: vec!["To Command"],
                commanders: vec!["Melira, Sylvok Outcast"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    let v = d.game.view(Audience::Omniscient);
    assert_eq!((v.players[0].life, v.players[1].life), (40, 40), "903.7");
    let melira = v.command.iter().map(|o| o.id).next().expect("903.6: in the command zone");
    assert!(legal(&d).contains(&Response::Cast(melira)), "903.8: castable from the command zone");
    let untapped = |d: &Driver| {
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .filter(|o| !o.tapped && d.game.chars(o.id).is_some_and(|c| c.is(tcg_ir::CardType::Land)))
            .count()
    };
    d.answer(Response::Cast(melira));
    d.pay(vec![]);
    idle(&mut d);
    assert_eq!(untapped(&d), 5, "the first cast: {{1}}{{G}}");
    let on = d.find(P0, "Melira, Sylvok Outcast", true);
    d.cast(P0, "To Command", &[TargetChoice::Object(on)], vec![]);
    idle(&mut d);
    let back = d.game.view(Audience::Omniscient).command.iter().map(|o| o.id).next().expect("back in the command zone");
    assert!(legal(&d).contains(&Response::Cast(back)));
    d.answer(Response::Cast(back));
    d.pay(vec![]);
    idle(&mut d);
    assert_eq!(untapped(&d), 0, "the second cast: {{1}}{{G}} and {{2}} of tax");
    assert!(d.game.battlefield().iter().any(|&o| d.game.chars(o).is_some_and(|c| c.name.starts_with("Melira"))));
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn yes_no_command_zone(d: &Driver) -> Option<ObjectId> {
    match d.game.pending().map(|p| &p.kind) {
        Some(DecisionKind::YesNo { reason: Reason::CommandZone(o) }) => Some(*o),
        _ => None,
    }
}

/// 903.9b: a commander that would go to its owner's hand may go to the command zone instead (the
/// owner chooses); 903.9a: one put into a graveyard may be put into the command zone as a
/// state-based action, or left there (and not asked again for that object).
/// CR: 903.9a, 903.9b, 704.6d
#[test]
fn commander_returns() {
    let src = r#"(card "To Hand" (cost {G}) (types instant)
  (spell (target t (permanents creature)) (move t :to hand)))"#;
    for (bounce, yes) in [(true, true), (true, false), (false, true), (false, false)] {
        let mut d = tcg_harness::scenario_with_n(
            cards(src),
            vec![
                Spec {
                    battlefield: vec!["Forest"; 3],
                    hand: vec!["To Hand"],
                    commanders: vec!["Melira, Sylvok Outcast"],
                    ..Spec::default()
                },
                Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
            ],
            commander_game(),
        );
        let melira = d.game.view(Audience::Omniscient).command[0].id;
        d.answer(Response::Cast(melira));
        d.pay(vec![]);
        idle(&mut d);
        let on = d.find(P0, "Melira, Sylvok Outcast", true);
        if bounce {
            d.cast(P0, "To Hand", &[TargetChoice::Object(on)], vec![]);
        } else {
            d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
            d.cast(P1, "Shock", &[TargetChoice::Object(on)], vec![]);
        }
        d.pass_until(|g| {
            matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::YesNo { reason: Reason::CommandZone(_) }))
        });
        assert_eq!(d.game.pending().unwrap().decider, P0, "its owner chooses");
        d.answer(Response::Bool(yes));
        idle(&mut d);
        let v = d.game.view(Audience::Omniscient);
        let in_command = v.command.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name.starts_with("Melira")));
        assert_eq!(in_command, yes, "bounce {bounce}: {yes}");
        if !yes {
            let elsewhere = if bounce { &v.players[0].hand } else { &v.players[0].graveyard };
            assert!(elsewhere.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name.starts_with("Melira"))));
            assert!(yes_no_command_zone(&d).is_none(), "not asked again");
        }
    }
}

/// 903.10a: a player dealt enough combat damage by the same commander loses (21; 5 here, set by
/// the option); two commanders (partners) count separately (702.124d).
/// CR: 903.10a, 704.6c, 702.124d
#[test]
fn commander_damage() {
    let options = Options {
        commander: Some(CommanderOptions {
            check_decks: false,
            commander_damage: Some(5),
            ..CommanderOptions::default()
        }),
        ..Options::default()
    };
    let mut d = tcg_harness::scenario_with_n(
        Vec::new(),
        vec![
            Spec {
                battlefield: vec!["Forest"; 6],
                commanders: vec!["Melira, Sylvok Outcast", "Thrun, the Last Troll"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        options,
    );
    for _ in 0..2 {
        let c = d.game.view(Audience::Omniscient).command[0].id;
        d.answer(Response::Cast(c));
        d.pay(vec![]);
        idle(&mut d);
    }
    let attack_all = |d: &mut Driver, turn: u32| {
        d.pass_until(|g| {
            g.turn_number() == turn
                && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers)))
        });
        let mine: Vec<ObjectId> = d
            .game
            .battlefield()
            .iter()
            .copied()
            .filter(|&o| d.game.chars(o).is_some_and(|c| c.is(tcg_ir::CardType::Creature)))
            .collect();
        for a in mine {
            d.answer(Response::Attack { attacker: a, defender: P1 });
        }
        let mut l = Vec::new();
        d.game.legal(&mut l);
        if l.contains(&Response::Done) {
            d.answer(Response::Done);
        }
        d.pass_until(|g| g.step() == Some(Step::EndOfCombat) || g.outcome().is_some());
    };
    attack_all(&mut d, 3);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 34, "2 + 4");
    assert!(d.game.outcome().is_none(), "6 in all, but under 5 from each commander");
    attack_all(&mut d, 5);
    assert!(d.game.outcome().is_some(), "Thrun has now dealt 8: P1 loses");
    assert!(
        d.game
            .log()
            .iter()
            .any(|e| matches!(e.env.event, Event::LoseGame { player: P1, reason: LossReason::CommanderDamage }))
    );
}

/// 903.4: color identity: mana symbols anywhere in the card (hybrid both colors), its other faces
/// (a back face, an Adventure: 903.4d-e).
/// CR: 903.4, 903.4d, 903.4e
#[test]
fn color_identity() {
    let db = tcg_harness::db();
    let id = |n: &str| db.color_identity(db.find(n).unwrap_or_else(|| panic!("{n}")));
    let (w, u, b, r, g) = (1u8, 2u8, 4u8, 8u8, 16u8);
    assert_eq!(id("Melira, Sylvok Outcast"), g);
    assert_eq!(id("Shock"), r);
    assert_eq!(id("Frostburn Weird"), u | r, "hybrid: both colors");
    assert_eq!(id("Civilized Scholar"), u | r, "903.4d: the back face too");
    assert_eq!(id("Order of Midnight"), b, "903.4e: the Adventure too");
    assert_eq!(id("Thrun, the Last Troll"), g, "an activation cost's symbols");
    let _ = w;
}

fn deck_setup(commanders: &[&str], deck: Vec<&str>) -> Result<Game, SetupError> {
    let db = tcg_harness::db();
    let id = |n: &str| db.find(n).unwrap_or_else(|| panic!("{n}"));
    let player = PlayerSetup {
        deck: deck.iter().map(|n| id(n)).collect(),
        battlefield: Vec::new(),
        hand: Vec::new(),
        graveyard: Vec::new(),
        exile: Vec::new(),
        commanders: commanders.iter().map(|n| id(n)).collect(),
    };
    let other =
        PlayerSetup { commanders: vec![id("Melira, Sylvok Outcast")], ..PlayerSetup::deck(vec![id("Forest"); 99]) };
    let setup = Setup {
        players: vec![player, other],
        seed: 1,
        limits: Limits::default(),
        options: Options { commander: Some(CommanderOptions::default()), ..Options::default() },
    };
    Game::new(db, setup)
}

fn deck_error(r: Result<Game, SetupError>) -> String {
    match r {
        Err(SetupError::Commander(e)) => e,
        Err(e) => panic!("{e:?}"),
        Ok(_) => "legal".into(),
    }
}

/// 903.5: Commander deck construction, checked at setup: 100 cards with the commanders, singleton
/// but for basic lands, within the commanders' color identity (basic land types' mana too), a
/// legendary creature as commander, two only as partners.
/// CR: 903.3, 903.5a, 903.5b, 903.5c, 903.5d, 702.124
#[test]
fn commander_decks() {
    let forests = |n: usize| vec!["Forest"; n];
    assert_eq!(deck_error(deck_setup(&["Melira, Sylvok Outcast"], forests(99))), "legal");
    let with = |extra: Vec<&'static str>| {
        let mut d = forests(99 - extra.len());
        d.extend(extra);
        d
    };
    let e = deck_error(deck_setup(&["Melira, Sylvok Outcast"], with(vec!["Runeclaw Bear", "Runeclaw Bear"])));
    assert!(e.contains("903.5b"), "{e}");
    let e = deck_error(deck_setup(&["Melira, Sylvok Outcast"], with(vec!["Shock"])));
    assert!(e.contains("903.5c"), "{e}");
    let e = deck_error(deck_setup(&["Melira, Sylvok Outcast"], with(vec!["Mountain"])));
    assert!(e.contains("903.5c") || e.contains("903.5d"), "{e}");
    let e = deck_error(deck_setup(&["Melira, Sylvok Outcast"], forests(98)));
    assert!(e.contains("903.5a"), "{e}");
    let e = deck_error(deck_setup(&["Runeclaw Bear"], forests(99)));
    assert!(e.contains("903.3"), "{e}");
    let e = deck_error(deck_setup(&["Melira, Sylvok Outcast", "Thrun, the Last Troll"], forests(98)));
    assert!(e.contains("702.124"), "{e}");
}

/// 702.124h, 702.124k: two commanders that both have partner, or one that may choose a Background
/// and a legendary Background enchantment.
/// CR: 702.124h, 702.124k, 702.124c
#[test]
fn partner_decks() {
    let src = r#"(card "Partner A" (cost {G}) (supertypes legendary) (types creature) (pt 1 1) (keyword partner))
(card "Partner B" (cost {R}) (supertypes legendary) (types creature) (pt 1 1) (keyword partner))
(card "Chooser" (cost {G}) (supertypes legendary) (types creature) (pt 1 1) (keyword choose-a-background))
(card "A Background" (cost {R}) (supertypes legendary) (types enchantment) (subtypes background))"#;
    let root = tcg_harness::repo_root();
    let mut pool = tcg_harness::pool(&root);
    pool.extend(cards(src));
    let db = std::sync::Arc::new(CardDb::with_keywords(pool, tcg_harness::keywords(&root)).unwrap());
    let id = |n: &str| db.find(n).unwrap_or_else(|| panic!("{n}"));
    for (a, b) in [("Partner A", "Partner B"), ("Chooser", "A Background")] {
        // 702.124c: the combined identity (G and R) allows a Shock.
        let mut deck = vec![id("Forest"); 97];
        deck.push(id("Shock"));
        let player = PlayerSetup { commanders: vec![id(a), id(b)], ..PlayerSetup::deck(deck) };
        let other =
            PlayerSetup { commanders: vec![id("Melira, Sylvok Outcast")], ..PlayerSetup::deck(vec![id("Forest"); 99]) };
        let setup = Setup {
            players: vec![player, other],
            seed: 1,
            limits: Limits::default(),
            options: Options { commander: Some(CommanderOptions::default()), ..Options::default() },
        };
        let g = Game::new(db.clone(), setup);
        assert!(g.is_ok(), "{a} + {b}: {:?}", g.err());
    }
}

/// C4: random two- and four-player Commander games (20 life, so that some end before the turn
/// limit) end with an outcome, conserve cards (commanders included) and replay to the same game.
/// CR: 903.6, 903.8, 903.9, 903.10a
#[test]
fn random_commander_games() {
    let db = tcg_harness::db();
    let limits = Limits { max_turns: 100, ..Limits::default() };
    let cast: u32 = tcg_harness::par_seeds(0..10u64, |seed| {
        let mut cast = 0u32;
        // 20 life, so random games also reach their ends (at 40 they rarely leave turn limits).
        // Two- and four-player games (903.2).
        let mut setup = tcg_harness::random_commander_setup(&db, seed, limits, if seed % 2 == 0 { 2 } else { 4 });
        if let Some(c) = &mut setup.options.commander {
            c.starting_life = 20;
        }
        let mut g = Game::new(db.clone(), setup).unwrap();
        // The runtime invariants after every action (master plan step 6).
        g.set_checked(true);
        let cards = g.card_count();
        let mut rng = tcg_base::Pcg64::new(u128::from(seed), 5);
        let mut buf = Vec::new();
        while let Some(r) = tcg_harness::random_response(&g, &mut rng, &mut buf) {
            if let Response::Cast(o) = r
                && g.view(Audience::Omniscient).command.iter().any(|x| x.id == o)
            {
                cast += 1;
            }
            let id = g.pending().unwrap().id;
            g.respond(id, r).unwrap();
            assert_eq!(g.card_count(), cards, "seed {seed}: cards appeared or vanished");
        }
        assert!(g.outcome().is_some(), "seed {seed}: no outcome");
        let again = Game::from_replay(db.clone(), &g.replay()).unwrap();
        assert_eq!(again.full_hash(), g.full_hash(), "seed {seed}: replay diverged");
        cast
    })
    .into_iter()
    .sum();
    // Random games rarely kill a commander (few attacks in random decks), so the 903.9 choices are
    // covered by commander_returns; here, that commanders are cast from the command zone.
    assert!(cast > 0, "commanders were cast from the command zone");
}

fn castable(d: &Driver, p: PlayerId, name: &str) -> bool {
    let id = d.game.view(Audience::Omniscient).players[p.0 as usize]
        .hand
        .iter()
        .find(|o| d.game.chars(o.id).is_some_and(|c| c.name == name))
        .map(|o| o.id);
    id.is_some_and(|o| legal(d).contains(&Response::Cast(o)))
}

/// C3: mana of a color in your commander's identity (Command Tower, Arcane Signet): green for
/// Melira, so a red spell can't be paid; a player without a commander gets none (903.4f).
/// CR: 903.4, 903.4f
#[test]
fn commander_identity_mana() {
    let mut d = tcg_harness::scenario_with_n(
        Vec::new(),
        vec![
            Spec {
                battlefield: vec!["Command Tower", "Arcane Signet"],
                hand: vec!["Runeclaw Bear", "Shock"],
                commanders: vec!["Melira, Sylvok Outcast"],
                ..Spec::default()
            },
            Spec {
                battlefield: vec!["Command Tower", "Arcane Signet"],
                hand: vec!["Runeclaw Bear"],
                ..Spec::default()
            },
        ],
        commander_game(),
    );
    assert!(castable(&d, P0, "Runeclaw Bear"), "green from the identity");
    assert!(!castable(&d, P0, "Shock"), "red isn't in Melira's identity");
    d.pass_until(|g| {
        g.active_player() == P1
            && g.step() == Some(Step::PrecombatMain)
            && g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority))
    });
    assert!(!castable(&d, P1, "Runeclaw Bear"), "903.4f: no commander, no mana");
}

/// C3: "commander" in predicates and counts: Bastion Protector's commander creatures, Angelic
/// Field Marshal's lieutenant (you control your commander), Commander's Insignia's count of casts
/// from the command zone.
/// CR: 903.3d, 903.8
#[test]
fn commander_vocabulary() {
    let mut d = tcg_harness::scenario_with_n(
        Vec::new(),
        vec![
            Spec {
                battlefield: [
                    vec!["Forest"; 2],
                    vec!["Bastion Protector", "Angelic Field Marshal", "Commander's Insignia"],
                ]
                .concat(),
                commanders: vec!["Melira, Sylvok Outcast"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    let marshal = d.find(P0, "Angelic Field Marshal", true);
    let protector = d.find(P0, "Bastion Protector", true);
    assert_eq!(pt(&d, marshal), (Some(3), Some(3)), "no commander controlled, no casts yet");
    let melira = d.game.view(Audience::Omniscient).command[0].id;
    d.answer(Response::Cast(melira));
    d.pay(vec![]);
    idle(&mut d);
    let melira = d.find(P0, "Melira, Sylvok Outcast", true);
    assert_eq!(pt(&d, melira), (Some(2 + 2 + 1), Some(2 + 2 + 1)), "Protector's +2/+2 and Insignia's one cast");
    assert_eq!(pt(&d, protector), (Some(4), Some(4)), "not a commander: only the Insignia");
    assert_eq!(pt(&d, marshal), (Some(3 + 2 + 1), Some(3 + 2 + 1)), "lieutenant on");
    assert!(d.game.chars(marshal).unwrap().has("vigilance"));
}

/// C3: eminence, an ability that functions from the command zone (and the battlefield): Arahbo in
/// the command zone gives another Cat +3/+3 at the beginning of combat, once.
/// CR: 113.6, 114.4
#[test]
fn eminence() {
    let mut d = tcg_harness::scenario_with_n(
        Vec::new(),
        vec![
            Spec {
                battlefield: vec!["Charmed Stray"],
                commanders: vec!["Arahbo, Roar of the World"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    let stray = d.find(P0, "Charmed Stray", true);
    assert_eq!(pt(&d, stray), (Some(1), Some(1)));
    let mut targets = 0;
    for _ in 0..10 {
        d.pass_until(|g| {
            g.step() == Some(Step::DeclareAttackers)
                || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. }))
        });
        if !matches!(d.game.pending().map(|p| &p.kind), Some(DecisionKind::ChooseTarget { .. })) {
            break;
        }
        targets += 1;
        d.answer(Response::Target(TargetChoice::Object(stray)));
    }
    assert_eq!(targets, 1, "it triggers once: the battlefield copy doesn't function in the command zone");
    assert_eq!(pt(&d, stray), (Some(4), Some(4)), "+3/+3 from the command zone");
}

/// 702.124j: "partner with [name]": two commanders that name each other; and when one enters, a
/// target player may search their library for the other.
/// CR: 702.124j, 702.124i
#[test]
fn partner_with() {
    let src = r#"(card "Pal A" (cost {G}) (supertypes legendary) (types creature) (pt 1 1) (keyword partner-with (name "Pal B")))
(card "Pal B" (cost {G}) (supertypes legendary) (types creature) (pt 1 1) (keyword partner-with (name "Pal A")))
(card "Pal C" (cost {G}) (supertypes legendary) (types creature) (pt 1 1) (keyword partner-with (name "Pal B")))
(card "Friend D" (cost {G}) (supertypes legendary) (types creature) (pt 1 1) (keyword partner-friends-forever))
(card "Friend E" (cost {G}) (supertypes legendary) (types creature) (pt 1 1) (keyword partner-friends-forever))"#;
    let root = tcg_harness::repo_root();
    let mut pool = tcg_harness::pool(&root);
    pool.extend(cards(src));
    let db = std::sync::Arc::new(CardDb::with_keywords(pool, tcg_harness::keywords(&root)).unwrap());
    let id = |n: &str| db.find(n).unwrap_or_else(|| panic!("{n}"));
    let setup = |a: &str, b: &str| Setup {
        players: vec![
            PlayerSetup { commanders: vec![id(a), id(b)], ..PlayerSetup::deck(vec![id("Forest"); 98]) },
            PlayerSetup { commanders: vec![id("Melira, Sylvok Outcast")], ..PlayerSetup::deck(vec![id("Forest"); 99]) },
        ],
        seed: 1,
        limits: Limits::default(),
        options: Options { commander: Some(CommanderOptions::default()), ..Options::default() },
    };
    assert!(Game::new(db.clone(), setup("Pal A", "Pal B")).is_ok(), "each names the other");
    assert!(Game::new(db.clone(), setup("Friend D", "Friend E")).is_ok(), "the same partner—[text]");
    assert!(
        matches!(Game::new(db.clone(), setup("Pal C", "Pal B")), Err(SetupError::Commander(_))),
        "Pal B names Pal A"
    );
    // The search: Pal A enters; its controller targets themself and finds Pal B.
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Forest"],
            hand: vec!["Pal A"],
            library: Some([vec!["Forest"; 20], vec!["Pal B"]].concat()),
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Pal A", &[], vec![]);
    for _ in 0..10 {
        d.pass_until(|g| {
            g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
                || g.pending().is_some_and(|p| !matches!(p.kind, DecisionKind::Priority))
        });
        let r = match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseTarget { .. }) => Response::Target(TargetChoice::Player(P0)),
            Some(DecisionKind::YesNo { .. }) => Response::Bool(true),
            Some(DecisionKind::ChooseObject { from, .. }) => Response::Object(from[0]),
            _ => break,
        };
        d.answer(r);
    }
    let hand = d.game.view(Audience::Omniscient).players[0].hand.clone();
    assert!(hand.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Pal B")), "found its partner");
}

/// A keyword's predicate parameter shadows a built-in predicate of the same name.
#[test]
fn keyword_parameter_shadows_builtin() {
    let prelude = tcg_lang::load_prelude(
        &(std::fs::read_to_string("../../cards/prelude.card").unwrap()
            + "\n(defkeyword shadow-test ((other pred)) (static (affect (permanents (and creature other)) (modify-pt 1 0))))"),
    )
    .unwrap();
    let kws = prelude.keywords().unwrap();
    let (_, abilities) = kws.iter().find(|(k, _)| k == "shadow-test").unwrap();
    let text = format!("{abilities:?}");
    assert!(text.contains("Param(") && !text.contains("Other"), "{text}");
}

/// 903.8, 702.124d: the casts of one commander, apart from its partner's.
/// CR: 903.8, 702.124d
#[test]
fn commander_casts_per_commander() {
    let src = r#"(card "Cast Counter" (cost {G}) (types sorcery)
  (spell (target t (permanents creature)) (gain-life you (commander-casts t))))
(card "All Casts" (cost {G}) (types sorcery)
  (spell (gain-life you (* 10 (commander-casts you)))))"#;
    let mut d = tcg_harness::scenario_with_n(
        cards(src),
        vec![
            Spec {
                battlefield: vec!["Forest"; 8],
                hand: vec!["Cast Counter", "All Casts"],
                commanders: vec!["Melira, Sylvok Outcast", "Thrun, the Last Troll"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    let melira = d
        .game
        .view(Audience::Omniscient)
        .command
        .iter()
        .find(|o| d.game.chars(o.id).is_some_and(|c| c.name.starts_with("Melira")))
        .unwrap()
        .id;
    d.answer(Response::Cast(melira));
    d.pay(vec![]);
    idle(&mut d);
    let on = d.find(P0, "Melira, Sylvok Outcast", true);
    d.cast(P0, "Cast Counter", &[TargetChoice::Object(on)], vec![]);
    idle(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 41, "Melira: cast once");
    d.cast(P0, "All Casts", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 51, "both commanders: one cast in all");
}

/// 118.9d, 903.8: casting a commander "without paying its mana cost" still pays the commander tax
/// (an additional cost applied to the alternative cost {0}). Found in census c5 (Geode Golem).
/// CR: 118.9d, 903.8
#[test]
fn free_cast_pays_commander_tax() {
    let src = r#"(card "To Command" (cost {G}) (types sorcery)
  (spell (target t (permanents creature)) (move t :to command)))
(card "Free Commander" (cost {0}) (types sorcery)
  (spell (choose c (objects command (and commander (owned-by you))) :by you) (play-free c)))"#;
    let mut d = tcg_harness::scenario_with_n(
        cards(src),
        vec![
            Spec {
                battlefield: vec!["Forest"; 7],
                hand: vec!["To Command", "Free Commander"],
                commanders: vec!["Melira, Sylvok Outcast"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    let untapped = |d: &Driver| {
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .filter(|o| !o.tapped && d.game.chars(o.id).is_some_and(|c| c.is(tcg_ir::CardType::Land)))
            .count()
    };
    let melira = d.game.view(Audience::Omniscient).command.iter().map(|o| o.id).next().unwrap();
    d.answer(Response::Cast(melira));
    d.pay(vec![]);
    idle(&mut d);
    let on = d.find(P0, "Melira, Sylvok Outcast", true);
    d.cast(P0, "To Command", &[TargetChoice::Object(on)], vec![]);
    idle(&mut d);
    assert_eq!(untapped(&d), 4);
    d.cast(P0, "Free Commander", &[], vec![]);
    d.pass_until(|g| {
        matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::ManaAbilities | DecisionKind::Pay { .. }))
            || g.stack_len() == 0
    });
    d.pay(vec![]);
    idle(&mut d);
    assert_eq!(untapped(&d), 2, "{{2}} of tax, no mana cost");
    assert!(d.game.battlefield().iter().any(|&o| d.game.chars(o).is_some_and(|c| c.name.starts_with("Melira"))));
}

/// "Whenever a commander dies": the designation is the card's (903.3), so the permanent that
/// died is read as a commander though it has left the battlefield.
/// CR: 903.3, 603.10a
#[test]
fn commander_dies_trigger() {
    let src = r#"(card "Sac Outlet" (cost {0}) (types sorcery)
  (spell (choose c (permanents (and creature (controlled-by you))) :by you) (sacrifice c)))
(card "Grief Watcher" (cost {0}) (types enchantment)
  (triggered (dies _ commander) (gain-life you 5)))"#;
    let mut d = tcg_harness::scenario_with_n(
        cards(src),
        vec![
            Spec {
                battlefield: vec!["Forest", "Forest", "Grief Watcher"],
                hand: vec!["Sac Outlet"],
                commanders: vec!["Melira, Sylvok Outcast"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    let melira = d.game.view(Audience::Omniscient).command.iter().map(|o| o.id).next().unwrap();
    d.answer(Response::Cast(melira));
    d.pay(vec![]);
    idle(&mut d);
    let on = d.find(P0, "Melira, Sylvok Outcast", true);
    let card = d.find(P0, "Sac Outlet", false);
    d.answer(Response::Cast(card));
    d.pay(vec![]);
    loop {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::YesNo { reason: Reason::CommandZone(_) }) => d.answer(Response::Bool(false)),
            Some(DecisionKind::ChooseObject { .. }) => d.answer(Response::Object(on)),
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            _ => break,
        }
    }
    assert_eq!(d.game.life(P0), 45, "a commander died");
}

/// Jeweled Lotus: three mana of one color, spendable only on your commander (the restriction
/// kept on chosen-color mana, 106.6).
/// CR: 106.6, 903.3
#[test]
fn jeweled_lotus_only_for_your_commander() {
    let src = r#"(card "Green Drop" (cost {G}) (types sorcery) (spell (draw you 1)))"#;
    let d = tcg_harness::scenario_with_n(
        cards(src),
        vec![
            Spec {
                battlefield: vec!["Jeweled Lotus"],
                hand: vec!["Green Drop"],
                commanders: vec!["Melira, Sylvok Outcast"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    let drop = d.find(P0, "Green Drop", false);
    assert!(!legal(&d).contains(&Response::Cast(drop)), "the Lotus's mana can't pay for another spell");
    let melira = d.game.view(Audience::Omniscient).command.iter().map(|o| o.id).next().unwrap();
    assert!(legal(&d).contains(&Response::Cast(melira)), "but can pay for your commander");
}

/// A whole real deck (the owner's, Inspirit): legal as a Commander deck, and four of it play random games to
/// the end or the decision cap without a panic.
/// CR: 903.3, 903.5
#[test]
fn a_whole_real_deck() {
    const DECK: [&str; 99] = [
        "Adarkar Wastes",
        "Alibou, Ancient Witness",
        "All Will Be One",
        "Ancient Den",
        "Arcane Signet",
        "Astral Cornucopia",
        "Battlefield Forge",
        "Buried Ruin",
        "Cascade Bluffs",
        "Chain Reaction",
        "Chaos Warp",
        "Cloud Key",
        "Command Tower",
        "Coretapper",
        "Crystalline Crawler",
        "Cyberdrive Awakener",
        "Darksteel Reactor",
        "Deepglow Skate",
        "Depthshaker Titan",
        "Dispatch",
        "Dreamtide Whale",
        "Empowered Autogenerator",
        "Emry, Lurker of the Loch",
        "Enthusiastic Mechanaut",
        "Etched Oracle",
        "Etherium Sculptor",
        "Everflowing Chalice",
        "Exotic Orchard",
        "Experimental Augury",
        "Flashback",
        "Flooded Strand",
        "Fumigate",
        "Gavel of the Righteous",
        "Glacial Fortress",
        "Glittering Massif",
        "Golem Foundry",
        "Great Furnace",
        "Hallowed Fountain",
        "Hangarback Walker",
        "Insight Engine",
        "Irrigated Farmland",
        "Island",
        "Island",
        "Island",
        "Jhoira, Weatherlight Captain",
        "Kappa Cannoneer",
        "Karn's Bastion",
        "Kilo, Apogee Mind",
        "Long-Range Sensor",
        "Lux Cannon",
        "Magistrate's Scepter",
        "Metalworker",
        "Mistveil Plains",
        "Mountain",
        "Mountain",
        "Mountain",
        "Moxite Refinery",
        "Mystic Monastery",
        "Mystical Tutor",
        "Organic Extinction",
        "Pentad Prism",
        "Perilous Landscape",
        "Phyrexian Metamorph",
        "Plains",
        "Plains",
        "Pull from Tomorrow",
        "Radiant Summit",
        "Reshape",
        "Resourceful Defense",
        "Ripples of Potential",
        "Rugged Prairie",
        "Seat of the Synod",
        "Shivan Reef",
        "Skycloud Expanse",
        "Sol Ring",
        "Solar Array",
        "Spire of Industry",
        "Steam Vents",
        "Steel Overseer",
        "Sulfur Falls",
        "Sunbaked Canyon",
        "Surge Conductor",
        "Swan Song",
        "Swords to Plowshares",
        "Tekuthal, Inquiry Dominus",
        "Temple of Enlightenment",
        "Temple of Epiphany",
        "Temple of Triumph",
        "Tezzeret's Gambit",
        "The Mycosynth Gardens",
        "Thirst for Knowledge",
        "Thought Monitor",
        "Thoughtcast",
        "Threefold Thunderhulk",
        "Thrummingbird",
        "Universal Surveillance",
        "Urza's Saga",
        "Uthros Research Craft",
        "Wake the Past",
    ];
    const INSPIRIT: &str = "Inspirit, Flagship Vessel";
    assert_eq!(deck_error(deck_setup(&[INSPIRIT], DECK.to_vec())), "legal");
    let db = tcg_harness::db();
    let id = |n: &str| db.find(n).unwrap_or_else(|| panic!("{n}"));
    let decisions = tcg_harness::par_seeds(0..12, |seed| {
        let player = || PlayerSetup {
            commanders: vec![id(INSPIRIT)],
            ..PlayerSetup::deck(DECK.iter().map(|n| id(n)).collect())
        };
        let setup = Setup {
            players: (0..4).map(|_| player()).collect(),
            seed,
            limits: Limits::default(),
            options: Options { commander: Some(CommanderOptions::default()), ..Options::default() },
        };
        let mut g = Game::new(db.clone(), setup).expect("a game");
        // The runtime invariants after every action (master plan step 6).
        g.set_checked(true);
        let mut rng = tcg_base::Pcg64::new(u128::from(seed), 5);
        tcg_harness::play_out(&mut g, &mut rng)
    });
    assert!(decisions.iter().all(|&n| n > 100), "{decisions:?}");
}

/// Henzie "Toolbox" Torre: a creature spell of mana value 4 or more has blitz for its mana cost,
/// and blitz costs cost {1} less for each time you've cast your commander from the command zone:
/// after one cast, Craw Wurm ({4}{G}{G}) is blitzed for five mana, which its mana cost can't be.
/// CR: 702.152a, 118.9, 601.2f, 903.8
#[test]
fn blitz_cost_reduced_by_commander_casts() {
    let mut lands = vec!["Swamp", "Mountain"];
    lands.extend(vec!["Forest"; 6]);
    let mut d = tcg_harness::scenario_with_n(
        cards(""),
        vec![
            Spec {
                battlefield: lands,
                hand: vec!["Craw Wurm"],
                commanders: vec!["Henzie \"Toolbox\" Torre"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    let henzie = d.game.view(Audience::Omniscient).command.iter().map(|o| o.id).next().expect("903.6");
    d.answer(Response::Cast(henzie));
    d.pay(vec![]);
    idle(&mut d);
    // Five Forests left: the Wurm's mana cost is six.
    let wurm = d.find(P0, "Craw Wurm", false);
    // (Only blitz can be paid: the way it's cast isn't asked.)
    assert!(legal(&d).contains(&Response::Cast(wurm)), "castable for its reduced blitz cost");
    d.answer(Response::Cast(wurm));
    d.pay(vec![]);
    idle(&mut d);
    let on = d.find(P0, "Craw Wurm", true);
    assert!(d.game.chars(on).is_some_and(|c| c.has("haste")), "blitzed: haste");
    let untapped = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| !o.tapped && d.game.chars(o.id).is_some_and(|c| c.is(tcg_ir::CardType::Land)))
        .count();
    assert_eq!(untapped, 0, "{{4}}{{G}}{{G}} less {{1}}: five Forests");
}

/// 903.4: color identity is the printed symbols: Bloom Tender's "one mana of that color" adds none
/// (`color-mana` by index), Mythos of Vadrok's "if {W}{U} was spent" does (`mana-spent`), a
/// cost's `one-of` of costs isn't a mana choice (Gavel), and "three mana of the same color" names
/// no color (Clockwork Servant).
/// CR: 903.4, 903.4c
#[test]
fn color_identity_is_the_printed_symbols() {
    let db = tcg_harness::db();
    let id = |name: &str| {
        let c = (0..db.len()).map(CardId).find(|&c| db.get(c).is_some_and(|d| d.name == name)).expect(name);
        db.color_identity(c)
    };
    const W: u8 = 1;
    const U: u8 = 2;
    const R: u8 = 8;
    const G: u8 = 16;
    assert_eq!(id("Bloom Tender"), G);
    assert_eq!(id("Coldsteel Heart"), 0);
    assert_eq!(id("Thriving Isle"), U);
    assert_eq!(id("Mythos of Vadrok"), R | W | U);
    assert_eq!(id("Gavel of the Righteous"), 0);
    assert_eq!(id("Clockwork Servant"), 0);
}
