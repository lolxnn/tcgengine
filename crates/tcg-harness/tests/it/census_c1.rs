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

/// A computed number of targets ("up to X target creatures") isn't supported: the compiler
/// refuses it instead of reading it as one target (found by Nyssa of Traken's doubt).
#[test]
fn computed_target_count_is_refused() {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let src = r#"(card "T" (cost {U}) (types sorcery) (spell (target ts creature-permanent :up-to n) (tap ts)))"#;
    let e = tcg_lang::compile_source(src, &prelude).unwrap_err();
    assert!(format!("{e:?}").contains("computed number of targets"), "{e:?}");
}
