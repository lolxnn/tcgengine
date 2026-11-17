//! K4 exit scenarios, part 3e: flashback, phasing, copies of spells, ending the turn, controlling
//! a player, Risky Move. Expected results are the stress catalog's traces, confirmed by rulings.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

#[allow(dead_code)]
fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn graveyard_card(d: &Driver, p: PlayerId, name: &str) -> Option<ObjectId> {
    d.game.view(Audience::Omniscient).players[p.0 as usize]
        .graveyard
        .iter()
        .find(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == name))
        .map(|o| o.id)
}

fn can_cast(d: &Driver, card: ObjectId) -> bool {
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    legal.contains(&Response::Cast(card))
}

/// Think Twice; Yixlid Jailer and Thalia rulings (C5, C28).
/// CR: 702.34a, 601.2f, 113.6, 613.1f
#[test]
fn think_twice_flashback() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island", "Island", "Island"], graveyard: vec!["Think Twice"], ..Spec::default() },
        Spec::default(),
    );
    let tt = graveyard_card(&d, P0, "Think Twice").unwrap();
    assert!(can_cast(&d, tt));
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    d.answer(Response::Cast(tt));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), hand + 1);
    assert!(graveyard_card(&d, P0, "Think Twice").is_none(), "exiled, not back in the graveyard");
    // Yixlid Jailer: cards in graveyards have no flashback.
    let d = scenario(
        Spec { battlefield: vec!["Island", "Island", "Island"], graveyard: vec!["Think Twice"], ..Spec::default() },
        Spec { battlefield: vec!["Yixlid Jailer"], ..Spec::default() },
    );
    assert!(!can_cast(&d, graveyard_card(&d, P0, "Think Twice").unwrap()));
    // Thalia: {2}{U} + {1}.
    let d = scenario(
        Spec { battlefield: vec!["Island", "Island", "Island"], graveyard: vec!["Think Twice"], ..Spec::default() },
        Spec { battlefield: vec!["Thalia, Guardian of Thraben"], ..Spec::default() },
    );
    assert!(!can_cast(&d, graveyard_card(&d, P0, "Think Twice").unwrap()), "three lands aren't enough");
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island", "Island", "Island", "Island"],
            graveyard: vec!["Think Twice"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Thalia, Guardian of Thraben"], ..Spec::default() },
    );
    let tt = graveyard_card(&d, P0, "Think Twice").unwrap();
    d.answer(Response::Cast(tt));
    d.pay(vec![]);
    assert!(d.game.view(Audience::Omniscient).battlefield.iter().filter(|o| o.controller == P0).all(|o| o.tapped));
}

/// Teferi's Protection rulings (C18).
/// CR: 702.26b, 702.16j, 702.16e, 119.10, 502.1
#[test]
fn teferis_protection_until_your_next_turn() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Plains", "Plains", "Plains", "Runeclaw Bear"],
            hand: vec!["Teferi's Protection"],
            ..Spec::default()
        },
        // Library of Leng: P1 keeps the Shock through cleanup.
        Spec {
            battlefield: vec!["Runeclaw Bear", "Mountain", "Library of Leng"],
            hand: vec!["Shock"],
            ..Spec::default()
        },
    );
    d.cast(P0, "Teferi's Protection", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(d.game.view(Audience::Omniscient).battlefield.iter().all(|o| o.controller == P1), "phased out");
    // P1's turn: P0 can't be targeted; the attack's damage is prevented.
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(Step::PrecombatMain));
    let shock = d.find(P1, "Shock", false);
    d.answer(Response::Cast(shock));
    let DecisionKind::ChooseTarget { among, .. } = d.pending() else { panic!("{:?}", d.pending()) };
    assert!(!among.contains(&TargetChoice::Player(P0)));
    d.answer(Response::Cancel);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.answer(Response::Attack { attacker: bear, defender: P0 });
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P0), 20);
    // P0's next turn: everything phases in; the protection ends.
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    assert_eq!(d.game.view(Audience::Omniscient).battlefield.iter().filter(|o| o.controller == P0).count(), 4);
    d.answer(Response::Pass);
    let shock = d.find(P1, "Shock", false);
    d.answer(Response::Cast(shock));
    let DecisionKind::ChooseTarget { among, .. } = d.pending() else { panic!("{:?}", d.pending()) };
    assert!(among.contains(&TargetChoice::Player(P0)));
}
