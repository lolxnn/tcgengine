//! Phase M1 of the K9 plan: constructs built to measure what a construct costs; each test is the
//! construct's conformance check.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

#[allow(dead_code)]
fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn idle(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
}

fn pt(d: &Driver, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let c = d.game.chars(id).unwrap();
    (c.power, c.toughness)
}

/// Prowess: a noncreature spell you cast gives +1/+1 until end of turn; a creature spell, or an
/// opponent's spell, doesn't.
/// CR: 702.108a
#[test]
fn prowess() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Stormchaser Mage", "Forest", "Forest", "Mountain", "Mountain"],
            hand: vec!["Shock", "Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let mage = d.find(P0, "Stormchaser Mage", true);
    assert_eq!(pt(&d, mage), (Some(1), Some(3)));
    d.cast(P0, "Runeclaw Bear", &[], vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, mage), (Some(1), Some(3)), "a creature spell doesn't trigger prowess");
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, mage), (Some(2), Some(4)), "a noncreature spell does");
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(pt(&d, mage), (Some(1), Some(3)), "until end of turn");
}
