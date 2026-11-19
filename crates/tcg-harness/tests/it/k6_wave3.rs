//! K6 scenarios, wave 3: planeswalkers, multi-target division, delayed and graveyard triggers,
//! intervening-if, modes, characteristic-defining P/T, attack requirements, skipped combat.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn named(d: &Driver, name: &str) -> Vec<ObjectId> {
    d.game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == name))
        .map(|o| o.id)
        .collect()
}

fn in_graveyard(d: &Driver, p: PlayerId, name: &str) -> bool {
    d.game.view(Audience::Omniscient).players[p.0 as usize]
        .graveyard
        .iter()
        .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == name))
}

fn activate_nth(d: &mut Driver, source: ObjectId, n: usize) {
    let l = legal(d);
    let acts: Vec<Response> =
        l.into_iter().filter(|r| matches!(r, Response::Activate { source: s, .. } if *s == source)).collect();
    d.answer(acts[n].clone());
}

/// CR: 306.5b, 606.3, 606.4, 120.3c, 704.5i, 508.1b
#[test]
fn planeswalker_loyalty_and_attacks() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island", "Island", "Island", "Island", "Island"],
            hand: vec!["Jace, Memory Adept"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear", "Siege Mastodon"], ..Spec::default() },
    );
    d.cast(P0, "Jace, Memory Adept", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let jace = named(&d, "Jace, Memory Adept")[0];
    // +1: draw a card, target player mills a card; loyalty 4 -> 5; only one loyalty ability a turn.
    activate_nth(&mut d, jace, 0);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == jace)), "606.3");
    // P1 attacks Jace with both creatures: 5 damage removes 5 loyalty; Jace dies.
    d.pass_until(|g| {
        g.turn_number() == 2 && pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers)))
    });
    let bear = d.find(P1, "Runeclaw Bear", true);
    let mastodon = d.find(P1, "Siege Mastodon", true);
    d.answer(Response::AttackPlaneswalker { attacker: bear, planeswalker: jace });
    d.answer(Response::AttackPlaneswalker { attacker: mastodon, planeswalker: jace });
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P0), 20, "the damage went to Jace");
    assert!(in_graveyard(&d, P0, "Jace, Memory Adept"), "0 loyalty: graveyard");
}

/// CR: 601.2c, 601.2d
#[test]
fn inferno_titan_divides_its_damage() {
    let mut d = scenario(
        Spec { battlefield: [vec!["Mountain"; 6]].concat(), hand: vec!["Inferno Titan"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    d.cast(P0, "Inferno Titan", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.answer(Response::Done);
    // 601.2d: the Bear gets 2 (at least 1 each); P1 the rest.
    let DecisionKind::ChooseNumber { min, max, .. } = d.pending() else { panic!("{:?}", d.pending()) };
    assert_eq!((min, max), (1, 2));
    d.answer(Response::Number(2));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P1), 19);
    assert!(named(&d, "Runeclaw Bear").is_empty());
}

/// CR: 603.7a, 603.7c
#[test]
fn crumbling_colossus_delayed_sacrifice() {
    let mut d = scenario(Spec { battlefield: vec!["Crumbling Colossus"], ..Spec::default() }, Spec::default());
    let c = d.find(P0, "Crumbling Colossus", true);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: c, defender: P1 });
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    assert_eq!(d.game.life(P1), 13);
    assert!(in_graveyard(&d, P0, "Crumbling Colossus"), "sacrificed at end of combat");
}

/// CR: 603.4
#[test]
fn call_to_the_grave_intervening_if() {
    let mut d = scenario(Spec { battlefield: vec!["Call to the Grave"], ..Spec::default() }, Spec::default());
    d.pass_until(|g| g.step() == Some(Step::Cleanup) || g.turn_number() == 2);
    assert!(in_graveyard(&d, P0, "Call to the Grave"), "no creatures at the end step");
    // A Zombie isn't sacrificed in the upkeep, so a creature remains at the end step.
    let mut d =
        scenario(Spec { battlefield: vec!["Call to the Grave", "Gravedigger"], ..Spec::default() }, Spec::default());
    d.pass_until(|g| g.turn_number() == 2);
    assert!(!named(&d, "Call to the Grave").is_empty(), "a creature: it didn't trigger");
}

