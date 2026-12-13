//! Census slice c1 (Commander cards): the conversion agents' doubts about kernel behaviour,
//! settled by tests (cards/census/reports/c1-*.json, "doubts").

use tcg_harness::{Driver, P0, P1, Spec};
use tcg_kernel::*;

fn idle(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
}

fn pt(d: &Driver, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let c = d.game.chars(id).unwrap();
    (c.power, c.toughness)
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn commander_game() -> Options {
    Options {
        commander: Some(CommanderOptions { check_decks: false, ..CommanderOptions::default() }),
        ..Options::default()
    }
}

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

/// Master Chef: commander creatures you own have "this creature enters with an additional
/// +1/+1 counter" and "other creatures you control enter with an additional +1/+1 counter".
/// The first must reach the commander as it enters (614.12: the entering object as it would
/// exist on the battlefield).
/// CR: 614.12, 903.3d
#[test]
fn master_chef_counters() {
    let mut d = tcg_harness::scenario_with_n(
        Vec::new(),
        vec![
            Spec {
                battlefield: vec!["Master Chef", "Forest", "Forest", "Forest", "Forest"],
                hand: vec!["Runeclaw Bear"],
                commanders: vec!["Melira, Sylvok Outcast"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    let melira = d.game.view(Audience::Omniscient).command[0].id;
    d.answer(Response::Cast(melira));
    d.pay(vec![]);
    idle(&mut d);
    let melira = d.find(P0, "Melira, Sylvok Outcast", true);
    assert_eq!(pt(&d, melira), (Some(3), Some(3)), "the commander enters with a +1/+1 counter");
    d.cast(P0, "Runeclaw Bear", &[], vec![]);
    idle(&mut d);
    let bear = d.find(P0, "Runeclaw Bear", true);
    assert_eq!(pt(&d, bear), (Some(3), Some(3)), "another creature, through the commander's granted ability");
}

/// W'Kabi: "whenever one or more commanders you control attack": one declaration with two
/// commanders attacking triggers once.
/// CR: 603.2c, 508.1
#[test]
fn wkabi_one_trigger_per_declaration() {
    let mut d = tcg_harness::scenario_with_n(
        Vec::new(),
        vec![
            Spec {
                battlefield: [vec!["Forest"; 4], vec!["Contagion Engine"]].concat(),
                commanders: vec!["W'Kabi, Shield of the Nation", "Melira, Sylvok Outcast"],
                ..Spec::default()
            },
            Spec::default(),
        ],
        commander_game(),
    );
    for _ in 0..2 {
        let c = d.game.view(Audience::Omniscient).command[0].id;
        d.answer(Response::Cast(c));
        d.pay(vec![]);
        idle(&mut d);
    }
    d.pass_until(|g| {
        g.turn_number() == 3
            && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers)))
    });
    let attackers: Vec<ObjectId> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.name.starts_with("W'Kabi") || c.name.starts_with("Melira")))
        .collect();
    assert_eq!(attackers.len(), 2);
    for a in attackers {
        d.answer(Response::Attack { attacker: a, defender: P1 });
    }
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::DeclareBlockers) || g.step() == Some(Step::EndOfCombat));
    let rhinos = d.game.battlefield().iter().filter(|&&o| d.game.chars(o).is_some_and(|c| c.name == "Rhino")).count();
    assert_eq!(rhinos, 1, "once per declaration");
}

/// Jyoti: "land creatures you control get +X/+X, where X is Jyoti's power": with Jyoti gone
/// when the ability resolves, X is its last known power.
/// CR: 608.2h, 113.7a
#[test]
fn jyoti_power_after_it_left() {
    let src = r#"(card "Test Arbor" (types land creature) (subtypes forest dryad) (pt 1 1))
(card "To Hand" (cost {G}) (types instant)
  (spell (target t (permanents creature)) (move t :to hand)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Jyoti, Moag Ancient", "Test Arbor", "Forest"],
            hand: vec!["To Hand"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let jyoti = d.find(P0, "Jyoti, Moag Ancient", true);
    let arbor = d.find(P0, "Test Arbor", true);
    d.pass_until(|g| {
        g.step() == Some(Step::BeginningOfCombat)
            && g.stack_len() == 1
            && g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority))
    });
    d.cast(P0, "To Hand", &[TargetChoice::Object(jyoti)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(!d.game.battlefield().contains(&jyoti), "bounced in response");
    assert_eq!(pt(&d, arbor), (Some(3), Some(3)), "X is Jyoti's last known power, 2");
}

/// A computed number of targets: Nyssa of Traken sacrifices artifacts, then taps up to that many
/// target creatures and draws that many cards. With two sacrificed it may target two but not
/// three; with no target chosen it still draws (found by the c1 review: the count was once
/// silently compiled as exactly one target).
/// CR: 601.2c, 115.1, 603.12
#[test]
fn computed_target_count() {
    for choose in [0usize, 2] {
        let mut d = tcg_harness::scenario(
            Spec { battlefield: vec!["Nyssa of Traken", "Contagion Engine", "Contagion Engine"], ..Spec::default() },
            Spec { battlefield: vec!["Runeclaw Bear", "Runeclaw Bear", "Runeclaw Bear"], ..Spec::default() },
        );
        let nyssa = d.find(P0, "Nyssa of Traken", true);
        let bears: Vec<ObjectId> = d
            .game
            .battlefield()
            .iter()
            .copied()
            .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
            .collect();
        d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
        d.answer(Response::Attack { attacker: nyssa, defender: P1 });
        if legal(&d).contains(&Response::Done) {
            d.answer(Response::Done);
        }
        let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
        let mut picked = 0;
        let mut offered_more = false;
        for _ in 0..30 {
            d.pass_until(|g| {
                g.pending().is_some_and(|p| !matches!(p.kind, DecisionKind::Priority | DecisionKind::Declare(_)))
                    || g.step() == Some(Step::DeclareBlockers)
                    || g.step() == Some(Step::EndOfCombat)
            });
            let kind = d.game.pending().map(|p| p.kind.clone());
            let r = match kind {
                // The sacrifice choice: both Engines (then the choice ends by itself or by Done).
                Some(DecisionKind::ChooseObject { from, .. }) => {
                    let l = legal(&d);
                    match from.iter().find(|o| l.contains(&Response::Object(**o))) {
                        Some(o) if d.game.chars(*o).is_some_and(|c| c.name == "Contagion Engine") => {
                            Response::Object(*o)
                        }
                        _ => Response::Done,
                    }
                }
                Some(DecisionKind::ChooseTarget { .. }) => {
                    let l = legal(&d);
                    if picked < choose {
                        picked += 1;
                        Response::Target(TargetChoice::Object(bears[picked - 1]))
                    } else {
                        offered_more |= l.iter().any(|r| matches!(r, Response::Target(_)));
                        Response::Done
                    }
                }
                _ => break,
            };
            d.answer(r);
        }
        idle(&mut d);
        let v = d.game.view(Audience::Omniscient);
        assert_eq!(v.players[0].hand.len(), hand + 2, "{choose} targets: two artifacts sacrificed, two cards drawn");
        let tapped = v.battlefield.iter().filter(|o| bears.contains(&o.id) && o.tapped).count();
        assert_eq!(tapped, choose);
        if choose == 2 {
            assert!(!offered_more, "at most two targets: no third offered");
        }
    }
}

/// "X target creatures" (exactly X, announced as the spell is cast): with X = 2 the second
/// target can't be skipped.
/// CR: 601.2b, 601.2c
#[test]
fn exactly_x_targets() {
    let src = r#"(card "X Taps" (cost {X}{U}) (types sorcery)
  (spell (target ts creature-permanent :count x) (tap ts)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Island"; 3], hand: vec!["X Taps"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Runeclaw Bear", "Runeclaw Bear"], ..Spec::default() },
    );
    let bears: Vec<ObjectId> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .collect();
    let card = d.find(P0, "X Taps", false);
    d.answer(Response::Cast(card));
    d.answer(Response::Number(2));
    assert!(matches!(d.pending(), DecisionKind::ChooseTarget { .. }), "{:?}", d.pending());
    d.answer(Response::Target(TargetChoice::Object(bears[0])));
    assert!(!legal(&d).contains(&Response::Done), "exactly two: the second can't be skipped");
    d.answer(Response::Target(TargetChoice::Object(bears[1])));
    d.pay(vec![]);
    idle(&mut d);
    let tapped =
        d.game.view(Audience::Omniscient).battlefield.iter().filter(|o| bears.contains(&o.id) && o.tapped).count();
    assert_eq!(tapped, 2);
}

/// "A card in your graveyard that was put there from the battlefield this turn" (Othelm,
/// Sigardian Outcast): a creature that died this turn can be returned; one already in the
/// graveyard before this turn can't be targeted.
/// CR: 400.7, 700.4
#[test]
fn arrived_this_turn() {
    let mut d = tcg_harness::scenario(
        Spec {
            battlefield: vec!["Othelm, Sigardian Outcast", "Runeclaw Bear", "Mountain", "Forest", "Forest"],
            hand: vec!["Shock"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let old = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    let bear = d.find(P0, "Runeclaw Bear", true);
    let othelm = d.find(P0, "Othelm, Sigardian Outcast", true);
    d.cast(P0, "Shock", &[TargetChoice::Object(bear)], vec![]);
    idle(&mut d);
    let died = d.game.view(Audience::Omniscient).players[0]
        .graveyard
        .iter()
        .map(|o| o.id)
        .find(|&o| o != old && d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .expect("died");
    d.activate(othelm);
    let DecisionKind::ChooseTarget { among, .. } = d.pending() else { panic!("{:?}", d.pending()) };
    assert!(among.contains(&TargetChoice::Object(died)), "put there from the battlefield this turn");
    assert!(!among.contains(&TargetChoice::Object(old)), "already there before this turn");
    d.answer(Response::Target(TargetChoice::Object(died)));
    d.pay(vec![]);
    idle(&mut d);
    assert!(
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .any(|o| o.tapped && d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear")),
        "back, tapped"
    );
}

/// Ghost of Ramirez DePietro: "a card in a graveyard that was discarded or put there from a
/// library this turn": a discarded card and a milled card are offered, a card already there
/// isn't.
/// CR: 400.7, 701.9a, 701.17a
#[test]
fn discarded_or_milled_this_turn() {
    let src = r#"(card "Toss And Mill" (cost {U}) (types sorcery)
  (spell (choose c (cards-in you hand) :by you) (discard c) (mill you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Ghost of Ramirez DePietro", "Island"],
            hand: vec!["Toss And Mill", "Runeclaw Bear"],
            graveyard: vec!["Shock"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let ghost = d.find(P0, "Ghost of Ramirez DePietro", true);
    let old = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.cast(P0, "Toss And Mill", &[], vec![]);
    for _ in 0..5 {
        d.pass_until(|g| {
            g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
                || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. }))
        });
        let Some(DecisionKind::ChooseObject { from, .. }) = d.game.pending().map(|p| p.kind.clone()) else { break };
        let bear = from
            .iter()
            .copied()
            .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
            .unwrap_or(from[0]);
        d.answer(Response::Object(bear));
    }
    let gy: Vec<ObjectId> = d.game.view(Audience::Omniscient).players[0].graveyard.iter().map(|o| o.id).collect();
    assert_eq!(gy.len(), 4, "Shock, the sorcery, the discarded Bear, the milled card");
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: ghost, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| {
        g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. }))
            || g.step() == Some(Step::EndOfCombat)
    });
    let Some(DecisionKind::ChooseTarget { among, .. }) = d.game.pending().map(|p| p.kind.clone()) else {
        panic!("{:?}", d.game.pending())
    };
    let sorcery = gy.iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Toss And Mill")).unwrap();
    let offered: Vec<ObjectId> = among
        .iter()
        .filter_map(|t| match t {
            TargetChoice::Object(o) => Some(*o),
            _ => None,
        })
        .collect();
    assert_eq!(offered.len(), 2, "the discarded and the milled card: {offered:?}");
    assert!(!offered.contains(&old) && !offered.contains(&sorcery), "not one already there, not one that resolved");
}

/// "Must be blocked if able" (Irresistible Prey): the defending player can't finish declaring
/// blockers without blocking it while a creature could, and any one blocker satisfies it.
/// CR: 509.1c
#[test]
fn must_be_blocked() {
    let mut d = tcg_harness::scenario(
        Spec { battlefield: vec!["Runeclaw Bear", "Forest"], hand: vec!["Irresistible Prey"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Runeclaw Bear"], ..Spec::default() },
    );
    let mine = d.find(P0, "Runeclaw Bear", true);
    let theirs: Vec<ObjectId> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| o != mine && d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .collect();
    d.cast(P0, "Irresistible Prey", &[TargetChoice::Object(mine)], vec![]);
    idle(&mut d);
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: mine, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))));
    assert!(!legal(&d).contains(&Response::Done), "it must be blocked");
    d.answer(Response::Block { blocker: theirs[0], attacker: mine });
    assert!(legal(&d).contains(&Response::Done), "one blocker is enough");
}

