//! The Commander variant (903; docs/plans/commander.md), phase by phase.

use tcg_harness::{Driver, P0, P1, Spec};
use tcg_kernel::*;

fn idle(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
}

fn pt(d: &Driver, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let c = d.game.chars(id).unwrap();
    (c.power, c.toughness)
}

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

/// C0: in the command zone only an emblem's abilities function, and another object's that say
/// so (eminence, `:zone command`). A creature card put there loses its static and triggered
/// abilities' effects; one written to function there keeps them.
/// CR: 114.4, 113.6, 408.1
#[test]
fn command_zone_abilities() {
    let src = r#"(card "Test Lord" (cost {G}) (types creature) (pt 2 2)
  (static (affect (permanents (and creature other (controlled-by you))) (modify-pt 1 1)))
  (triggered (enters x (and creature other (controlled-by you))) (gain-life you 1)))
(card "Test Eminence" (cost {G}) (types creature) (pt 2 2)
  (static :zone command (affect (permanents (and creature (controlled-by you))) (modify-pt 0 2))))
(card "To Command" (cost {G}) (types sorcery)
  (spell (target t (permanents creature)) (move t :to command)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Test Lord", "Test Eminence", "Runeclaw Bear", "Forest", "Forest", "Forest", "Forest"],
            hand: vec!["To Command", "To Command", "Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let lord = d.find(P0, "Test Lord", true);
    let eminence = d.find(P0, "Test Eminence", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    assert_eq!(pt(&d, bear), (Some(3), Some(3)), "the Lord on the battlefield");
    d.cast(P0, "To Command", &[TargetChoice::Object(lord)], vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, bear), (Some(2), Some(2)), "in the command zone, its static ability doesn't function");
    d.cast(P0, "Runeclaw Bear", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 20, "nor its triggered ability");
    d.cast(P0, "To Command", &[TargetChoice::Object(eminence)], vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, bear), (Some(2), Some(4)), "an ability that functions from the command zone does");
    assert_eq!(d.game.view(Audience::Omniscient).command.len(), 2);
    let _ = P1;
}
