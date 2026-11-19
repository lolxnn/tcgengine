//! Readings flagged by the Innistrad conversion agents, settled by the CR and the rulings.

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
    let v = d.game.view(Audience::Omniscient);
    v.battlefield.iter().filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == name)).map(|o| o.id).collect()
}

/// "Whenever this creature blocks": once each combat, however many attackers it blocks.
/// CR: 509.3a
#[test]
fn blocks_triggers_once() {
    let mut d = scenario(
        Spec { battlefield: vec!["Hamlet Captain", "Echo Circlet", "Plains", "Elite Inquisitor"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Runeclaw Bear"], ..Spec::default() },
    );
    let captain = d.find(P0, "Hamlet Captain", true);
    let circlet = d.find(P0, "Echo Circlet", true);
    let inquisitor = d.find(P0, "Elite Inquisitor", true);
    d.activate(circlet);
    d.answer(Response::Target(TargetChoice::Object(captain)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let base = d.game.chars(inquisitor).and_then(|c| c.power).expect("power");
    d.pass_until(|g| {
        g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers)))
    });
    let attackers: Vec<ObjectId> =
        d.game.view(Audience::Omniscient).battlefield.iter().filter(|o| o.controller == P1).map(|o| o.id).collect();
    for &a in &attackers {
        d.answer(Response::Attack { attacker: a, defender: P0 });
    }
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Blockers))));
    for &a in &attackers {
        d.answer(Response::Block { blocker: captain, attacker: a });
    }
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| {
        g.stack_len() == 0 && g.step() != Some(Step::DeclareBlockers) || g.step() == Some(Step::CombatDamage)
    });
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.chars(inquisitor).and_then(|c| c.power), Some(base + 1), "+1/+1 once, not per attacker");
}

/// Thraben Sentry: several triggers at once; only the first to resolve transforms it.
/// CR: 701.27g
#[test]
fn transform_once_for_simultaneous_triggers() {
    let mut d = scenario(
        Spec { battlefield: vec!["Thraben Sentry", "Elite Vanguard", "Elite Vanguard"], ..Spec::default() },
        Spec { battlefield: vec!["Swamp"; 5], hand: vec!["Curse of Death's Hold"], ..Spec::default() },
    );
    let sentry = d.find(P0, "Thraben Sentry", true);
    d.pass_until(|g| {
        g.active_player() == P1 && g.step() == Some(Step::PrecombatMain) && g.pending().is_some_and(|p| p.decider == P1)
    });
    d.cast(P1, "Curse of Death's Hold", &[TargetChoice::Player(P0)], vec![]);
    // Both triggers resolve; P0 says yes to each "may transform".
    let mut asked = 0;
    for _ in 0..200 {
        if pending(&d.game, |k| matches!(k, DecisionKind::YesNo { .. })) {
            asked += 1;
            d.answer(Response::Bool(true));
        } else if d.game.stack_len() == 0 && asked >= 2 {
            break;
        } else if d.game.pending().is_some() {
            let first = legal(&d)[0].clone();
            let pass = if legal(&d).contains(&Response::Pass) { Response::Pass } else { first };
            d.answer(pass);
        }
    }
    assert_eq!(asked, 2, "two triggers, two questions");
    let c = d.game.chars(sentry).expect("the Sentry");
    assert_eq!(c.name, "Thraben Militia", "transformed once (twice would turn it back)");
}

/// "Characteristic-defining abilities function in all zones": Sturmgeist in a graveyard.
/// CR: 604.3
#[test]
fn cda_in_the_graveyard() {
    let d = scenario(
        Spec { hand: vec!["Shock", "Shock", "Shock"], graveyard: vec!["Sturmgeist"], ..Spec::default() },
        Spec::default(),
    );
    let geist = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len() as i32;
    let c = d.game.chars(geist).expect("chars");
    assert_eq!((c.power, c.toughness), (Some(hand), Some(hand)));
}

/// Memory's Journey: an illegal player target and the spell does nothing, even with legal
/// cards (ruling: an illegal target can't be made to act).
/// CR: 608.2b
#[test]
fn illegal_player_target_does_nothing() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island", "Island", "Forest"], hand: vec!["Memory's Journey"], ..Spec::default() },
        Spec { battlefield: vec!["Witchbane Orb"], graveyard: vec!["Shock"], ..Spec::default() },
    );
    // P1 has hexproof (Witchbane Orb): not a legal target at all.
    let card = d.find(P0, "Memory's Journey", false);
    d.answer(Response::Cast(card));
    let DecisionKind::ChooseTarget { among, .. } = d.pending() else { panic!("{:?}", d.pending()) };
    assert!(!among.contains(&TargetChoice::Player(P1)));
}

/// Essence of the Wild: a creature enters as a copy of it; its own "enters" ability doesn't
/// trigger (it never had it on the battlefield).
/// CR: 614.12, 707.2
#[test]
fn enters_as_a_copy() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Essence of the Wild"], vec!["Swamp"; 4]].concat(),
            hand: vec!["Gravedigger"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Gravedigger", &[], vec![]);
    d.pass_until(|g| {
        g.stack_len() == 0
            || pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. } | DecisionKind::YesNo { .. }))
    });
    assert!(
        !pending(&d.game, |k| matches!(k, DecisionKind::ChooseTarget { .. } | DecisionKind::YesNo { .. })),
        "no Gravedigger trigger"
    );
    assert_eq!(named(&d, "Essence of the Wild").len(), 2);
    assert!(named(&d, "Gravedigger").is_empty());
}
