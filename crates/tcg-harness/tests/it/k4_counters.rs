//! K4 exit scenarios, part 3c: counters, tokens, X, fixed sets, trample. Expected results are the
//! stress catalog's traces, confirmed by rulings.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn named_on_battlefield(d: &Driver, name: &str) -> Vec<ObjectId> {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield
        .iter()
        .filter(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == name))
        .map(|o| o.id)
        .collect()
}

/// Answer a 616.1 choice by the source's card name.
fn order_replacement(d: &mut Driver, first: &str) {
    let DecisionKind::ChooseNumber { reason: Reason::Replacement { sources }, .. } = d.pending() else {
        panic!("expected a 616.1 choice, got {:?}", d.pending())
    };
    let i = sources.iter().position(|s| d.game.chars(*s).is_some_and(|c| c.name == first)).expect("source");
    d.answer(Response::Number(i as u32));
}

/// Cast Primordial Hydra with X = 2 under Hardened Scales and Doubling Season, applying `first`
/// first; the counters it enters with.
fn hydra(first: &str) -> (Driver, ObjectId, u32) {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Forest", "Forest", "Forest", "Forest", "Hardened Scales", "Doubling Season"],
            hand: vec!["Primordial Hydra"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let card = d.find(P0, "Primordial Hydra", false);
    d.answer(Response::Cast(card));
    assert!(matches!(d.pending(), DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. }));
    d.answer(Response::Number(2));
    d.pay(vec![]);
    d.pass_until(|g| !pending(g, |k| matches!(k, DecisionKind::Priority)));
    order_replacement(&mut d, first);
    d.pass_until(|g| g.stack_len() == 0);
    let h = named_on_battlefield(&d, "Primordial Hydra")[0];
    let p = d.game.chars(h).unwrap().power.unwrap() as u32;
    (d, h, p)
}

/// Primordial Hydra, Hardened Scales, Doubling Season rulings (C9).
/// CR: 122.6, 614.1c, 616.1e, 107.3, 701.10e, 613.4c
#[test]
fn hydra_scales_and_season_in_either_order() {
    assert_eq!(hydra("Hardened Scales").2, 6, "(2 + 1) x 2");
    let (mut d, h, p) = hydra("Doubling Season");
    assert_eq!(p, 5, "2 x 2 + 1");
    // Upkeep: double the counters (put 5 more), through both replacements again.
    d.pass_until(|g| g.turn_number() == 3 && !pending(g, |k| matches!(k, DecisionKind::Priority)));
    d.pass_until(|g| !pending(g, |k| matches!(k, DecisionKind::Priority)));
    order_replacement(&mut d, "Hardened Scales");
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(h).unwrap();
    assert_eq!(c.power, Some(5 + 12), "5 + (5 + 1) x 2");
    assert!(c.has("trample"), "ten or more counters");
}

/// Doubling Season (tokens).
/// CR: 111.1, 614.1
#[test]
fn doubling_season_doubles_tokens() {
    let mut d = scenario(
        Spec { battlefield: vec!["Zombie Infestation", "Doubling Season"], ..Spec::default() },
        Spec::default(),
    );
    let inf = d.find(P0, "Zombie Infestation", true);
    let hand = d.game.view(Audience::Omniscient).players[0].hand.iter().map(|o| o.id).take(2).collect::<Vec<_>>();
    d.activate(inf);
    d.pay(hand.into_iter().map(Response::Object).collect());
    d.pass_until(|g| g.stack_len() == 0);
    let zombies = named_on_battlefield(&d, "Zombie");
    assert_eq!(zombies.len(), 2);
    let c = d.game.chars(zombies[0]).unwrap();
    assert_eq!((c.power, c.colors), (Some(2), 1 << 2), "a 2/2 black Zombie");
}

/// Overrun, then a creature enters (C8); trample.
/// CR: 611.2c, 702.19b
#[test]
fn overrun_fixes_its_set_and_tramples_over() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear"], vec!["Forest"; 7]].concat(),
            hand: vec!["Overrun", "Runeclaw Bear"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let mine = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Overrun", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P0, "Runeclaw Bear", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let bears = named_on_battlefield(&d, "Runeclaw Bear");
    let late = *bears.iter().find(|&&b| b != mine && d.game.chars(b).unwrap().controller == P0).unwrap();
    assert_eq!(d.game.chars(mine).unwrap().power, Some(5));
    assert_eq!(d.game.chars(late).unwrap().power, Some(2), "not in the set fixed on resolution");
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: mine, defender: P1 }); // the only candidate: closes
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Blockers))));
    let theirs = d.find(P1, "Runeclaw Bear", true);
    d.answer(Response::Block { blocker: theirs, attacker: mine });
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseNumber { .. })));
    let DecisionKind::ChooseNumber { min, max, .. } = d.pending() else { unreachable!() };
    assert_eq!((min, max), (2, 5), "lethal damage to the blocker first");
    d.answer(Response::Number(2));
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P1), 17, "3 trampled over");
}
