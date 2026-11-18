//! Granting abilities (docs/opinions/granting-abilities.md): instances with arguments and
//! provenance, inline quoted abilities closed over what they capture, keywords with
//! arguments, casting permissions and alternative costs.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn equip(d: &mut Driver, equipment: ObjectId, to: ObjectId) {
    d.activate(equipment);
    d.answer(Response::Target(TargetChoice::Object(to)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
}

/// Two Blazing Torches on one creature: two instances of the same granted ability, each
/// closed over its own Torch (the captured referent), told apart by `nth`.
/// CR: 113.10, 613.1f
#[test]
fn captured_referent_per_instance() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear", "Blazing Torch", "Blazing Torch"], vec!["Plains"; 2]].concat(),
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    let torches: Vec<ObjectId> = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Blazing Torch"))
        .map(|o| o.id)
        .collect();
    for &t in &torches {
        let act = legal(&d)
            .into_iter()
            .find(|r| matches!(r, Response::Activate { source, .. } if *source == t))
            .expect("equip");
        d.answer(act);
        d.answer(Response::Target(TargetChoice::Object(bear)));
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
    }
    let granted: Vec<Response> =
        legal(&d).into_iter().filter(|r| matches!(r, Response::Activate { source, .. } if *source == bear)).collect();
    assert_eq!(granted.len(), 2, "one instance per Torch: {granted:?}");
    // The second instance sacrifices the Torch that granted it.
    let second = granted.iter().find(|r| matches!(r, Response::Activate { nth: 1, .. })).expect("nth 1").clone();
    d.answer(second);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    // Its cost can only sacrifice its own Torch (the second one attached).
    let mut offered = None;
    for _ in 0..10 {
        match d.pending() {
            DecisionKind::ChooseObject { from, .. } => {
                offered = Some(from.clone());
                d.answer(Response::Object(from[0]));
            }
            DecisionKind::Pay { .. } => {
                let part = legal(&d).into_iter().find(|r| matches!(r, Response::PayPart(_))).expect("a part");
                d.answer(part);
            }
            DecisionKind::ManaAbilities => d.answer(Response::Done),
            _ => break,
        }
    }
    assert_eq!(offered, Some(vec![torches[1]]), "only the Torch that granted this instance");
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[1].life, 18);
    let left: Vec<ObjectId> = torches.iter().copied().filter(|t| v.battlefield.iter().any(|o| o.id == *t)).collect();
    assert_eq!(left, vec![torches[0]], "the second Torch was sacrificed, the first stays");
    let _ = equip;
}