/// Discarding to hand size at cleanup is discarding (514.1, 701.9a): Sangromancer's "whenever an
/// opponent discards a card" triggers on it, and the triggers are put on the stack in that
/// cleanup step, which gives priority and is followed by another (514.3a). Both found in census
/// c2: the discard had a cause of its own, and cleanup ignored waiting triggers.
/// CR: 514.1, 514.3a, 701.9a
#[test]
fn cleanup_discard_is_a_discard() {
    let mut d = tcg_harness::scenario(
        Spec { battlefield: vec!["Sangromancer"], ..Spec::default() },
        Spec { hand: vec!["Runeclaw Bear", "Runeclaw Bear"], ..Spec::default() },
    );
    // P1 has 7 + 2 cards and draws on turn 2: three discards at P1's cleanup.
    let mut asked = 0;
    for _ in 0..40 {
        d.pass_until(|g| {
            g.turn_number() == 3 || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::YesNo { .. }))
        });
        if d.game.turn_number() == 3 {
            break;
        }
        asked += 1;
        d.answer(Response::Bool(true));
    }
    assert_eq!(asked, 3, "one trigger per discarded card, resolved during turn 2's cleanup");
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 29);
}

/// "Entered this turn" counts tokens created this turn (they come from no zone), and not
/// permanents that were there before.
/// CR: 111.1, 400.7
#[test]
fn tokens_arrive_this_turn() {
    let src = r#"(card "Make Bear" (cost {G}) (types sorcery)
  (spell (create-tokens 1 (token "Bear" (types creature) (subtypes bear) (colors green) (pt 2 2)))))
