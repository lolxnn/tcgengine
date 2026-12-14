//! K5 exit scenarios: combat in full (arch: engine.turn.attack, engine.turn.blocks). Whole-declaration validation with restrictions
//! and requirements; intrinsic keywords.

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

fn to_attackers(d: &mut Driver) {
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
}

fn to_blockers(d: &mut Driver) {
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Blockers))));
}

/// Lure; Benalish Veteran.
/// CR: 509.1c, 508.3a, 603.2
#[test]
fn lure_requires_every_able_blocker() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Runeclaw Bear", "Benalish Veteran", "Forest", "Forest", "Forest"],
            hand: vec!["Lure"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear", "Siege Mastodon", "Wall of Torches"], ..Spec::default() },
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    let veteran = d.find(P0, "Benalish Veteran", true);
    d.cast(P0, "Lure", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    d.answer(Response::Attack { attacker: veteran, defender: P1 });
    to_blockers(&mut d);
    for _ in 0..3 {
        let l = legal(&d);
        assert!(!l.contains(&Response::Done), "every creature able to block the Lure creature must");
        assert!(l.iter().all(|r| matches!(r, Response::Block { attacker, .. } if *attacker == bear)));
        d.answer(l[0].clone());
    }
    // 510.1c: the Bear divides its 2 damage among its three blockers.
    loop {
        d.pass_until(|g| {
            g.step() == Some(Step::EndOfCombat) || pending(g, |k| matches!(k, DecisionKind::ChooseNumber { .. }))
        });
        let DecisionKind::ChooseNumber { min, .. } = d.pending() else { break };
        d.answer(Response::Number(min));
    }
    assert_eq!(d.game.life(P1), 17, "the unblocked Veteran attacked as a 3/3");
}

/// Stormblood Berserker (menace, bloodthirst); Wall of Torches (defender).
/// CR: 702.111b, 509.1b, 702.3b, 702.54a
#[test]
fn menace_needs_two_blockers_and_defender_cant_attack() {
    let mut d = scenario(
        Spec { battlefield: vec!["Stormblood Berserker", "Wall of Torches"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Siege Mastodon"], ..Spec::default() },
    );
    let berserker = d.find(P0, "Stormblood Berserker", true);
    to_attackers(&mut d);
    let wall = d.find(P0, "Wall of Torches", true);
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Attack { attacker, .. } if *attacker == wall)));
    d.answer(Response::Attack { attacker: berserker, defender: P1 }); // the only candidate
    to_blockers(&mut d);
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.answer(Response::Block { blocker: bear, attacker: berserker });
    let l = legal(&d);
    assert!(!l.contains(&Response::Done), "one blocker isn't enough");
    let mastodon = d.find(P1, "Siege Mastodon", true);
    assert_eq!(l, vec![Response::Block { blocker: mastodon, attacker: berserker }]);
    // Bloodthirst: an opponent was dealt damage this turn.
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain", "Mountain", "Mountain", "Mountain"],
            hand: vec!["Shock", "Stormblood Berserker"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P0, "Stormblood Berserker", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let b = d.find(P0, "Stormblood Berserker", true);
    assert_eq!(d.game.chars(b).unwrap().power, Some(3));
}

/// Greater Basilisk + Overrun: trample with deathtouch.
/// CR: 702.2b, 702.2c, 702.19b, 704.5h
#[test]
fn trample_with_deathtouch_assigns_one_to_each_blocker() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Greater Basilisk"], vec!["Forest"; 5]].concat(),
            hand: vec!["Overrun"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    let basilisk = d.find(P0, "Greater Basilisk", true);
    d.cast(P0, "Overrun", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: basilisk, defender: P1 });
    to_blockers(&mut d);
    let mastodon = d.find(P1, "Siege Mastodon", true);
    d.answer(Response::Block { blocker: mastodon, attacker: basilisk });
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseNumber { .. })));
    let DecisionKind::ChooseNumber { min, max, .. } = d.pending() else { unreachable!() };
    assert_eq!((min, max), (1, 6), "1 is lethal damage from a deathtouch source");
    d.answer(Response::Number(1));
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P1), 15);
    assert!(!d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == mastodon), "destroyed by deathtouch");
}

/// Serra Angel (vigilance); Grave Titan (attack trigger, tokens).
/// CR: 702.20b, 508.1f, 508.3a
#[test]
fn vigilance_and_attack_triggers() {
    let mut d = scenario(Spec { battlefield: vec!["Serra Angel", "Grave Titan"], ..Spec::default() }, Spec::default());
    let angel = d.find(P0, "Serra Angel", true);
    let titan = d.find(P0, "Grave Titan", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: angel, defender: P1 });
    d.answer(Response::Attack { attacker: titan, defender: P1 });
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    let v = d.game.view(Audience::Omniscient);
    assert!(!v.battlefield.iter().find(|o| o.id == angel).unwrap().tapped, "vigilance");
    assert!(v.battlefield.iter().find(|o| o.id == titan).unwrap().tapped);
    assert_eq!(v.battlefield.iter().filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Zombie")).count(), 2);
    assert_eq!(d.game.life(P1), 10);
}
