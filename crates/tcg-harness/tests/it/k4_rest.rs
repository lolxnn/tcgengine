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

/// A source that phased out before its ability resolves is read as it last existed: Spikeshot
/// Elder, 2/2 under Glorious Anthem, phases out in response and still deals 2 (XMage's
/// PhasingLastKnownInformationTest).
/// CR: 702.26b, 608.2h
#[test]
fn a_phased_out_source_is_read_as_it_last_existed() {
    let mut d = scenario(
        Spec {
            // Mountains first: the driver taps lands in order.
            battlefield: [vec!["Mountain"; 3], vec!["Island"; 2], vec!["Spikeshot Elder", "Glorious Anthem"]].concat(),
            hand: vec!["Reality Ripple"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let elder = d.find(P0, "Spikeshot Elder", true);
    d.activate(elder);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pay(vec![]);
    d.cast(P0, "Reality Ripple", &[TargetChoice::Object(elder)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(d.game.view(Audience::Omniscient).battlefield.iter().all(|o| o.id != elder), "phased out");
    assert_eq!(d.game.life(P1), 18);
}

/// Teferi's Protection rulings (C18).
/// CR: 702.26b, 702.16j, 702.16e, 119.7, 119.8, 502.1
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

/// Reverberate + Fling rulings (C30).
/// CR: 707.10, 707.10c, 601.2h
#[test]
fn reverberate_copies_fling_with_its_sacrifice() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain", "Mountain", "Mountain", "Mountain", "Siege Mastodon"],
            hand: vec!["Fling", "Reverberate"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let mastodon = d.find(P0, "Siege Mastodon", true);
    d.cast(P0, "Fling", &[TargetChoice::Player(P1)], vec![Response::Object(mastodon)]);
    let fling = d.game.stack_top().unwrap();
    d.cast(P0, "Reverberate", &[TargetChoice::Object(fling)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Player(P1))); // keep the target
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P1), 14, "3 + 3: the copy knows what was sacrificed");
}

/// Redirect.
/// CR: 115.7
#[test]
fn redirect_changes_the_target() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island", "Island", "Runeclaw Bear"], hand: vec!["Redirect"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.answer(Response::Pass);
    d.cast(P1, "Shock", &[TargetChoice::Object(bear)], vec![]);
    let shock = d.game.stack_top().unwrap();
    d.answer(Response::Pass);
    d.cast(P0, "Redirect", &[TargetChoice::Object(shock)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P1), 18);
    assert!(d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == bear));
}

/// Sundial of the Infinite, Time Stop rulings (C37).
/// CR: 725.1, 725.2
#[test]
fn ending_the_turn() {
    // Sundial in response to a Shock: the Shock is exiled, the turn ends.
    let mut d = scenario(
        Spec { battlefield: vec!["Sundial of the Infinite", "Plains"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    d.answer(Response::Pass);
    d.cast(P1, "Shock", &[TargetChoice::Player(P0)], vec![]);
    d.answer(Response::Pass);
    let sundial = d.find(P0, "Sundial of the Infinite", true);
    d.activate(sundial);
    d.pay(vec![]);
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(d.game.life(P0), 20);
    assert!(graveyard_card(&d, P1, "Shock").is_none(), "exiled from the stack");
    // Time Stop exiles itself too.
    let mut d =
        scenario(Spec::default(), Spec { battlefield: vec!["Island"; 6], hand: vec!["Time Stop"], ..Spec::default() });
    d.answer(Response::Pass);
    d.cast(P1, "Time Stop", &[], vec![]);
    d.pass_until(|g| g.turn_number() == 2);
    assert!(graveyard_card(&d, P1, "Time Stop").is_none());
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.turn, 2);
}

/// Mindslaver rulings (C38).
/// CR: 724.1, 724.1a, 724.2
#[test]
fn mindslaver_controls_the_next_turn() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mindslaver", "Plains", "Plains", "Plains", "Plains"], ..Spec::default() },
        Spec::default(),
    );
    let ms = d.find(P0, "Mindslaver", true);
    d.activate(ms);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pay(vec![Response::Object(ms)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(d.game.view(Audience::Omniscient).battlefield.iter().all(|o| o.id != ms), "sacrificed");
    // P0's turn 1: P0 decides for P0.
    assert_eq!(d.game.pending().unwrap().decider, P0);
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(Step::PrecombatMain));
    let p = d.game.pending().unwrap();
    assert_eq!((p.decider, p.for_player), (P0, P1), "P0 makes P1's decisions");
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    d.answer(Response::Pass);
    let p = d.game.pending().unwrap();
    assert_eq!((p.decider, p.for_player), (P1, P1), "only for that one turn");
}

/// Risky Move rulings (C6).
/// CR: 613.1b, 603.2, 705, 611.2a
#[test]
fn risky_move_changes_hands_and_flips() {
    let mut d = scenario(
        Spec { battlefield: vec!["Risky Move", "Runeclaw Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    // P1's upkeep: P1 gains control of Risky Move; that triggers its second ability for P1.
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(Step::Draw));
    let rm = d.find(P1, "Risky Move", true);
    assert_eq!(d.game.chars(rm).unwrap().controller, P1);
    let flips: Vec<(PlayerId, bool)> = d
        .game
        .log()
        .iter()
        .filter_map(|e| match e.env.event {
            Event::CoinFlip { player, won: Some(w) } => Some((player, w)),
            _ => None,
        })
        .collect();
    assert_eq!(flips.len(), 1);
    assert_eq!(flips[0].0, P1);
    let mastodon_owner_keeps = flips[0].1;
    let v = d.game.view(Audience::Omniscient);
    let m = v.battlefield.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Siege Mastodon")).unwrap();
    assert_eq!(m.controller, if mastodon_owner_keeps { P1 } else { P0 });
}