(card "Count New" (cost {G}) (types sorcery)
  (spell (gain-life you (count (permanents (and creature (arrived-this-turn)))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Runeclaw Bear", "Forest", "Forest"],
            hand: vec!["Make Bear", "Count New"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Make Bear", &[], vec![]);
    idle(&mut d);
    d.cast(P0, "Count New", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 21, "the token, not the Bear from before");
}

/// Granting a keyword the casting rules read from the card before it is cast (convoke) to spells
/// is refused: it would compile and do nothing (We Ride at Dawn, census c2). A keyword that works
/// on the stack (lifelink) may be granted.
#[test]
fn casting_keywords_granted_to_spells_are_refused() {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let grant = |k: &str| {
        format!(
            r#"(card "G" (cost {{W}}) (types enchantment) (static (affect (spells (controlled-by you)) (add-ability (keyword {k})))))"#
        )
    };
    let e = tcg_lang::compile_source(&grant("convoke"), &prelude).unwrap_err();
    assert!(format!("{e:?}").contains("granting convoke to spells"), "{e:?}");
    assert!(tcg_lang::compile_source(&grant("lifelink"), &prelude).is_ok());
}

/// 508.3b: "whenever a player attacks [a player]": once per attacked player in a declaration,
/// binding that player; "whenever a player attacks you" triggers for its controller only.
/// CR: 508.3b, 508.3d
#[test]
fn player_attacked_triggers() {
    let src = r#"(card "Per Player Watcher" (cost {W}) (types enchantment)
  (triggered (one-or-more (attacks _ creature :defender (_ (players)))) (gain-life you 1)))
(card "Attacked Watcher" (cost {W}) (types enchantment)
  (triggered (one-or-more (attacks _ creature :defender (_ you))) (gain-life you 5)))"#;
    let sides = vec![
        Spec {
            battlefield: vec!["Runeclaw Bear", "Runeclaw Bear", "Runeclaw Bear", "Per Player Watcher"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Attacked Watcher"], ..Spec::default() },
        Spec { battlefield: vec!["Attacked Watcher"], ..Spec::default() },
    ];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    let bears: Vec<ObjectId> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .collect();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: bears[0], defender: P1 });
    d.answer(Response::Attack { attacker: bears[1], defender: P1 });
    d.answer(Response::Attack { attacker: bears[2], defender: tcg_harness::P2 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| {
        g.step() == Some(Step::DeclareBlockers) && g.stack_len() == 0
            || g.step() == Some(Step::CombatDamage)
            || g.step() == Some(Step::EndOfCombat)
    });
    let life: Vec<i64> = d.game.view(Audience::Omniscient).players.iter().map(|p| p.life).collect();
    assert_eq!(life[0], 22, "two players attacked: twice, not once per creature");
    assert_eq!(life[1], 25, "P1 was attacked: once, for two creatures");
    assert_eq!(life[2], 25, "P2 was attacked");
}

/// Archnemesis: "whenever you attack enchanted player, that player loses 2 life; you draw a card
/// and gain 2 life".
/// CR: 508.3b, 303.4
#[test]
fn archnemesis() {
    let mut d = tcg_harness::scenario(
        Spec {
            battlefield: vec!["Runeclaw Bear", "Island", "Swamp", "Swamp"],
            hand: vec!["Archnemesis"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Archnemesis", &[TargetChoice::Player(P1)], vec![]);
    idle(&mut d);
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::DeclareBlockers) && g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!((v.players[0].life, v.players[1].life), (22, 18));
    assert_eq!(v.players[0].hand.len(), hand + 1);
}

/// "For each opponent, up to one target creature that player controls": a computed number of
/// targets with at most one per player.
/// CR: 601.2c, 115.1
#[test]
fn one_target_per_player() {
    let src = r#"(card "Tap Each" (cost {U}) (types sorcery)
  (spell (target ts (permanents (and creature (controlled-by (opponents)))) :up-to (count (opponents)) :one-each controller)
    (tap ts)))"#;
    let sides = vec![
        Spec { battlefield: vec!["Island"], hand: vec!["Tap Each"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Runeclaw Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    ];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    let of = |d: &Driver, p: PlayerId| -> Vec<ObjectId> {
        d.game
            .battlefield()
            .iter()
            .copied()
            .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear" && c.controller == p))
            .collect()
    };
    let (p1, p2) = (of(&d, P1), of(&d, tcg_harness::P2));
    let card = d.find(P0, "Tap Each", false);
    d.answer(Response::Cast(card));
    d.answer(Response::Target(TargetChoice::Object(p1[0])));
    let l = legal(&d);
    assert!(!l.contains(&Response::Target(TargetChoice::Object(p1[1]))), "P1 already has a target");
    assert!(l.contains(&Response::Target(TargetChoice::Object(p2[0]))), "P2 doesn't");
    d.answer(Response::Target(TargetChoice::Object(p2[0])));
    d.pay(vec![]);
    idle(&mut d);
    let tapped = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| o.tapped && (p1.contains(&o.id) || p2.contains(&o.id)))
        .count();
    assert_eq!(tapped, 2);
}

/// "The amount of life you gained this turn" sums the gains (not the number of events); life
/// lost this turn counts damage to the player.
/// CR: 119.3, 120.3a
#[test]
fn life_gained_and_lost_this_turn() {
    let src = r#"(card "Gain Three" (cost {W}) (types instant) (spell (gain-life you 3)))
(card "Gain Two Hit Self" (cost {W}) (types instant) (spell (gain-life you 2) (damage this 4 you)))
(card "Tally" (cost {W}) (types sorcery)
  (spell (draw you (life-gained-this-turn you)) (for-each o (opponents) (gain-life o (life-lost-this-turn you)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Plains", "Plains", "Plains"],
            hand: vec!["Gain Three", "Gain Two Hit Self", "Tally"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Gain Three", &[], vec![]);
    idle(&mut d);
    d.cast(P0, "Gain Two Hit Self", &[], vec![]);
    idle(&mut d);
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    d.cast(P0, "Tally", &[], vec![]);
    idle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[0].hand.len(), hand - 1 + 5, "drew 3 + 2");
    assert_eq!(v.players[1].life, 24, "4 damage to P0 was life lost");
}

/// Spellskite redirects an activated ability: the ability's own target slot and binding change,
/// not those of a spell ability (there is none). Found in census c3.
/// CR: 115.7, 115.7d
#[test]
fn spellskite_redirects_an_ability() {
    let src = r#"(card "Pinger" (cost {R}) (types artifact)
  (activated (cost (tap)) (target t (permanents creature)) (damage this 1 t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Pinger", "Runeclaw Bear", "Spellskite", "Island"], ..Spec::default() },
        Spec::default(),
    );
    let (pinger, bear, skite) =
        (d.find(P0, "Pinger", true), d.find(P0, "Runeclaw Bear", true), d.find(P0, "Spellskite", true));
    d.activate(pinger);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    let ability = d.game.view(Audience::Omniscient).stack.last().unwrap().id;
    d.activate(skite);
    let own = d.game.view(Audience::Omniscient).stack.last().unwrap().id;
    assert!(!legal(&d).contains(&Response::Target(TargetChoice::Object(own))), "115.5: not itself");
    d.answer(Response::Target(TargetChoice::Object(ability)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let dmg = |id| v.battlefield.iter().find(|o| o.id == id).map(|o| o.damage);
    assert_eq!((dmg(bear), dmg(skite)), (Some(0), Some(1)));
}

/// Spellskite doesn't become an illegal target: a "target creature you control" spell of the
/// opponent keeps its target.
/// CR: 115.7
#[test]
fn spellskite_only_to_a_legal_target() {
    let src = r#"(card "Pump Own" (cost {G}) (types instant)
  (spell (target t (permanents (and creature (controlled-by you)))) (effect :end-of-turn (affect t (modify-pt 2 2)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Runeclaw Bear", "Forest"], hand: vec!["Pump Own"], ..Spec::default() },
        Spec { battlefield: vec!["Spellskite", "Island"], ..Spec::default() },
    );
    let (bear, skite) = (d.find(P0, "Runeclaw Bear", true), d.find(P1, "Spellskite", true));
    d.cast(P0, "Pump Own", &[TargetChoice::Object(bear)], vec![]);
    d.answer(Response::Pass);
    d.activate(skite);
    let spell = d.game.view(Audience::Omniscient).stack.first().unwrap().id;
    d.answer(Response::Target(TargetChoice::Object(spell)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.chars(bear).and_then(|c| c.power), Some(4), "the spell still targets the Bear");
}

/// A departed permanent's counters are read as it last existed: Toothy draws a card for each
/// +1/+1 counter it had.
/// CR: 608.2h, 603.10a
#[test]
fn toothy_counts_counters_it_had() {
    let src = r#"(card "Grow Two" (cost {G}) (types sorcery)
  (spell (target t (permanents creature)) (put-counters t +1/+1 2)))
(card "Kill It" (cost {B}) (types sorcery)
  (spell (target t (permanents creature)) (destroy t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Toothy, Imaginary Friend", "Forest", "Swamp"],
            hand: vec!["Grow Two", "Kill It"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let toothy = d.find(P0, "Toothy, Imaginary Friend", true);
    d.cast(P0, "Grow Two", &[TargetChoice::Object(toothy)], vec![]);
    idle(&mut d);
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    // (The scenario's opening draws already put counters on it.)
    let n = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .find(|o| o.id == toothy)
        .map_or(0, |o| o.counters.iter().filter(|(k, _)| k == "+1/+1").map(|(_, n)| *n as usize).sum());
    assert!(n >= 2);
    d.cast(P0, "Kill It", &[TargetChoice::Object(toothy)], vec![]);
    idle(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), hand - 1 + n);
}

/// Slurrk: "whenever a creature you control dies, if it had a +1/+1 counter on it": read as it
/// last existed; a creature without one doesn't trigger it.
/// CR: 608.2h, 603.4
#[test]
fn slurrk_reads_counters_it_had() {
    let src = r#"(card "Grow One" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (put-counters t +1/+1 1)))
(card "Kill It" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (destroy t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec![
                "Runeclaw Bear",
                "Runeclaw Bear",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
                "Forest",
                "Swamp",
                "Swamp",
                "Swamp",
                "Swamp",
                "Swamp",
                "Swamp",
            ],
            hand: vec!["Slurrk, All-Ingesting", "Grow One", "Kill It", "Kill It"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Slurrk, All-Ingesting", &[], vec![]);
    idle(&mut d);
    let slurrk = d.find(P0, "Slurrk, All-Ingesting", true);
    let bears: Vec<ObjectId> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .collect();
    let plus = |d: &Driver, id| {
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .find(|o| o.id == id)
            .map_or(0, |o| o.counters.iter().filter(|(k, _)| k == "+1/+1").map(|(_, n)| *n).sum::<u32>())
    };
    let s0 = plus(&d, slurrk);
    d.cast(P0, "Kill It", &[TargetChoice::Object(bears[1])], vec![]);
    idle(&mut d);
    assert_eq!(plus(&d, slurrk), s0, "a creature without counters died");
    d.cast(P0, "Grow One", &[TargetChoice::Object(bears[0])], vec![]);
    idle(&mut d);
    d.cast(P0, "Kill It", &[TargetChoice::Object(bears[0])], vec![]);
    idle(&mut d);
    assert_eq!(s0, 5);
    assert_eq!(plus(&d, slurrk), 6, "one with a counter died");
}

/// Colorless, monocolored, multicolored: the number of colors.
/// CR: 105.2a, 105.2b, 105.2c
#[test]
fn color_count_predicates() {
    let src = r#"(card "Three Tokens" (cost {0}) (types sorcery)
  (spell
    (create-tokens 1 (token "Golem" (types artifact creature) (subtypes golem) (pt 1 1)))
    (create-tokens 1 (token "Bear" (types creature) (subtypes bear) (colors green) (pt 1 1)))
    (create-tokens 1 (token "Elemental" (types creature) (subtypes elemental) (colors white blue) (pt 1 1)))))
(card "Tally Colors" (cost {0}) (types sorcery)
  (spell
    (gain-life you (* 100 (count (permanents (and creature colorless)))))
    (gain-life you (* 10 (count (permanents (and creature monocolored)))))
    (gain-life you (count (permanents (and creature multicolored))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Three Tokens", "Tally Colors"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Three Tokens", &[], vec![]);
    idle(&mut d);
    d.cast(P0, "Tally Colors", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 20 + 111);
}

/// "Shares a creature type with": a common creature type; card types don't count.
/// CR: 205.3m
#[test]
fn shares_a_creature_type() {
    let src = r#"(card "Elf Lord" (cost {0}) (types creature) (subtypes elf warrior) (pt 1 1)
  (triggered (casts _ (shares-creature-type-with this) :by you) (gain-life you 1)))
(card "Elf Scout" (cost {0}) (types creature) (subtypes elf scout) (pt 1 1))
(card "Bear Scout" (cost {0}) (types creature) (subtypes bear) (pt 1 1))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Elf Lord"], hand: vec!["Elf Scout", "Bear Scout"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Bear Scout", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 20, "both creatures, no common creature type");
    d.cast(P0, "Elf Scout", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 21, "Elf");
}

/// "Each other opponent": the opponents without the one named.
/// CR: 102.3
#[test]
fn each_other_opponent() {
    let src = r#"(card "Drain Others" (cost {0}) (types sorcery)
  (spell (target p (opponents)) (for-each q (except (opponents) p) (lose-life q 2))))"#;
    let sides =
        vec![Spec { hand: vec!["Drain Others"], ..Spec::default() }, Spec::default(), Spec::default(), Spec::default()];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    d.cast(P0, "Drain Others", &[TargetChoice::Player(P1)], vec![]);
    idle(&mut d);
    let life: Vec<i64> = d.game.view(Audience::Omniscient).players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![20, 20, 18, 18]);
}

/// "Pay life equal to …": an amount read as the cost is paid; unpayable with less life.
/// CR: 119.4, 118.3
#[test]
fn pay_a_computed_amount_of_life() {
    let src = r#"(card "Blood Tap" (cost {0}) (types artifact)
  (activated (cost (pay-life (* 3 (count (permanents creature))))) (draw you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Blood Tap", "Runeclaw Bear", "Runeclaw Bear"], ..Spec::default() },
        Spec::default(),
    );
    let tap = d.find(P0, "Blood Tap", true);
    d.activate(tap);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 14);
    d.activate(tap);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.activate(tap);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 2);
    assert!(
        !legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == tap)),
        "6 life owed, 2 left"
    );
}

/// Alisaie's Dualcast: "the second spell you cast each turn costs {2} less": while a spell is being
/// cast it isn't yet among this turn's casts, and its cost isn't recomputed after it's cast.
/// CR: 601.2f, 601.2i
#[test]
fn second_spell_each_turn_costs_less() {
    let src = r#"(card "Two Drop" (cost {2}) (types sorcery) (spell (gain-life you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Alisaie Leveilleur", "Plains", "Plains", "Plains"],
            hand: vec!["Two Drop", "Two Drop", "Two Drop"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Two Drop", &[], vec![]);
    idle(&mut d);
    d.cast(P0, "Two Drop", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 22, "the second cost {{0}}");
    let card = d.find(P0, "Two Drop", false);
    assert!(!legal(&d).contains(&Response::Cast(card)), "the third costs {{2}}, one land left");
}

/// An emblem's activated ability can be activated from the command zone (114.4: its abilities
/// function there), without `:zone command`.
/// CR: 114.4
#[test]
fn emblem_activated_ability() {
    let src = r#"(card "Emblem Maker" (cost {0}) (types sorcery)
  (spell (create-emblem (emblem "Drawing Emblem" (activated (cost {0}) (draw you 1))))))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { hand: vec!["Emblem Maker"], ..Spec::default() }, Spec::default());
    d.cast(P0, "Emblem Maker", &[], vec![]);
    idle(&mut d);
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    let emblem = legal(&d).iter().find_map(|r| match r {
        Response::Activate { source, .. } => Some(*source),
        _ => None,
    });
    d.activate(emblem.expect("the emblem's ability is offered"));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), hand + 1);
}

/// "Attacks alone" (506.5) and exalted (702.83a): a lone attacker triggers each exalted instance;
/// two attackers trigger none.
/// CR: 506.5, 702.83a, 702.83b
#[test]
fn attacks_alone_and_exalted() {
    let src = r#"(card "Exalter" (cost {0}) (types enchantment) (keyword exalted))
(card "Lone Watcher" (cost {0}) (types enchantment)
  (triggered (attacks _ (controlled-by you) :alone) (gain-life you 3)))"#;
    let run = |two: bool| {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec {
                battlefield: vec!["Runeclaw Bear", "Runeclaw Bear", "Exalter", "Exalter", "Lone Watcher"],
                ..Spec::default()
            },
            Spec::default(),
        );
        let bears: Vec<ObjectId> = d
            .game
            .battlefield()
            .iter()
            .copied()
            .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
            .collect();
        d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
        d.answer(Response::Attack { attacker: bears[0], defender: P1 });
        if two {
            d.answer(Response::Attack { attacker: bears[1], defender: P1 });
        }
        if legal(&d).contains(&Response::Done) {
            d.answer(Response::Done);
        }
        d.pass_until(|g| g.step() == Some(Step::DeclareBlockers) && g.stack_len() == 0);
        (d.game.life(P0), d.game.chars(bears[0]).and_then(|c| c.power))
    };
    assert_eq!(run(false), (23, Some(4)), "alone: the watcher, and two exalted instances");
    assert_eq!(run(true), (20, Some(2)), "two attackers: nothing");
}

/// Protection from everything on a permanent, `(protection any)`: not even its controller's spells
/// can target it, and damage to it is prevented.
/// CR: 702.16j, 702.16b, 702.16e
#[test]
fn protection_from_everything_on_a_permanent() {
    let src = r#"(card "Untouchable" (cost {0}) (types creature) (subtypes spirit) (pt 2 2)
  (static (affect this (protection any))))
(card "Pinprick" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (damage this 1 t)))
(card "Sweep One" (cost {0}) (types sorcery)
  (spell (for-each c (permanents creature) (damage this 3 c))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Untouchable", "Runeclaw Bear"],
            hand: vec!["Pinprick", "Sweep One"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let (u, bear) = (d.find(P0, "Untouchable", true), d.find(P0, "Runeclaw Bear", true));
    let card = d.find(P0, "Pinprick", false);
    d.answer(Response::Cast(card));
    let l = legal(&d);
    assert!(!l.contains(&Response::Target(TargetChoice::Object(u))), "702.16b");
    assert!(l.contains(&Response::Target(TargetChoice::Object(bear))));
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    idle(&mut d);
    d.cast(P0, "Sweep One", &[], vec![]);
    idle(&mut d);
    assert!(d.game.battlefield().contains(&u), "702.16e: the damage was prevented");
}

/// 701.12b: exchanging control of two permanents with different controllers swaps them; with the
/// same controller it does nothing.
/// CR: 701.12a, 701.12b
#[test]
fn exchange_control() {
    let src = r#"(card "Swap Two" (cost {0}) (types sorcery)
  (spell (target a (permanents creature)) (target b (permanents (and creature (not (is a)))))
    (exchange-control a b)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Runeclaw Bear", "Runeclaw Bear"],
            hand: vec!["Swap Two", "Swap Two"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let mine: Vec<ObjectId> =
        d.game.battlefield().iter().copied().filter(|&o| d.game.chars(o).unwrap().controller == P0).collect();
    let theirs = d.find(P1, "Runeclaw Bear", true);
    d.cast(P0, "Swap Two", &[TargetChoice::Object(mine[0]), TargetChoice::Object(mine[1])], vec![]);
    idle(&mut d);
    assert!(mine.iter().all(|&o| d.game.chars(o).unwrap().controller == P0), "same controller: nothing");
    d.cast(P0, "Swap Two", &[TargetChoice::Object(mine[0]), TargetChoice::Object(theirs)], vec![]);
    idle(&mut d);
    assert_eq!((d.game.chars(mine[0]).unwrap().controller, d.game.chars(theirs).unwrap().controller), (P1, P0));
}

/// "Whenever one or more creatures you control deal combat damage to a player": once for each
/// player dealt damage at the same time, not once per creature or per damage step.
/// CR: 603.2c, 510.2
#[test]
fn one_or_more_damage_per_player() {
    let src = r#"(card "Raid Watcher" (cost {0}) (types enchantment)
  (triggered (one-or-more (dealt-damage :source (_ (and creature (controlled-by you))) :to-player (_ (opponents)) :combat) :each-player)
    (gain-life you 10)))
(card "Once Watcher" (cost {0}) (types enchantment)
  (triggered (one-or-more (dealt-damage :source (_ (and creature (controlled-by you))) :to-player (_ (opponents)) :combat))
    (gain-life you 1)))"#;
    let sides = vec![
        Spec {
            battlefield: vec!["Runeclaw Bear", "Runeclaw Bear", "Runeclaw Bear", "Raid Watcher", "Once Watcher"],
            ..Spec::default()
        },
        Spec::default(),
        Spec::default(),
    ];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    let bears: Vec<ObjectId> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .collect();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: bears[0], defender: P1 });
    d.answer(Response::Attack { attacker: bears[1], defender: P1 });
    d.answer(Response::Attack { attacker: bears[2], defender: tcg_harness::P2 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat) || g.step() == Some(Step::PostcombatMain));
    let life: Vec<i64> = d.game.view(Audience::Omniscient).players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![41, 16, 18], "two players dealt damage: two :each-player triggers, one plain");
}

/// "Choose one. If you control an artifact, you may choose both instead": the set of modes may
/// have both only if the condition holds as the modes are chosen.
/// CR: 700.2, 700.2d, 601.2b
#[test]
fn conditional_mode_count() {
    let src = r#"(card "Both If Artifact" (cost {0}) (types sorcery)
  (spell (choose-one :one-or-more-if (> (count (permanents (and artifact (controlled-by you)))) 0)
    (mode (gain-life you 1))
    (mode (gain-life you 2)))))
(card "Trinket" (cost {0}) (types artifact))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Both If Artifact", "Both If Artifact", "Trinket"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.find(P0, "Both If Artifact", false);
    d.answer(Response::Cast(card));
    let l = legal(&d);
    assert!(l.contains(&Response::Number(2)) && !l.contains(&Response::Number(3)), "one mode: {l:?}");
    d.answer(Response::Number(2));
    d.pay(vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 22, "the second mode only (its number made a set)");
    d.cast(P0, "Trinket", &[], vec![]);
    idle(&mut d);
    let card = d.find(P0, "Both If Artifact", false);
    d.answer(Response::Cast(card));
    assert!(legal(&d).contains(&Response::Number(3)), "both, with an artifact");
    d.answer(Response::Number(3));
    d.pay(vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 25);
}

/// 700.8: the party is the largest assignment of creatures to Cleric, Rogue, Warrior and Wizard,
/// one each; a creature of two of those types fills one place.
/// CR: 700.8
#[test]
fn party_size() {
    let src = r#"(card "Cleric Wizard" (cost {0}) (types creature) (subtypes human cleric wizard) (pt 1 1))
(card "Plain Wizard" (cost {0}) (types creature) (subtypes human wizard) (pt 1 1))
(card "Plain Rogue" (cost {0}) (types creature) (subtypes human rogue) (pt 1 1))
(card "Count Party" (cost {0}) (types sorcery) (spell (gain-life you (party-size you))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Cleric Wizard", "Plain Wizard", "Plain Wizard", "Plain Rogue", "Runeclaw Bear"],
            hand: vec!["Count Party"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Plain Rogue"], ..Spec::default() },
    );
    d.cast(P0, "Count Party", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 23, "Cleric (the Cleric Wizard), Wizard, Rogue; no Warrior");
}

/// "This ability costs {1} less to activate for each creature you control": the generic part
/// computed as the cost is determined, never below {0} (601.2f, 602.2b).
/// CR: 601.2f, 602.2b
#[test]
fn self_reducing_activation_cost() {
    let src = r#"(card "Cheapening Lever" (cost {0}) (types artifact)
  (activated (cost {G} (mana-x (- 3 (count (permanents (and creature (controlled-by you)))))) (tap))
    (draw you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Cheapening Lever", "Runeclaw Bear", "Runeclaw Bear", "Forest", "Forest"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let lever = d.find(P0, "Cheapening Lever", true);
    d.activate(lever);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let untapped = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| !o.tapped && d.game.chars(o.id).is_some_and(|c| c.is(tcg_ir::CardType::Land)))
        .count();
    assert_eq!(untapped, 0, "{{G}} plus {{3}} less two creatures: two lands");
}

/// "Activated abilities of creatures you control cost {2} less to activate. This effect can't
/// reduce the mana in that cost to less than one mana."
/// CR: 602.2b, 601.2f
#[test]
fn activated_abilities_cost_less() {
    let src = r#"(card "Cheap Tricks" (cost {0}) (types enchantment)
  (static (ability-cost-reduction (and creature (controlled-by you)) 2 :min-one)))
(card "Green Drawer" (cost {0}) (types creature) (subtypes elf) (pt 1 1)
  (activated (cost {2}{G}) (draw you 1)))
(card "Gray Drawer" (cost {0}) (types creature) (subtypes elf) (pt 1 1)
  (activated (cost {2}) (draw you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Cheap Tricks", "Green Drawer", "Gray Drawer", "Forest", "Forest"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let untapped = |d: &Driver| {
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .filter(|o| !o.tapped && d.game.chars(o.id).is_some_and(|c| c.is(tcg_ir::CardType::Land)))
            .count()
    };
    let (green, gray) = (d.find(P0, "Green Drawer", true), d.find(P0, "Gray Drawer", true));
    d.activate(green);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(untapped(&d), 1, "{{2}}{{G}} less {{2}}: {{G}}");
    d.activate(gray);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(untapped(&d), 0, "{{2}} less {{2}}, at least one mana: {{1}}");
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { .. })), "no mana left for either");
}

/// A mana ability that also deals damage (Talisman of Progress: "{T}: Add {W} or {U}. This
/// artifact deals 1 damage to you."): the damage happens as the ability resolves, at once (605.3a).
/// CR: 605.1a, 605.3a
#[test]
fn painful_mana_ability() {
    let src = r#"(card "White Drop" (cost {W}) (types sorcery) (spell (draw you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Talisman of Progress"], hand: vec!["White Drop"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.find(P0, "White Drop", false);
    d.answer(Response::Cast(card));
    // The second printed ability: {W} or {U}, and 1 damage.
    let colored = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::ActivateMana { ability: ManaAbility::Printed { ability: 1, .. }, .. }))
        .expect("the colored ability");
    d.answer(colored);
    while !matches!(d.game.pending().map(|p| &p.kind), Some(DecisionKind::Priority)) {
        let l = legal(&d);
        let r = l
            .iter()
            .find(|r| matches!(r, Response::Number(0) | Response::Spend(_) | Response::Done))
            .cloned()
            .unwrap_or(l[0].clone());
        d.answer(r);
    }
    assert_eq!(d.game.life(P0), 19, "paid with the colored ability: 1 damage, at once");
    idle(&mut d);
    assert_eq!(d.game.life(P0), 19);
}

/// "Until the end of your next turn": applies now, through the opponent's turn and the
/// controller's next turn, and ends in that turn's cleanup.
/// CR: 611.2a, 514.2
#[test]
fn until_end_of_your_next_turn() {
    let src = r#"(card "Long Growth" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :until-end-of-your-next-turn (affect t (modify-pt 2 2)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Runeclaw Bear"], hand: vec!["Long Growth"], ..Spec::default() },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    let start = d.game.turn_number();
    d.cast(P0, "Long Growth", &[TargetChoice::Object(bear)], vec![]);
    idle(&mut d);
    let power = |d: &Driver| d.game.chars(bear).and_then(|c| c.power);
    assert_eq!(power(&d), Some(4), "now");
    d.pass_until(|g| g.turn_number() == start + 1 && g.step() == Some(Step::PrecombatMain));
    assert_eq!(power(&d), Some(4), "through the opponent's turn");
    d.pass_until(|g| g.turn_number() == start + 2 && g.step() == Some(Step::End));
    assert_eq!(power(&d), Some(4), "through the end step of your next turn");
    d.pass_until(|g| g.turn_number() == start + 3);
    assert_eq!(power(&d), Some(2), "ended in that turn's cleanup");
}

/// 122.1d: a tapped permanent with a stun counter doesn't untap in its untap step; one stun
/// counter is removed instead, and it untaps the next time.
/// CR: 122.1d, 502.3
#[test]
fn stun_counters() {
    let src = r#"(card "Stunner" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (tap t) (put-counters t stun 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Stunner"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let bear = d.find(P1, "Runeclaw Bear", true);
    let start = d.game.turn_number();
    d.cast(P0, "Stunner", &[TargetChoice::Object(bear)], vec![]);
    idle(&mut d);
    let tapped =
        |d: &Driver| d.game.view(Audience::Omniscient).battlefield.iter().find(|o| o.id == bear).map(|o| o.tapped);
    d.pass_until(|g| g.turn_number() == start + 1 && g.step() == Some(Step::PrecombatMain));
    assert_eq!(tapped(&d), Some(true), "the stun counter was removed instead");
    d.pass_until(|g| g.turn_number() == start + 3 && g.step() == Some(Step::PrecombatMain));
    assert_eq!(tapped(&d), Some(false), "no counter left: it untaps");
}

/// "Add three mana of any one color": one color chosen, three mana of it; and a spending
/// restriction is kept on mana of a chosen color (106.6).
/// CR: 106.1a, 106.6
#[test]
fn mana_of_any_one_color() {
    let src = r#"(card "Triple Prism" (cost {0}) (types artifact)
  (activated (cost (tap)) (add-mana you (one-of W U B R G) :times 3)))
(card "Triple Red" (cost {R}{R}{R}) (types sorcery) (spell (draw you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Triple Prism"], hand: vec!["Triple Red"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.find(P0, "Triple Red", false);
    assert!(legal(&d).contains(&Response::Cast(card)), "three red from one activation");
    d.answer(Response::Cast(card));
    let prism = legal(&d).into_iter().find(|r| matches!(r, Response::ActivateMana { .. })).expect("the prism");
    d.answer(prism);
    // Red is the fourth color (W U B R G).
    d.answer(Response::Number(3));
    assert_eq!(d.game.pool(P0)[3], 3);
}

/// Cycling a card is discarding it to pay a cycling cost: "whenever you cycle a card" triggers,
/// and so does "whenever you discard a card" (702.29d: "cycle or discard" triggers once).
/// CR: 702.29a, 702.29c, 702.29d
#[test]
fn cycling_triggers() {
    let src = r#"(card "Cycler" (cost {5}) (types creature) (pt 5 5) (keyword cycling {0}))
(card "Cycle Watcher" (cost {0}) (types enchantment)
  (triggered (cycles _ (owned-by you)) (gain-life you 2)))
(card "Discard Watcher" (cost {0}) (types enchantment)
  (triggered (discarded _ (owned-by you)) (gain-life you 10)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Cycle Watcher", "Discard Watcher"], hand: vec!["Cycler"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.find(P0, "Cycler", false);
    d.activate(card);
    d.pay(vec![Response::Object(card)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 32, "both: a cycle is a discard");
}

/// Jo Grant: cycling granted to historic cards in hand, and "whenever you cycle a card".
/// CR: 702.29a, 700.6
#[test]
fn jo_grant_grants_cycling() {
    let src = r#"(card "Old Relic" (cost {3}) (types artifact))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Jo Grant", "Plains", "Plains", "Plains"],
            hand: vec!["Old Relic"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let jo = d.find(P0, "Jo Grant", true);
    let relic = d.find(P0, "Old Relic", false);
    d.activate(relic);
    d.pay(vec![Response::Object(relic)]);
    d.pass_until(|g| g.stack_len() == 0);
    let plus = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .find(|o| o.id == jo)
        .map_or(0, |o| o.counters.iter().filter(|(k, _)| k == "+1/+1").map(|(_, n)| *n).sum::<u32>());
    assert_eq!(plus, 1);
}

/// "Whenever you cast your second spell each turn" and "whenever you draw your second card each
/// turn": only the second matching event of the turn triggers.
/// CR: 603.2
#[test]
fn nth_event_each_turn() {
    let src = r#"(card "Second Spell Watcher" (cost {0}) (types enchantment)
  (triggered (casts _ any :by you) :nth 2 (gain-life you 5)))
(card "Second Card Watcher" (cost {0}) (types enchantment)
  (triggered (draws you) :nth 2 (gain-life you 100)))
(card "Free Spell" (cost {0}) (types sorcery) (spell (gain-life you 0)))
(card "Draw Three" (cost {0}) (types instant) (spell (draw you 3)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Second Spell Watcher"],
            hand: vec!["Free Spell", "Free Spell", "Free Spell"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Second Card Watcher"], hand: vec!["Draw Three"], ..Spec::default() },
    );
    let base = d.game.life(P0);
    let start = d.game.turn_number();
    d.cast(P0, "Free Spell", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), base, "the first spell");
    d.cast(P0, "Free Spell", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), base + 5, "the second spell");
    d.cast(P0, "Free Spell", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), base + 5, "not the third");
    // The opponent's turn: its draw step draws the first card; Draw Three the second (once).
    let theirs = d.game.life(P1);
    d.pass_until(|g| g.turn_number() == start + 1 && g.step() == Some(Step::PrecombatMain));
    d.cast(P1, "Draw Three", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P1), theirs + 100, "the second card drawn this turn, once");
}

/// 122.1b: a keyword counter gives its keyword: a creature with a flying counter has flying
/// (and can't be blocked by a creature without flying or reach).
/// CR: 122.1b, 613.1f, 702.9b
#[test]
fn keyword_counters() {
    let src = r#"(card "Give Wings" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (put-counters t flying 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Runeclaw Bear"], hand: vec!["Give Wings"], ..Spec::default() },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    assert!(!d.game.chars(bear).unwrap().has("flying"));
    d.cast(P0, "Give Wings", &[TargetChoice::Object(bear)], vec![]);
    idle(&mut d);
    assert!(d.game.chars(bear).unwrap().has("flying"), "the flying counter gives flying");
}

/// Three exalted counters are three instances of exalted: each triggers.
/// CR: 122.1b, 702.83a
#[test]
fn exalted_counters_each_trigger() {
    let src = r#"(card "Give Exalted" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (put-counters t exalted 3)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Runeclaw Bear"], hand: vec!["Give Exalted"], ..Spec::default() },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Give Exalted", &[TargetChoice::Object(bear)], vec![]);
    idle(&mut d);
    let n = d.game.chars(bear).unwrap().abilities.iter().filter(|a| format!("{:?}", a.def).contains("exalted")).count();
    assert_eq!(n, 3);
}

/// 706.1: rolling a die gives a number from 1 to N, bound for the effect ("roll a d6, gain that
/// much life"); the roll is logged.
/// CR: 706.1, 706.2
#[test]
fn roll_a_die() {
    let src = r#"(card "Dice Gift" (cost {0}) (types sorcery)
  (spell (as r (roll-die you 6)) (gain-life you r)))"#;
    for _ in 0..3 {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec!["Dice Gift"], ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, "Dice Gift", &[], vec![]);
        idle(&mut d);
        let life = d.game.life(P0);
        assert!((21..=26).contains(&life), "{life}");
        let rolled = d.game.log().iter().find_map(|e| match e.env.event {
            Event::DieRoll { result: Some(r), sides: 6, .. } => Some(r),
            _ => None,
        });
        assert_eq!(rolled.map(|r| 20 + i64::from(r)), Some(life));
    }
}

/// "The number of card types among cards in your graveyard": an artifact creature counts two
/// types; two creatures count one.
/// CR: 205.2a
#[test]
fn card_types_among() {
    let src = r#"(card "Clockwork Beast Card" (cost {0}) (types artifact creature) (subtypes beast) (pt 1 1))
(card "Count Types" (cost {0}) (types sorcery)
  (spell (gain-life you (card-types-among (cards-in you graveyard)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            hand: vec!["Count Types"],
            graveyard: vec!["Clockwork Beast Card", "Runeclaw Bear", "Forest"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Count Types", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 23, "artifact, creature, land (the Bear adds none)");
}

/// Silver Bolt: the sacrificed artifact deals the damage (as it last existed), and "if a Werewolf
/// is dealt damage this way, destroy it" reads that damage.
/// CR: 608.2h, 120.1
#[test]
fn silver_bolt_destroys_a_damaged_werewolf() {
    let src = r#"(card "Big Werewolf" (cost {0}) (types creature) (subtypes human werewolf) (pt 5 5))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Silver Bolt", "Plains", "Plains", "Plains"], ..Spec::default() },
        Spec { battlefield: vec!["Big Werewolf"], ..Spec::default() },
    );
    let (bolt, wolf) = (d.find(P0, "Silver Bolt", true), d.find(P1, "Big Werewolf", true));
    d.activate(bolt);
    d.answer(Response::Target(TargetChoice::Object(wolf)));
    d.pay(vec![Response::Object(bolt)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(!d.game.battlefield().contains(&wolf), "3 damage to a 5/5 Werewolf, then destroyed");
}

/// "The number of colors among permanents you control": each color once.
/// CR: 105.1, 105.2
#[test]
fn colors_among() {
    let src = r#"(card "Gold Bear" (cost {0}) (types creature) (subtypes bear) (colors white blue) (pt 1 1))
(card "Count Colors" (cost {0}) (types sorcery)
  (spell (gain-life you (colors-among (permanents (controlled-by you))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Gold Bear", "Runeclaw Bear", "Runeclaw Bear", "Forest"],
            hand: vec!["Count Colors"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Count Colors", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 23, "white, blue, green; the land is colorless");
}

/// "When you cast this spell": a spell's triggered ability that functions on the stack (113.6k)
/// triggers on its own casting and resolves before it.
/// CR: 113.6k, 601.2i, 603.2
#[test]
fn cast_trigger_of_the_spell_itself() {
    let src = r#"(card "Echo Spell" (cost {0}) (types sorcery)
  (triggered (casts _ (is this)) :zone stack (gain-life you 3))
  (spell (gain-life you 10)))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { hand: vec!["Echo Spell"], ..Spec::default() }, Spec::default());
    d.cast(P0, "Echo Spell", &[], vec![]);
    assert_eq!(d.game.stack_len(), 2, "the spell and its cast trigger above it");
    d.answer(Response::Pass);
    d.answer(Response::Pass);
    assert_eq!(d.game.life(P0), 23, "the trigger resolved first");
    idle(&mut d);
    assert_eq!(d.game.life(P0), 33);
}

/// 702.85a Cascade: on casting, exile from the top until a nonland card with lesser mana value,
/// cast it free, put the rest on the bottom; the cascade spell resolves after.
/// CR: 702.85a
#[test]
fn cascade() {
    let src = r#"(card "Cascader" (cost {0}) (types sorcery) (keyword cascade) (spell (gain-life you 0)))
(card "Big Cascader" (cost {3}) (types sorcery) (keyword cascade) (spell (gain-life you 1)))
(card "Cheap Gift" (cost {1}) (types sorcery) (spell (gain-life you 5)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Forest", "Forest", "Forest"],
            hand: vec!["Big Cascader"],
            library: Some({
                let mut l = vec!["Forest"; 29];
                l.push("Cheap Gift");
                l
            }),
            ..Spec::default()
        },
        Spec::default(),
    );
    let lib = d.game.view(Audience::Omniscient).players[0].library;
    let card = d.find(P0, "Big Cascader", false);
    d.answer(Response::Cast(card));
    d.pay(vec![]);
    // The cascade trigger resolves: choose to cast Cheap Gift (the one card offered).
    for _ in 0..20 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseObject { .. }) => {
                let r = legal(&d).into_iter().find(|r| matches!(r, Response::Object(_))).unwrap();
                d.answer(r);
            }
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            Some(_) => {
                let r = legal(&d)[0].clone();
                d.answer(r);
            }
            None => break,
        }
        if d.game.stack_len() == 0 {
            break;
        }
    }
    assert_eq!(d.game.life(P0), 26, "Cheap Gift (5) cast free and the cascade spell (1)");
    assert_eq!(d.game.view(Audience::Omniscient).players[0].library, lib - 1, "the exiled Forests went back");
}

/// 702.85b: "as you cascade" (Averna, the Chaos Bloom): with the cards exiled, before the cast,
/// its controller may put an exiled land onto the battlefield tapped, also when no nonland card
/// was found (Averna's ruling); without the effect, every exiled card goes to the bottom.
/// CR: 702.85a, 702.85b
#[test]
fn as_you_cascade() {
    let src = r#"(card "Big Cascader" (cost {3}) (types sorcery) (keyword cascade) (spell (gain-life you 1)))
(card "Bloom" (cost {0}) (types creature) (pt 1 1)
  (static (as-you-cascade ex
    (choose l (objects exile (and (is ex) land)) :by you :up-to 1)
    (move l :to battlefield :tapped))))"#;
    for bloom in [true, false] {
        let mut battlefield = vec!["Forest", "Forest", "Forest"];
        if bloom {
            battlefield.push("Bloom");
        }
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield, hand: vec!["Big Cascader"], library: Some(vec!["Forest"; 10]), ..Spec::default() },
            Spec::default(),
        );
        let lib = d.game.view(Audience::Omniscient).players[0].library;
        let card = d.find(P0, "Big Cascader", false);
        d.answer(Response::Cast(card));
        d.pay(vec![]);
        for _ in 0..40 {
            match d.game.pending().map(|p| p.kind.clone()) {
                Some(DecisionKind::ChooseObject { .. }) => {
                    let r = legal(&d).into_iter().find(|r| matches!(r, Response::Object(_))).unwrap();
                    d.answer(r);
                }
                Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
                Some(DecisionKind::Priority) | None => break,
                Some(_) => {
                    let r = legal(&d)[0].clone();
                    d.answer(r);
                }
            }
        }
        let v = d.game.view(Audience::Omniscient);
        let forests: Vec<_> = v
            .battlefield
            .iter()
            .filter(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == "Forest"))
            .collect();
        let expected = if bloom { 4 } else { 3 };
        assert_eq!(forests.len(), expected, "Bloom: {bloom}");
        assert_eq!(forests.iter().filter(|o| o.tapped).count(), if bloom { 4 } else { 3 }, "the new one tapped");
        assert_eq!(v.players[0].library, if bloom { lib - 1 } else { lib }, "the rest went back");
        assert_eq!(d.game.life(P0), 21, "the cascade spell resolved");
    }
}

/// Delighted Halfling's restricted mana (106.6): its colored mana pays for a legendary spell (which
/// then can't be countered), and not for another.
/// CR: 106.6
#[test]
fn halfling_mana_casts_a_legend() {
    let src = r#"(card "Halfling" (cost {G}) (types creature) (subtypes halfling citizen) (pt 1 2)
  (activated (cost (tap)) (add-mana you {C}))
  (activated (cost (tap))
    (add-mana you (one-of W U B R G) :only (and (supertype legendary) spell) :rider ((and (supertype legendary) spell) (cant-be-countered)))))
(card "Legend" (cost {R}) (supertypes legendary) (types creature) (pt 2 2))
(card "Plain Joe" (cost {R}) (types creature) (pt 2 2))"#;
    for (name, castable) in [("Legend", true), ("Plain Joe", false)] {
        let d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Halfling"], hand: vec![name], ..Spec::default() },
            Spec::default(),
        );
        let card = d.find(P0, name, false);
        let can = legal(&d).contains(&Response::Cast(card));
        assert_eq!(can, castable, "{name} offered");
        if !castable {
            continue;
        }
        let mut d = d;
        d.answer(Response::Cast(card));
        let mut log = Vec::new();
        for _ in 0..20 {
            let Some(p) = d.game.pending().map(|p| p.kind.clone()) else { break };
            let l = legal(&d);
            log.push(format!("{p:?} -> {l:?}"));
            match p {
                DecisionKind::ManaAbilities => {
                    let r = l
                        .iter()
                        .rev()
                        .find(|r| matches!(r, Response::ActivateMana { .. }))
                        .cloned()
                        .unwrap_or(Response::Done);
                    d.answer(r);
                }
                DecisionKind::Priority => break,
                // Red, for the Legend's {R}.
                DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::ManaColor { .. }, .. } => {
                    d.answer(Response::Number(3))
                }
                _ => {
                    let r = l
                        .iter()
                        .find(|r| matches!(r, Response::Number(_) | Response::Spend(_) | Response::PayPart(_)))
                        .cloned()
                        .unwrap_or_else(|| l[0].clone());
                    d.answer(r);
                }
            }
        }
        assert_eq!(d.game.stack_len(), 1, "Legend cast with Halfling's mana:\n{}", log.join("\n"));
    }
}

/// `(library-until P :total-mana-value N)`: "exile cards until you exile cards with total mana value
/// 4 or greater" (Improvisation Capstone): two cards of mana value 2, four of mana value 1.
#[test]
fn library_until_total_mana_value() {
    let src = r#"(card "Dig" (cost {0}) (types sorcery) (spell (exile (library-until you :total-mana-value 4))))
(card "Two" (cost {2}) (types sorcery) (spell (gain-life you 1)))
(card "One" (cost {1}) (types sorcery) (spell (gain-life you 1)))"#;
    for (name, n) in [("Two", 2), ("One", 4)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec!["Dig"], library: Some(vec![name; 20]), ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, "Dig", &[], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        assert_eq!(d.game.view(Audience::Omniscient).exile.len(), n, "{name}");
    }
}

/// 702.192a Paradigm: the first resolution exiles the card and creates the delayed trigger; at the
/// beginning of each of your precombat main phases a copy is made in exile and may be cast free; the
/// copy's own resolution isn't the first (no second trigger), and an uncast copy ceases to exist.
/// CR: 702.192a, 707.12, 704.5e, 608.2
#[test]
fn paradigm() {
    let src = r#"(card "Test Lesson" (cost {0}) (types sorcery) (subtypes lesson) (keyword paradigm)
  (spell (gain-life you 1) (paradigm)))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { hand: vec!["Test Lesson"], ..Spec::default() }, Spec::default());
    d.pass_until(|g| g.turn_number() == 1 && g.step() == Some(tcg_kernel::Step::PrecombatMain));
    let card = d.find(P0, "Test Lesson", false);
    d.answer(Response::Cast(card));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 21, "resolved");
    let exiled = |d: &Driver| d.game.view(Audience::Omniscient).exile.len();
    assert_eq!(exiled(&d), 1, "paradigm exiled it");
    // Each of P0's precombat main phases: cast the copy (yes), twice; then decline once.
    for (turn, cast, life) in [(3, true, 22), (5, true, 23), (7, false, 23)] {
        for _ in 0..400 {
            match d.game.pending().map(|p| p.kind.clone()) {
                Some(DecisionKind::YesNo { .. }) if d.game.turn_number() == turn => {
                    d.answer(Response::Bool(cast));
                }
                Some(DecisionKind::Priority)
                    if d.game.turn_number() == turn
                        && d.game.step() == Some(tcg_kernel::Step::PrecombatMain)
                        && d.game.stack_len() == 0
                        && d.game.life(P0) == life =>
                {
                    break;
                }
                Some(DecisionKind::Priority) => d.answer(Response::Pass),
                Some(_) => {
                    let r = legal(&d)[0].clone();
                    d.answer(r);
                }
                None => break,
            }
        }
        assert_eq!(d.game.life(P0), life, "turn {turn}: one copy (one delayed trigger)");
        d.pass_until(|g| g.step() == Some(tcg_kernel::Step::BeginningOfCombat));
        assert_eq!(exiled(&d), 1, "turn {turn}: only the card stays in exile");
    }
}

/// "When this is turned face up": the turn-face-up special action triggers it (708.8: enters
/// abilities don't).
/// CR: 708.8, 702.37e
#[test]
fn turned_face_up_trigger() {
    let src = r#"(card "Hidden Healer" (cost {1}{W}) (types creature) (subtypes human) (pt 1 1)
  (keyword morph {W})
  (triggered (turned-face-up _ (is this)) (gain-life you 5))
  (triggered (enters _ (is this)) (gain-life you 100)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Plains"; 4], hand: vec!["Hidden Healer"], ..Spec::default() },
        Spec::default(),
    );
    let held = d.find(P0, "Hidden Healer", false);
    d.answer(Response::Cast(held));
    let DecisionKind::ChooseNumber { reason: Reason::CastingCost, max, .. } = d.pending() else {
        panic!("{:?}", d.pending())
    };
    d.answer(Response::Number(max));
    d.pay(vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 20, "entering face down: the face-down 2/2 has no abilities");
    let down = *d.game.battlefield().iter().find(|&&o| d.game.chars(o).is_some_and(|c| c.name.is_empty())).unwrap();
    d.answer(Response::TurnFaceUp(down));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 25, "turned face up: that trigger, not the enters one");
}

/// 707.9: "create a token that's a copy of it, except it's a 4/4 black Zombie": the exceptions
/// apply as the token is created, so "whenever a Zombie enters" sees a Zombie.
/// CR: 707.9, 707.9b, 111.1
#[test]
fn token_copy_with_exceptions() {
    let src = r#"(card "Zombify Copy" (cost {0}) (types sorcery)
  (spell (target t (cards-in you graveyard creature))
    (create-token-copy t :except ((set-base-pt 4 4) (set-colors black) (add-subtypes zombie)))))
(card "Zombie Watcher" (cost {0}) (types enchantment)
  (triggered (enters _ (and creature (subtype zombie))) (gain-life you 5)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Zombie Watcher"],
            hand: vec!["Zombify Copy"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.cast(P0, "Zombify Copy", &[TargetChoice::Object(bear)], vec![]);
    idle(&mut d);
    let token = *d
        .game
        .battlefield()
        .iter()
        .find(|&&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .expect("the copy");
    let c = d.game.chars(token).unwrap();
    assert_eq!((c.power, c.toughness), (Some(4), Some(4)));
    assert!(c.subtypes.iter().any(|s| s == "zombie") && c.subtypes.iter().any(|s| s == "bear"));
    assert_eq!(d.game.life(P0), 25, "a Zombie entered");
}

/// Tokens enter the battlefield (111.1): "whenever a creature enters" triggers for each token
/// created, and a token's own "when this enters" triggers (603.6a). Found in census r2: no token
/// triggered an enters ability.
/// CR: 111.1, 603.6a
#[test]
fn tokens_trigger_enters_abilities() {
    let src = r#"(card "Make Two Zombies" (cost {0}) (types sorcery)
  (spell (create-tokens 2 (token "Zombie" (types creature) (subtypes zombie) (colors black) (pt 2 2)))))
(card "Make Herald" (cost {0}) (types sorcery)
  (spell (create-tokens 1 (token "Herald" (types creature) (subtypes spirit) (pt 1 1)
    (triggered (enters _ (is this)) (gain-life you 100))))))
(card "Zombie Watcher" (cost {0}) (types enchantment)
  (triggered (enters _ (and creature (subtype zombie))) (gain-life you 5)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Zombie Watcher"], hand: vec!["Make Two Zombies", "Make Herald"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Make Two Zombies", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 30, "once per Zombie token");
    d.cast(P0, "Make Herald", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 130, "the token's own enters trigger");
}

/// 101.2: "can't cast" applies to casting during resolution ("cast it without paying its mana
/// cost") too. Found in census r3 (Haakon).
/// CR: 101.2, 608.2g
#[test]
fn cant_cast_applies_to_free_casts() {
    let src = r#"(card "No Creatures" (cost {0}) (types enchantment)
  (static (affect (players) (cant-cast creature))))
(card "Free Bear" (cost {0}) (types sorcery)
  (spell (choose c (cards-in you hand creature) :by you) (play-free c)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["No Creatures"], hand: vec!["Free Bear", "Runeclaw Bear"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Free Bear", &[], vec![]);
    loop {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseObject { .. }) => {
                let r = legal(&d).into_iter().find(|r| matches!(r, Response::Object(_))).unwrap();
                d.answer(r);
            }
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            _ => break,
        }
    }
    assert!(!d.game.battlefield().iter().any(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear")));
    assert!(
        d.game.view(Audience::Omniscient).players[0]
            .hand
            .iter()
            .any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear"))
    );
}

/// 701.9a: a discarded card is discarded wherever it goes: with a replacement exiling it
/// instead of putting it into the graveyard (as madness does), "whenever you discard" triggers.
/// CR: 701.9a, 702.35a
#[test]
fn discard_to_exile_is_a_discard() {
    let src = r#"(card "Exile Discards" (cost {0}) (types enchantment)
  (static (replace (moves x (owned-by you) :from hand :to graveyard) (instead (move x :to exile)))))
(card "Discard Watcher" (cost {0}) (types enchantment)
  (triggered (discarded _ (owned-by you)) (gain-life you 10)))
(card "Toss One" (cost {0}) (types sorcery)
  (spell (choose c (cards-in you hand) :by you) (discard c)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Exile Discards", "Discard Watcher"],
            hand: vec!["Toss One", "Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Toss One", &[], vec![]);
    loop {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseObject { .. }) => {
                let r = legal(&d).into_iter().find(|r| matches!(r, Response::Object(_))).unwrap();
                d.answer(r);
            }
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            _ => break,
        }
    }
    assert_eq!(
        d.game.view(Audience::Omniscient).players[0].graveyard.len(),
        1,
        "only the sorcery: the card was exiled"
    );
    assert_eq!(d.game.life(P0), 30, "still a discard");
}

/// 700.9: a permanent is modified if it has a counter, is equipped, or is enchanted by an Aura
/// its controller controls; an Aura an opponent controls doesn't make it modified.
/// CR: 700.9
#[test]
fn modified_permanents() {
    let src = r#"(card "Gauge" (cost {0}) (types artifact)
  (activated (cost {0}) (gain-life you (count (permanents (and creature modified))))))
(card "Bear A" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Elf B" (cost {0}) (types creature) (subtypes elf) (pt 2 2))
(card "Goblin C" (cost {0}) (types creature) (subtypes goblin) (pt 2 2))
(card "Human D" (cost {0}) (types creature) (subtypes human) (pt 2 2))
(card "Marker" (cost {0}) (types artifact))
(card "Test Sword" (cost {0}) (types artifact) (subtypes equipment))
(card "My Aura" (cost {0}) (types enchantment) (subtypes aura) (enchant creature))
(card "Their Aura" (cost {0}) (types enchantment) (subtypes aura curse) (enchant creature))
(card "Rig" (cost {0}) (types sorcery)
  (spell
    (for-each c (permanents (subtype bear)) (put-counters c +1/+1 1))
    (for-each c (permanents (subtype elf)) (for-each e (permanents (subtype equipment)) (attach e c)))
    (for-each m (permanents (not (controlled-by you)))
      (for-each a (permanents (subtype curse)) (effect :end-of-turn (affect a (control (controller-of m))))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Gauge", "Bear A", "Elf B", "Goblin C", "Human D", "Test Sword"],
            hand: vec!["Rig", "My Aura", "Their Aura"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Marker"], ..Spec::default() },
    );
    let find = |d: &tcg_harness::Driver, name: &str| {
        d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == name)).unwrap()
    };
    let settle = |d: &mut tcg_harness::Driver| {
        while d.game.stack_len() > 0 {
            d.answer(Response::Pass);
        }
    };
    let goblin = find(&d, "Goblin C");
    let human = find(&d, "Human D");
    d.cast(P0, "My Aura", &[TargetChoice::Object(goblin)], vec![]);
    settle(&mut d);
    d.cast(P0, "Their Aura", &[TargetChoice::Object(human)], vec![]);
    settle(&mut d);
    d.cast(P0, "Rig", &[], vec![]);
    settle(&mut d);
    let gauge = find(&d, "Gauge");
    d.activate(gauge);
    d.pay(vec![]);
    settle(&mut d);
    assert_eq!(d.game.life(P0), 23, "counter, Equipment, own Aura: three; the opponent's Aura doesn't count");
}

/// 603.2c, 508.3c: a "one or more" trigger reads how many of the batch's events it matched:
/// "whenever you attack with two or more creatures" (an intervening if on the count) and "that
/// many" in the effect; with :each-player, the count of the bound player's events.
/// CR: 603.2c, 508.3c
#[test]
fn batch_trigger_count() {
    let src = r#"(card "Two Or More" (cost {W}) (types enchantment)
  (triggered (one-or-more (attacks _ (and creature (controlled-by you))) :count n) :if (>= n 2) (gain-life you n)))
(card "Four Or More" (cost {W}) (types enchantment)
  (triggered (one-or-more (attacks _ (and creature (controlled-by you))) :count n) :if (>= n 4) (gain-life you 100)))
(card "Per Defender" (cost {W}) (types enchantment)
  (triggered (one-or-more (attacks _ creature :defender (p (opponents))) :each-player :count n) (lose-life p n)))"#;
    let sides = vec![
        Spec {
            battlefield: vec![
                "Runeclaw Bear",
                "Runeclaw Bear",
                "Runeclaw Bear",
                "Two Or More",
                "Four Or More",
                "Per Defender",
            ],
            ..Spec::default()
        },
        Spec::default(),
        Spec::default(),
    ];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    let bears: Vec<ObjectId> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .collect();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: bears[0], defender: P1 });
    d.answer(Response::Attack { attacker: bears[1], defender: P1 });
    d.answer(Response::Attack { attacker: bears[2], defender: tcg_harness::P2 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| {
        g.step() == Some(Step::DeclareBlockers) && g.stack_len() == 0
            || g.step() == Some(Step::CombatDamage)
            || g.step() == Some(Step::EndOfCombat)
    });
    let life: Vec<i64> = d.game.view(Audience::Omniscient).players.iter().map(|p| p.life).collect();
    assert_eq!(life[0], 23, "three attackers: gain 3; not four or more");
    assert_eq!(life[1], 18, "P1 attacked by two");
    assert_eq!(life[2], 19, "P2 attacked by one");
}

/// 700.9, 603.10a: "whenever a modified creature dies" looks back: a creature that died equipped
/// or with a counter was modified; one with neither wasn't.
/// CR: 700.9, 603.10a
#[test]
fn modified_creature_dies() {
    let src = r#"(card "Modified Mourner" (cost {0}) (types enchantment)
  (triggered (dies _ (and creature modified (controlled-by you))) (gain-life you 5)))
(card "Bear A" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Elf B" (cost {0}) (types creature) (subtypes elf) (pt 2 2))
(card "Goblin C" (cost {0}) (types creature) (subtypes goblin) (pt 2 2))
(card "Test Sword" (cost {0}) (types artifact) (subtypes equipment))
(card "Rig" (cost {0}) (types sorcery)
  (spell
    (for-each c (permanents (subtype bear)) (put-counters c +1/+1 1))
    (for-each c (permanents (subtype elf)) (for-each e (permanents (subtype equipment)) (attach e c)))))
(card "Wipe" (cost {0}) (types sorcery)
  (spell (for-each c (permanents creature) (destroy c))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Modified Mourner", "Bear A", "Elf B", "Goblin C", "Test Sword"],
            hand: vec!["Rig", "Wipe"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let settle = |d: &mut tcg_harness::Driver| {
        while d.game.stack_len() > 0 {
            d.answer(Response::Pass);
        }
    };
    d.cast(P0, "Rig", &[], vec![]);
    settle(&mut d);
    d.cast(P0, "Wipe", &[], vec![]);
    for _ in 0..20 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            Some(DecisionKind::Priority) | None => break,
            _ => {
                let r = legal(&d)[0].clone();
                d.answer(r);
            }
        }
    }
    assert_eq!(d.game.life(P0), 30, "the countered and the equipped creature: twice; the plain one: no");
}

/// 508.4, 110.5b: a token copy created "tapped and attacking" attacks (it was never declared, so
/// "whenever this attacks" doesn't trigger for it) and deals combat damage.
/// CR: 508.4, 707.2, 110.5b
#[test]
fn token_copy_tapped_and_attacking() {
    let src = r#"(card "Mirror Raider" (cost {0}) (types creature) (pt 2 2)
  (triggered (attacks _ (is this)) (create-token-copy this :tapped :attacking)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Mirror Raider"], ..Spec::default() },
        Spec::default(),
    );
    let raider = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Mirror Raider"))
        .unwrap();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: raider, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    let copies: Vec<_> = d.game.view(Audience::Omniscient).battlefield.iter().filter(|o| o.token).cloned().collect();
    assert_eq!(copies.len(), 1, "one copy: the copy's own attack trigger didn't fire");
    assert!(copies[0].tapped);
    assert_eq!(d.game.life(P1), 16, "both attacked");
}

/// 707.9b, 205.4: "a token that's a copy of it, except it isn't legendary": the copies aren't
/// legendary, so the legend rule (704.5j) leaves all of them.
/// CR: 707.9b, 205.4, 704.5j
#[test]
fn copy_except_not_legendary() {
    let src = r#"(card "Legend Maker" (cost {0}) (supertypes legendary) (types creature) (pt 2 2)
  (activated (cost {0}) (create-token-copy this :except ((remove-supertypes legendary)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Legend Maker"], ..Spec::default() },
        Spec::default(),
    );
    let maker = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Legend Maker"))
        .unwrap();
    for _ in 0..2 {
        d.activate(maker);
        d.pay(vec![]);
        while d.game.stack_len() > 0 {
            d.answer(Response::Pass);
        }
    }
    let makers: Vec<_> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Legend Maker"))
        .collect();
    assert_eq!(makers.len(), 3, "the original and two non-legendary copies");
    assert_eq!(makers.iter().filter(|&&o| d.game.chars(o).unwrap().supertypes.is_empty()).count(), 2);
}

/// 508.4: a card put onto the battlefield tapped and attacking attacks (never declared: its own
/// "whenever this attacks" doesn't trigger) and deals combat damage.
/// CR: 508.4
#[test]
fn put_onto_battlefield_attacking() {
    let src = r#"(card "Ambusher" (cost {0}) (types creature) (pt 1 1)
  (triggered (attacks _ (is this))
    (choose c (cards-in you hand creature) :by you :up-to 1)
    (move c :to battlefield :tapped :attacking)))
(card "Sneaky Bear" (cost {5}) (types creature) (pt 3 3)
  (triggered (attacks _ (is this)) (gain-life you 100)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Ambusher"], hand: vec!["Sneaky Bear"], ..Spec::default() },
        Spec::default(),
    );
    let amb =
        d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Ambusher")).unwrap();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: amb, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    for _ in 0..40 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseObject { .. }) => {
                let r = legal(&d).into_iter().find(|r| matches!(r, Response::Object(_))).unwrap();
                d.answer(r);
            }
            _ if d.game.step() == Some(Step::EndOfCombat) => break,
            Some(DecisionKind::Priority) => d.answer(Response::Pass),
            _ => {
                let r = legal(&d)[0].clone();
                d.answer(r);
            }
        }
    }
    let bear = d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Sneaky Bear"));
    assert!(bear.is_some_and(|b| d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == b && o.tapped)));
    assert_eq!(d.game.life(P1), 16, "1 + 3: the bear attacked");
    assert_eq!(d.game.life(P0), 20, "never declared: no attack trigger");
}

/// 700.5, 700.5a: devotion counts colored, hybrid (once) symbols among the mana costs of your
/// permanents, the God's own cost included, before its own type change.
/// CR: 700.5, 700.5a
#[test]
fn devotion() {
    let src = r#"(card "Test God" (cost {3}{R}) (supertypes legendary) (types enchantment creature) (pt 6 5)
  (static :if (< (devotion you red) 5) (affect this (set-types enchantment)))
  (activated (cost {0}) (gain-life you (devotion you red green))))
(card "Red Rock" (cost {R}{R}) (types artifact))
(card "Hybrid Rock" (cost {R/G}) (types artifact))"#;
    let god_is_creature = |extra: usize| {
        let mut bf = vec!["Test God", "Red Rock", "Hybrid Rock"];
        bf.extend(std::iter::repeat_n("Red Rock", extra));
        let d = tcg_harness::scenario_with(cards(src), Spec { battlefield: bf, ..Spec::default() }, Spec::default());
        let god = d
            .game
            .battlefield()
            .iter()
            .copied()
            .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Test God"))
            .unwrap();
        (d.game.chars(god).unwrap().is(tcg_ir::CardType::Creature), d, god)
    };
    assert!(!god_is_creature(0).0, "1 + 2 + 1 = 4");
    let (creature, mut d, god) = god_is_creature(1);
    assert!(creature, "4 + 2 = 6");
    d.activate(god);
    d.pay(vec![]);
    while d.game.stack_len() > 0 {
        d.answer(Response::Pass);
    }
    assert_eq!(d.game.life(P0), 26, "red and green: 1 + 2 + 2 + 1 (the hybrid once)");
}

/// 201.2b: "differently named": the number of different names among a set.
/// CR: 201.2b
#[test]
fn names_among() {
    let src = r#"(card "Name Counter" (cost {0}) (types artifact)
  (activated (cost {0}) (gain-life you (names-among (permanents (controlled-by you))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Name Counter", "Runeclaw Bear", "Runeclaw Bear", "Island", "Island", "Forest"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let nc = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Name Counter"))
        .unwrap();
    d.activate(nc);
    d.pay(vec![]);
    while d.game.stack_len() > 0 {
        d.answer(Response::Pass);
    }
    assert_eq!(d.game.life(P0), 24, "Name Counter, Runeclaw Bear, Island, Forest");
}

/// 702.73a: a changeling is every creature type (205.3m's list, not only the pool's).
/// CR: 702.73a, 205.3m
#[test]
fn changeling() {
    let src = r#"(card "Shapeshifter" (cost {0}) (types creature) (subtypes shapeshifter) (pt 1 1) (keyword changeling))
(card "Type Counter" (cost {0}) (types artifact)
  (activated (cost {0})
    (gain-life you (+ (count (permanents (subtype elf))) (+ (count (permanents (subtype goblin))) (count (permanents (subtype kraken))))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Type Counter", "Shapeshifter", "Runeclaw Bear"], ..Spec::default() },
        Spec::default(),
    );
    let tc = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Type Counter"))
        .unwrap();
    d.activate(tc);
    d.pay(vec![]);
    while d.game.stack_len() > 0 {
        d.answer(Response::Pass);
    }
    assert_eq!(d.game.life(P0), 23, "an Elf, a Goblin and a Kraken; the Bear is none");
}

/// 611.2c: "+X/+X until end of turn, where X is your devotion" is fixed as the effect is created:
/// more devotion afterwards doesn't change it (census g2, Aspect of Hydra).
/// CR: 611.2c
#[test]
fn effect_values_fixed_on_resolution() {
    let src = r#"(card "Hydra Aspect" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (modify-pt (devotion you green) 0)))))
(card "Green Rock" (cost {G}{G}) (types artifact))
(card "Rock Drop" (cost {0}) (types sorcery)
  (spell (choose c (cards-in you hand (named-as-rock)) :by you) (move c :to battlefield)))"#;
    let src = src.replace("(named-as-rock)", "artifact");
    let mut d = tcg_harness::scenario_with(
        cards(&src),
        Spec {
            battlefield: vec!["Runeclaw Bear", "Green Rock"],
            hand: vec!["Hydra Aspect", "Rock Drop", "Green Rock"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .unwrap();
    let settle = |d: &mut tcg_harness::Driver| {
        for _ in 0..20 {
            match d.game.pending().map(|p| p.kind.clone()) {
                Some(DecisionKind::ChooseObject { .. }) => {
                    let r = legal(d).into_iter().find(|r| matches!(r, Response::Object(_))).unwrap();
                    d.answer(r);
                }
                Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
                _ => break,
            }
        }
    };
    d.cast(P0, "Hydra Aspect", &[TargetChoice::Object(bear)], vec![]);
    settle(&mut d);
    assert_eq!(d.game.chars(bear).unwrap().power, Some(5), "2 + devotion 3 (the Bear's G, the Rock's GG)");
    d.cast(P0, "Rock Drop", &[], vec![]);
    settle(&mut d);
    assert_eq!(d.game.chars(bear).unwrap().power, Some(5), "devotion is 5 now; X stays 3");
}

/// Answer choices (first legal object, else first legal) and pass with a nonempty stack.
fn settle_all(d: &mut tcg_harness::Driver) {
    for _ in 0..40 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            Some(DecisionKind::Priority) | None => break,
            _ => {
                let l = legal(d);
                let r = l.iter().find(|r| matches!(r, Response::Object(_))).cloned().unwrap_or_else(|| l[0].clone());
                d.answer(r);
            }
        }
    }
}

/// 701.44a: explore: a land on top goes to hand; otherwise a +1/+1 counter (and the card may go
/// to the graveyard).
/// CR: 701.44a
#[test]
fn explore() {
    let src =
        r#"(card "Explorer" (cost {0}) (types creature) (pt 1 1) (triggered (enters _ (is this)) (explore this)))"#;
    // The hand: the other Explorer and the 7-card opening hand, and the land.
    for (top, counters, hand) in [("Forest", 0, 9), ("Runeclaw Bear", 1, 8)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec!["Explorer", "Explorer"], library: Some(vec![top; 30]), ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, "Explorer", &[], vec![]);
        settle_all(&mut d);
        let v = d.game.view(Audience::Omniscient);
        let ex = v.battlefield.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Explorer")).unwrap();
        assert_eq!(ex.counters.iter().map(|c| c.1).sum::<u32>(), counters, "{top}");
        assert_eq!(v.players[0].hand.len(), hand, "{top}: the other Explorer, and the land");
    }
}

/// 701.47a: amass: with no Army, a 0/0 Army token is created first; then N +1/+1 counters on an
/// Army, which becomes the subtype.
/// CR: 701.47a
#[test]
fn amass() {
    let src = r#"(card "Amasser" (cost {0}) (types sorcery) (spell (amass you orc 2)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Amasser", "Amasser"], ..Spec::default() },
        Spec::default(),
    );
    for _ in 0..2 {
        d.cast(P0, "Amasser", &[], vec![]);
        settle_all(&mut d);
    }
    let armies: Vec<_> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.subtypes.iter().any(|s| s == "army")))
        .collect();
    assert_eq!(armies.len(), 1, "one Army: the second amass grew it");
    let c = d.game.chars(armies[0]).unwrap();
    assert_eq!((c.power, c.toughness), (Some(4), Some(4)));
    assert!(c.subtypes.iter().any(|s| s == "orc"));
}

/// 702.84a: unearth: back from the graveyard with haste; exiled at the next end step.
/// CR: 702.84a
#[test]
fn unearth() {
    let src = r#"(card "Unearther" (cost {5}) (types creature) (pt 2 1) (keyword unearth {0}))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { graveyard: vec!["Unearther"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.activate(card);
    d.pay(vec![]);
    settle_all(&mut d);
    let back = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Unearther"))
        .expect("returned");
    assert!(d.game.chars(back).unwrap().has("haste"));
    d.pass_until(|g| g.step() == Some(Step::Cleanup));
    let v = d.game.view(Audience::Omniscient);
    assert!(
        v.exile.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Unearther")),
        "exiled at the end step"
    );
}

/// 702.49a, 702.49c: ninjutsu: after blockers, return an unblocked attacker to hand and put the
/// ninja onto the battlefield tapped and attacking the player that creature attacked.
/// CR: 702.49a, 702.49c, 509.1h
#[test]
fn ninjutsu() {
    let src = r#"(card "Test Ninja" (cost {5}) (types creature) (subtypes ninja) (pt 3 3) (keyword ninjutsu {0}))"#;
    let sides = vec![
        Spec { battlefield: vec!["Runeclaw Bear"], hand: vec!["Test Ninja"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    ];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    let bear = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .unwrap();
    let ninja = d.find(P0, "Test Ninja", false);
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    assert!(
        !legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == ninja)),
        "no unblocked attacker yet"
    );
    d.answer(Response::Attack { attacker: bear, defender: tcg_harness::P2 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| {
        g.step() == Some(Step::DeclareBlockers)
            && matches!(g.pending().map(|p| (&p.kind, p.decider)), Some((DecisionKind::Priority, P0)))
    });
    d.activate(ninja);
    d.pay(vec![Response::Object(bear)]);
    settle_all(&mut d);
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    let life: Vec<i64> = d.game.view(Audience::Omniscient).players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![20, 20, 17], "the ninja hit P2, whom the Bear attacked");
    assert!(
        d.game.view(Audience::Omniscient).players[0]
            .hand
            .iter()
            .any(|o| o.id != ninja && d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear"))
    );
}

/// 508.4: a token created "tapped and attacking that player" attacks the named player, not one
/// its controller picks.
/// CR: 508.4
#[test]
fn token_attacks_given_player() {
    let src = r#"(card "Herald" (cost {0}) (types creature) (pt 1 1)
  (triggered (attacks _ (is this) :defender (p (players)))
    (create-tokens 1 (token "Soldier" (types creature) (subtypes soldier) (pt 2 2)) :attacks p)))"#;
    let sides = vec![Spec { battlefield: vec!["Herald"], ..Spec::default() }, Spec::default(), Spec::default()];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    let h =
        d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Herald")).unwrap();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: h, defender: tcg_harness::P2 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    let life: Vec<i64> = d.game.view(Audience::Omniscient).players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![20, 20, 17], "the token attacked P2 with the Herald");
}

/// 701.15b: a goaded creature must attack, and must attack a player other than its goader when
/// it can; with only the goader to attack, it attacks the goader.
/// CR: 701.15a, 701.15b, 508.1d
#[test]
fn goad() {
    let src = r#"(card "Goader" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (goad t)))"#;
    // Three players: P1 goads P0's Bear; on P0's turn it must attack, and not P1.
    let sides = vec![
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
        Spec { hand: vec!["Goader"], ..Spec::default() },
        Spec::default(),
    ];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    let bear = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Runeclaw Bear"))
        .unwrap();
    // P1 goads the Bear before P0's combat.
    d.pass_until(|g| matches!(g.pending().map(|p| (&p.kind, p.decider)), Some((DecisionKind::Priority, P1))));
    d.cast(P1, "Goader", &[TargetChoice::Object(bear)], vec![]);
    settle_all(&mut d);
    d.pass_until(|g| {
        matches!(g.pending().map(|p| (&p.kind, p.decider)), Some((DecisionKind::Declare(DeclareKind::Attackers), P0)))
    });
    let l = legal(&d);
    assert!(!l.contains(&Response::Done), "it must attack");
    assert!(l.contains(&Response::Attack { attacker: bear, defender: tcg_harness::P2 }));
    assert!(
        !l.contains(&Response::Attack { attacker: bear, defender: P1 }),
        "not the goader, when another player can be attacked"
    );
}

/// 603.7: "at the beginning of the next turn's upkeep": it triggers in the next turn only (here
/// the opponent's), not in a later one.
/// CR: 603.7, 503.1
#[test]
fn next_turns_upkeep() {
    let src = r#"(card "Later" (cost {0}) (types sorcery)
  (spell (delayed (step-begins upkeep) :next-turn (gain-life you 5))))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { hand: vec!["Later"], ..Spec::default() }, Spec::default());
    d.cast(P0, "Later", &[], vec![]);
    settle_all(&mut d);
    let turn = |d: &tcg_harness::Driver| d.game.view(Audience::Omniscient).turn;
    let t0 = turn(&d);
    d.pass_until(|g| g.view(Audience::Omniscient).turn == t0 + 1 && g.step() == Some(Step::Draw));
    assert_eq!(d.game.life(P0), 25, "the next turn's upkeep");
    d.pass_until(|g| g.view(Audience::Omniscient).turn == t0 + 2 && g.step() == Some(Step::Draw));
    assert_eq!(d.game.life(P0), 25, "not the one after");
}

/// 500.7: an extra turn comes right after this one, and the turn order then resumes after the
/// turn it followed: P0, P0 (extra), P1, P2 in a three-player game.
/// CR: 500.7
#[test]
fn extra_turn() {
    let src = r#"(card "Time Walk Test" (cost {0}) (types sorcery) (spell (extra-turn you)))"#;
    let sides = vec![Spec { hand: vec!["Time Walk Test"], ..Spec::default() }, Spec::default(), Spec::default()];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    d.cast(P0, "Time Walk Test", &[], vec![]);
    settle_all(&mut d);
    let t0 = d.game.view(Audience::Omniscient).turn;
    let mut order = Vec::new();
    for k in 1..=3 {
        d.pass_until(|g| g.view(Audience::Omniscient).turn == t0 + k);
        order.push(d.game.view(Audience::Omniscient).active);
    }
    assert_eq!(order, vec![P0, P1, tcg_harness::P2]);
}

/// 702.85a, 113.6k: cascade granted to a spell on the stack ("commander spells you cast have
/// cascade", Flamekin Herald) triggers like a printed one.
/// CR: 702.85a, 113.6k
#[test]
fn granted_cascade() {
    let src = r#"(card "Cascade Granter" (cost {0}) (types enchantment)
  (static (affect (spells (controlled-by you)) (add-ability (keyword cascade)))))
(card "Plain Big" (cost {3}) (types sorcery) (spell (gain-life you 1)))
(card "Cheap Gift" (cost {1}) (types sorcery) (spell (gain-life you 5)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Forest", "Forest", "Forest", "Cascade Granter"],
            hand: vec!["Plain Big"],
            library: Some({
                let mut l = vec!["Forest"; 29];
                l.push("Cheap Gift");
                l
            }),
            ..Spec::default()
        },
        Spec::default(),
    );
    let card = d.find(P0, "Plain Big", false);
    d.answer(Response::Cast(card));
    d.pay(vec![]);
    settle_all(&mut d);
    assert_eq!(d.game.life(P0), 26, "the cascaded Cheap Gift (5) and Plain Big (1)");
}

/// 702.24a: cumulative upkeep: an age counter each upkeep, then pay the cost once per counter
/// or sacrifice it. With two Forests: {G}, then {G}{G}, then {G}{G}{G} can't be paid.
/// CR: 702.24a
#[test]
fn cumulative_upkeep() {
    let src = r#"(card "Ager" (cost {0}) (types creature) (pt 3 3) (keyword cumulative-upkeep {G}))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Forest", "Forest"], hand: vec!["Ager"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Ager", &[], vec![]);
    settle_all(&mut d);
    let ager =
        d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Ager")).unwrap();
    let mut seen = Vec::new();
    for _ in 0..4000 {
        let Some(p) = d.game.pending() else { break };
        let l = legal(&d);
        // Pay whenever possible; otherwise the first choice.
        let r = l
            .iter()
            .find(|r| matches!(r, Response::Bool(true) | Response::PayPart(_) | Response::Spend(_)))
            .cloned()
            .unwrap_or_else(|| if matches!(p.kind, DecisionKind::Priority) { Response::Pass } else { l[0].clone() });
        d.answer(r);
        let age = d
            .game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .find(|o| o.id == ager)
            .map(|o| o.counters.iter().map(|c| c.1).sum::<u32>());
        if seen.last() != Some(&age) {
            seen.push(age);
        }
        if age.is_none() {
            break;
        }
    }
    assert_eq!(
        seen,
        vec![Some(0), Some(1), Some(2), None],
        "paid {{G}} and {{G}}{{G}}; {{G}}{{G}}{{G}} unpayable: sacrificed"
    );
}

/// 308.1, 308.2: a kindred instant is cast as an instant, and its subtype is a creature type.
/// CR: 308.1, 308.2
#[test]
fn kindred() {
    let src = r#"(card "Elvish Trick" (cost {0}) (types kindred instant) (subtypes elf)
  (spell (gain-life you (count (cards-in you graveyard (subtype elf))))))
(card "Elf Lord Test" (cost {0}) (types enchantment)
  (static (affect (spells (subtype elf)) (add-ability (keyword cascade)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Elvish Trick", "Elvish Trick"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Elvish Trick", &[], vec![]);
    settle_all(&mut d);
    // Cast again in response-free time: the first is in the graveyard now and is an Elf.
    d.cast(P0, "Elvish Trick", &[], vec![]);
    settle_all(&mut d);
    assert_eq!(d.game.life(P0), 21, "the first: none yet; the second: one Elf card in the graveyard");
}

/// 702.35a: madness: a discarded madness card is exiled instead (still a discard), and its owner
/// may cast it for its madness cost; if not, it goes to the graveyard.
/// CR: 702.35a, 701.9a
#[test]
fn madness() {
    let src = r#"(card "Mad Bolt" (cost {3}{R}) (types instant) (keyword madness {R})
  (spell (target t (players)) (damage this 3 t)))
(card "Toss It" (cost {0}) (types sorcery)
  (spell (choose c (cards-in you hand (named-mad)) :by you) (discard c)))"#;
    let src = src.replace("(named-mad)", "instant");
    for cast in [true, false] {
        let mut d = tcg_harness::scenario_with(
            cards(&src),
            Spec {
                battlefield: vec!["Mountain"],
                hand: vec!["Toss It", "Mad Bolt"],
                library: Some(vec!["Island"; 30]),
                ..Spec::default()
            },
            Spec::default(),
        );
        d.cast(P0, "Toss It", &[], vec![]);
        for _ in 0..60 {
            let Some(p) = d.game.pending() else { break };
            let l = legal(&d);
            let r = match p.kind {
                DecisionKind::Priority if d.game.stack_len() > 0 => Response::Pass,
                DecisionKind::Priority => break,
                _ => l
                    .iter()
                    .find(|r| matches!(r, Response::Bool(b) if *b == cast))
                    .or_else(|| l.iter().find(|r| matches!(r, Response::Target(TargetChoice::Player(P1)))))
                    .or_else(|| {
                        l.iter().find(|r| matches!(r, Response::PayPart(_) | Response::Spend(_) | Response::Object(_)))
                    })
                    .cloned()
                    .unwrap_or_else(|| l[0].clone()),
            };
            d.answer(r);
        }
        let v = d.game.view(Audience::Omniscient);
        let in_gy = v.players[0].graveyard.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Mad Bolt"));
        if cast {
            assert_eq!(d.game.life(P1), 17, "cast for its madness cost");
            assert!(in_gy, "resolved");
        } else {
            assert_eq!(d.game.life(P1), 20);
            assert!(in_gy, "declined: into the graveyard");
        }
        assert!(v.exile.is_empty());
    }
}

/// 712.11a: a double-faced card put onto the battlefield transformed enters back face up (its
/// back face's enters trigger fires); a card that isn't double-faced stays in its zone.
/// CR: 712.11a
#[test]
fn enters_transformed() {
    let src = r#"(card "Two Faced" (cost {5}) (types creature) (pt 1 1)
  (back-face "Back Side" (types creature) (colors black) (pt 4 4)
    (triggered (enters _ (is this)) (gain-life you 7))))
(card "One Faced" (cost {5}) (types creature) (pt 2 2))
(card "Raise Turned" (cost {0}) (types sorcery)
  (spell (for-each c (cards-in you graveyard creature) (move c :to battlefield :transformed))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { graveyard: vec!["Two Faced", "One Faced"], hand: vec!["Raise Turned"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Raise Turned", &[], vec![]);
    settle_all(&mut d);
    let names: Vec<String> =
        d.game.battlefield().iter().filter_map(|&o| d.game.chars(o).map(|c| c.name.clone())).collect();
    assert!(names.contains(&"Back Side".to_string()), "{names:?}");
    assert!(!names.contains(&"One Faced".to_string()), "712.11a: not double-faced, it stays: {names:?}");
    let gy = d.game.view(Audience::Omniscient).players[0].graveyard.clone();
    assert!(gy.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "One Faced")), "still in the graveyard");
    assert_eq!(d.game.life(P0), 27, "the back face's enters trigger");
}

/// 122.5: move counters: one of the kind the controller picks among the source's kinds, or all of
/// every kind; never onto the same object.
/// CR: 122.5
#[test]
fn move_counters() {
    let src = r#"(card "Bear A" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Elf B" (cost {0}) (types creature) (subtypes elf) (pt 2 2))
(card "Rig" (cost {0}) (types sorcery)
  (spell (for-each c (permanents (subtype bear)) (put-counters c +1/+1 2) (put-counters c charge 1))))
(card "Move One" (cost {0}) (types sorcery)
  (spell (for-each a (permanents (subtype bear)) (for-each b (permanents (subtype elf)) (move-counters a b 1)))))
(card "Move All" (cost {0}) (types sorcery)
  (spell (for-each a (permanents (subtype bear)) (for-each b (permanents (subtype elf)) (move-counters a b)))))"#;
    let counters = |d: &tcg_harness::Driver, sub: &str| -> Vec<(String, u32)> {
        let o = d
            .game
            .battlefield()
            .iter()
            .copied()
            .find(|&o| d.game.chars(o).is_some_and(|c| c.subtypes.iter().any(|s| s == sub)))
            .unwrap();
        let mut v = d.game.view(Audience::Omniscient).battlefield.iter().find(|x| x.id == o).unwrap().counters.clone();
        v.sort();
        v
    };
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Bear A", "Elf B"], hand: vec!["Rig", "Move One", "Move All"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Rig", &[], vec![]);
    settle_all(&mut d);
    d.cast(P0, "Move One", &[], vec![]);
    // Two kinds: the controller picks one (index 0 of +1/+1, charge in name order: +1/+1).
    for _ in 0..20 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseNumber { max, .. }) => {
                assert_eq!(max, 1, "two kinds to pick from");
                d.answer(Response::Number(0));
            }
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            _ => break,
        }
    }
    assert_eq!(counters(&d, "elf"), vec![("+1/+1".to_string(), 1)]);
    d.cast(P0, "Move All", &[], vec![]);
    settle_all(&mut d);
    assert!(counters(&d, "bear").is_empty());
    assert_eq!(counters(&d, "elf"), vec![("+1/+1".to_string(), 2), ("charge".to_string(), 1)]);
}

/// 205.3m: an effect making a creature every creature type, and one taking all its creature
/// types away (its other subtypes stay).
/// CR: 205.3m, 613.1d
#[test]
fn all_and_no_creature_types() {
    let src = r#"(card "Every Type" (cost {0}) (types enchantment)
  (static (affect (permanents (and creature (subtype bear))) (all-creature-types))))
(card "No Type" (cost {0}) (types enchantment)
  (static (affect (permanents (and artifact creature)) (no-creature-types))))
(card "Golem Gear" (cost {0}) (types artifact creature) (subtypes equipment golem) (pt 1 1))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Every Type", "No Type", "Runeclaw Bear", "Golem Gear"], ..Spec::default() },
        Spec::default(),
    );
    let find = |name: &str| {
        d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == name)).unwrap()
    };
    let bear = d.game.chars(find("Runeclaw Bear")).unwrap();
    assert!(bear.subtypes.iter().any(|s| s == "kraken") && bear.subtypes.iter().any(|s| s == "elf"));
    let gear = d.game.chars(find("Golem Gear")).unwrap();
    assert_eq!(gear.subtypes, vec!["equipment".to_string()], "the creature type gone, the artifact type kept");
}
