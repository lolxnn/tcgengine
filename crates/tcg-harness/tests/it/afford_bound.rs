//! What `legal()` offers against what can be paid (arch: engine.mana.afford): `Unpayable` must be proven.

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
  (static (replace (enters _ (is this)) (modify (with-counters charge 3))))
  (activated (cost (tap) (sacrifice s (permanents (is this)))) (add-mana you {C} :times (counters s charge))))
(card "Test Three" (cost {3}) (types artifact))"#;
    let mut d =
        scenario_with(cards(src), Spec { hand: vec!["Test Shrine", "Test Three"], ..Spec::default() }, Spec::default());
    d.cast(P0, "Test Shrine", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(offered(&d, "Test Three"), "the Shrine makes {{C}}{{C}}{{C}}");
}

/// One source the exact count can't settle (Urza's Mine: an `if`) left every spell "unknown", and
/// unknown is offered: a {U} spell with no blue source, started by the computer and abandoned every
/// turn. An upper bound settles it: every color any of a source's abilities could add, at its most.
/// A Thriving land's `if` on its chosen color is read as it is now (no color chosen: only {B}).
/// CR: 601.2g, 106.4
#[test]
fn an_unusual_source_doesnt_make_every_spell_possible() {
    for lands in [vec!["Urza's Mine", "Swamp"], vec!["Thriving Moor", "Swamp"]] {
        let d = scenario_with(
            Vec::new(),
            Spec { battlefield: lands.clone(), hand: vec!["Mizzium Skin"], ..Spec::default() },
            Spec::default(),
        );
        assert!(!offered(&d, "Mizzium Skin"), "{{U}} with {lands:?}");
    }
    let d = scenario_with(
        Vec::new(),
        Spec { battlefield: vec!["Urza's Mine", "Island"], hand: vec!["Mizzium Skin"], ..Spec::default() },
        Spec::default(),
    );
    assert!(offered(&d, "Mizzium Skin"));
}

/// Nykthos, Shrine to Nyx chooses a color, then adds the devotion to it: the choice changes nothing,
/// so the amounts read as they are now. Read as any amount, every spell was "unknown" with Nykthos
/// out, and unknown is offered (85 offers in the auto-pay audit that no payment covered). With
/// devotion to white 3, two Plains pay its {2} for {W}{W}{W}: {3} is offered, {4} isn't (a Plains
/// and its {C} make one each); with no devotion, its {2} can't make anything, and {3} isn't offered.
/// CR: 601.2g, 700.5, 106.4
#[test]
fn nykthos_makes_its_devotion_not_any_amount() {
    let src = r#"
(card "Test Devotee" (cost {W}{W}{W}) (types enchantment))
(card "Test Red Devotee" (cost {R}{R}) (types enchantment))
(card "Test Three" (cost {3}) (types artifact))
(card "Test Four" (cost {4}) (types artifact))
(card "Test Blue" (cost {U}) (types artifact))"#;
    let at = |battlefield: Vec<&'static str>| {
        scenario_with(
            cards(src),
            Spec { battlefield, hand: vec!["Test Three", "Test Four", "Test Blue"], ..Spec::default() },
            Spec::default(),
        )
    };
    let d = at(vec!["Nykthos, Shrine to Nyx", "Plains"]);
    assert!(!offered(&d, "Test Three"), "a Plains and Nykthos' {{C}}: two mana");
    let d = at(vec!["Nykthos, Shrine to Nyx", "Plains", "Plains", "Test Devotee"]);
    assert!(offered(&d, "Test Three"), "{{W}}{{W}}{{W}} from Nykthos, its {{2}} from the Plains");
    assert!(!offered(&d, "Test Four"));
    // One color is chosen: its five branches make the most of one, not the sum, and a color with no
    // devotion isn't made (the review, 2026-11-29: {4} and a {U} spell were offered).
    let d = at(vec!["Nykthos, Shrine to Nyx", "Plains", "Plains", "Test Devotee", "Test Red Devotee"]);
    assert!(offered(&d, "Test Three") && !offered(&d, "Test Four"), "{{W}}{{W}}{{W}} or {{R}}{{R}}: three at most");
    assert!(!offered(&d, "Test Blue"), "no devotion to blue: no {{U}}");
}

/// A trigger on tapping that adds no mana and untaps nothing changes no supply: City of Brass's
/// "deals 1 damage to you" (either side of the table) made every source usable again and again in the
/// bound, and a {1}{B} spell was offered with one Golgari Guildgate (the auto-pay audit, 120 games:
/// 156 such offers).
/// CR: 601.2g, 106.4
#[test]
fn a_tap_trigger_that_makes_no_mana_doesnt_make_every_spell_possible() {
    let src = r#"
(card "Test Two" (cost {1}{B}) (types artifact))
(card "Test One" (cost {B}) (types artifact))"#;
    let d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Golgari Guildgate"], hand: vec!["Test Two", "Test One"], ..Spec::default() },
        Spec { battlefield: vec!["City of Brass"], ..Spec::default() },
    );
    assert!(!offered(&d, "Test Two"), "one land, two mana");
    assert!(offered(&d, "Test One"));
}

/// Exotic Orchard against lands that make no color makes no mana (106.7): the bound counted it as a
/// unit anyway, which paid a generic cost (a Thriving land beside it made the count Unknown).
/// CR: 106.7
#[test]
fn a_source_with_no_type_to_make_counts_for_nothing() {
    let src = r#"(card "Test Two" (cost {2}) (types artifact))"#;
    let at = |theirs: Vec<&'static str>| {
        scenario_with(
            cards(src),
            Spec { battlefield: vec!["Exotic Orchard", "Thriving Moor"], hand: vec!["Test Two"], ..Spec::default() },
            Spec { battlefield: theirs, ..Spec::default() },
        )
    };
    assert!(!offered(&at(vec!["Wastes"]), "Test Two"), "the Moor's {{B}} alone");
    assert!(offered(&at(vec!["Island"]), "Test Two"), "{{B}} and the Orchard's {{U}}");
}

/// A filter's own cost is paid before it makes its mana, from mana made before it: Desolate Mire's
/// {W}{B} can't pay its own {1}. Eldrazi Temple's {C}{C} (only for Eldrazi) and its {C} are one tap.
/// CR: 601.2g, 601.2h, 605.3b, 106.6
#[test]
fn a_filter_doesnt_pay_its_own_cost() {
    let src = r#"
(card "Test Red" (cost {1}{R}) (types artifact))
(card "Test White" (cost {2}{W}) (types artifact))"#;
    let hand = vec!["Test Red", "Test White"];
    let at = |lands: Vec<&'static str>| {
        scenario_with(cards(src), Spec { battlefield: lands, hand: hand.clone(), ..Spec::default() }, Spec::default())
    };
    // The Mountain's {R} and nothing for the {1}: the Mire needs a mana first.
    assert!(!offered(&at(vec!["Mountain", "Desolate Mire"]), "Test Red"));
    // The Swamp pays the Mire's {1}: {R}, {W}{B}.
    assert!(offered(&at(vec!["Mountain", "Swamp", "Desolate Mire"]), "Test Red"));
    // The Temple's {C} pays the Mire's {1}: {W}{B}, two mana for {2}{W}.
    assert!(!offered(&at(vec!["Eldrazi Temple", "Desolate Mire"]), "Test White"));
    assert!(offered(&at(vec!["Eldrazi Temple", "Desolate Mire", "Plains"]), "Test White"));
}
