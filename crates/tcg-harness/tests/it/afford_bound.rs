//! What `legal()` offers against what can be paid (v0.5 §5.8.3): `Unpayable` must be proven.

use tcg_harness::{Driver, P0, Spec, scenario_with};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

fn offered(d: &Driver, name: &str) -> bool {
    let mut l = Vec::new();
    d.game.legal(&mut l);
    let hand = &d.game.view(Audience::Omniscient).players[P0.0 as usize].hand;
    hand.iter().any(|o| {
        o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == name) && l.contains(&Response::Cast(o.id))
    })
}

/// Mana that can't be spent on the spell can pay for a filter whose mana can (Heartwood Crafter's
/// {C} isn't spent on spells from a hand; a "{1}, {T}: Add" ability takes it).
/// CR: 106.6, 601.2g
#[test]
fn restricted_mana_pays_for_a_filter() {
    let src = r#"
(card "Test Crafter" (types land)
  (activated (cost (tap)) (add-mana you {C} :only (not (and spell (cast-from hand) (owned-by you))))))
(card "Test Filter" (types land) (activated (cost {1} (tap)) (add-mana you {G})))
(card "Test One" (cost {G}) (types artifact))"#;
    let d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Crafter", "Test Filter"], hand: vec!["Test One"], ..Spec::default() },
        Spec::default(),
    );
    assert!(offered(&d, "Test One"), "the Crafter's mana pays the filter's {{1}}");
    let d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Crafter"], hand: vec!["Test One"], ..Spec::default() },
        Spec::default(),
    );
    assert!(!offered(&d, "Test One"), "and no more than that");
}

/// Lands whose mana isn't of one color at a time: a spell of a color none of them makes isn't
/// offered, one they can pay for is (a watch mode report, 2026-11-24: Castle Sengir).
/// CR: 601.2g, 734.1
#[test]
fn a_color_no_source_makes_isnt_offered() {
    let src = r#"
(card "Test White" (cost {1}{W}) (types artifact))
(card "Test Blue" (cost {U}) (types artifact))
(card "Test Gruul" (cost {R}{G}) (types artifact))
(card "Test Green" (cost {G}) (types artifact))"#;
    let hand = vec!["Test White", "Test Blue", "Test Gruul", "Test Green"];
    let d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Castle Sengir", "Swamp", "Swamp"], hand: hand.clone(), ..Spec::default() },
        Spec::default(),
    );
    assert!(offered(&d, "Test Blue"), "{{2}}, {{T}}: Add {{U}} or {{R}}");
    assert!(!offered(&d, "Test White") && !offered(&d, "Test Green"));
    let d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Mossfire Valley", "Swamp"], hand: hand.clone(), ..Spec::default() },
        Spec::default(),
    );
    assert!(offered(&d, "Test Gruul") && offered(&d, "Test Green"), "{{1}}, {{T}}: Add {{R}}{{G}}");
    assert!(!offered(&d, "Test White") && !offered(&d, "Test Blue"));
}

/// "{T}, Sacrifice this artifact: Add {C} for each charge counter on it": the amount reads what the
/// cost sacrifices; such mana counts as possible (Shrine of Boundless Growth).
/// CR: 601.2g, 608.2h
#[test]
fn mana_for_what_the_cost_sacrifices_counts() {
    let src = r#"
(card "Test Shrine" (cost {0}) (types artifact)
  (static (replace (enters h (is this)) (modify (with-counters charge 3))))
  (activated (cost (tap) (sacrifice s (permanents (is this)))) (add-mana you {C} :times (counters s charge))))
(card "Test Three" (cost {3}) (types artifact))"#;
    let mut d =
        scenario_with(cards(src), Spec { hand: vec!["Test Shrine", "Test Three"], ..Spec::default() }, Spec::default());
    d.cast(P0, "Test Shrine", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(offered(&d, "Test Three"), "the Shrine makes {{C}}{{C}}{{C}}");
}