/// CR: 113.6, 603.10
#[test]
fn chandras_phoenix_returns_from_the_graveyard() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain"],
            hand: vec!["Shock"],
            graveyard: vec!["Chandra's Phoenix"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(!in_graveyard(&d, P0, "Chandra's Phoenix"), "returned to hand");
}

/// CR: 700.2a, 604.3
#[test]
fn modes_and_characteristic_defining_pt() {
    let mut d =
        scenario(Spec { battlefield: vec!["Skinshifter", "Forest", "Forest"], ..Spec::default() }, Spec::default());
    let s = d.find(P0, "Skinshifter", true);
    d.activate(s);
    let DecisionKind::ChooseNumber { min, max, reason: Reason::Mode } = d.pending() else {
        panic!("{:?}", d.pending())
    };
    assert_eq!((min, max), (1, 3));
    d.answer(Response::Number(3));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(s).unwrap();
    assert_eq!((c.power, c.toughness), (Some(0), Some(8)));
    assert!(
        !legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == s)),
        "once each turn"
    );
    let d = scenario(
        Spec { battlefield: vec!["Dungrove Elder", "Forest", "Forest", "Forest"], ..Spec::default() },
        Spec::default(),
    );
    let e = d.find(P0, "Dungrove Elder", true);
    assert_eq!(d.game.chars(e).unwrap().power, Some(3));
}

/// CR: 508.1d
#[test]
fn alluring_siren_forces_an_attack() {
    let mut d = scenario(
        Spec { battlefield: vec!["Alluring Siren"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let siren = d.find(P0, "Alluring Siren", true);
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.pass_until(|g| {
        g.turn_number() == 2 && g.step() == Some(Step::Upkeep) && pending(g, |k| matches!(k, DecisionKind::Priority))
    });
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority)));
    d.activate(siren);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    assert_eq!(legal(&d), vec![Response::Attack { attacker: bear, defender: P0 }], "it must attack");
}

/// CR: 500.11
#[test]
fn stonehorn_dignitary_skips_the_next_combat() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains"; 4], hand: vec!["Stonehorn Dignitary"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    d.cast(P0, "Stonehorn Dignitary", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(|g| g.turn_number() == 3);
    let combat_steps =
        d.game.log().iter().any(|e| matches!(e.env.event, Event::StepBegan { step: Step::DeclareAttackers }));
    let p1_combat = d
        .game
        .log()
        .iter()
        .skip_while(|e| !matches!(e.env.event, Event::TurnBegan { number: 2, .. }))
        .take_while(|e| !matches!(e.env.event, Event::TurnBegan { number: 3, .. }))
        .any(|e| matches!(e.env.event, Event::StepBegan { step: Step::BeginningOfCombat }));
    assert!(combat_steps && !p1_combat, "P1's turn had no combat phase");
}

/// CR: 107.3, 601.2f ("spend only black mana on X")
#[test]
fn consume_spirit_needs_black_mana_for_x() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Swamp", "Swamp", "Mountain", "Mountain"],
            hand: vec!["Consume Spirit"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let card = d.find(P0, "Consume Spirit", false);
    d.answer(Response::Cast(card));
    d.answer(Response::Number(1)); // 601.2b: X first
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (21, 19));
    // {1}{B} + {B} for X: both Swamps were needed.
    let v = d.game.view(Audience::Omniscient);
    let swamps_tapped =
        v.battlefield.iter().filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Swamp") && o.tapped).count();
    assert_eq!(swamps_tapped, 2);
}
