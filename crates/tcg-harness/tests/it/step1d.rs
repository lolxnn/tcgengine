//! Master plan step 1d: forms that had an effect in some contexts and silently none in others
//! (`docs/reports/2026-12-01-step-1d-audit.md`). Each test is one audit item: made to work, or
//! refused at compile or load time with the rule.

use tcg_harness::{P0, Spec};
use tcg_kernel::*;

fn prelude() -> tcg_lang::Prelude {
    tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap()
}

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    tcg_lang::compile_source(src, &prelude()).unwrap()
}

fn named(d: &tcg_harness::Driver, name: &str) -> Option<ObjectId> {
    d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == name))
}

// ---- Item 9: `:total` sums the events' amounts --------------------------------------------------

/// "Whenever one or more tokens are created / mana is added …, … that much": `:total` is the sum of
/// the batch's amounts, the number of tokens or of mana, not the number of events.
/// CR: 603.2c, 111.1, 106.4
#[test]
fn total_sums_tokens_and_mana() {
    let src = r#"(card "Test Token Tally" (cost {0}) (types enchantment)
  (triggered (one-or-more (tokens-created you) :total n) (gain-life you n)))
(card "Test Mana Tally" (cost {0}) (types enchantment)
  (triggered (one-or-more (adds-mana you) :total n) (gain-life you n)))
(card "Test Swarm" (cost {0}) (types sorcery)
  (spell (create-tokens 3 (token "Bug" (types creature) (subtypes insect) (pt 1 1)))))
(card "Test Ritual" (cost {0}) (types instant) (spell (add-mana you {G}{G}{G})))"#;
    for (tally, spell) in [("Test Token Tally", "Test Swarm"), ("Test Mana Tally", "Test Ritual")] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec![tally], hand: vec![spell], ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, spell, &[], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        assert_eq!(d.game.life(P0), 23, "{tally}: the total of the batch");
    }
}

// ---- Item 10: "can't be destroyed" stops a destruction that can't be regenerated ----------------

/// `(forbid (destroyed …))`, "can't be destroyed", stops every destruction; only regeneration (a
/// replacement) ignores one that "can't be regenerated".
/// CR: 701.8a, 701.19c, 101.2
#[test]
fn forbid_destroyed_stops_a_no_regenerate_destruction() {
    let src = r#"(card "Test Sturdy" (cost {0}) (types creature) (pt 1 1)
  (static (forbid (destroyed _ (is this)))))
(card "Test Doom" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (destroy t :no-regenerate)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Sturdy"], hand: vec!["Test Doom"], ..Spec::default() },
        Spec::default(),
    );
    let sturdy = named(&d, "Test Sturdy").unwrap();
    d.cast(P0, "Test Doom", &[TargetChoice::Object(sturdy)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(named(&d, "Test Sturdy").is_some(), "it can't be destroyed");
}

// ---- Item 18: `grant-own` after an `opening-hand` field ---------------------------------------

/// An `opening-hand` action is one of the card's abilities: a `hidden` one written after it is
/// granted by its own index, not the one before it.
/// CR: 613.1f, 103.6
#[test]
fn grant_own_counts_an_opening_hand_action() {
    let src = r#"(card "Test Early" (cost {0}) (types creature) (pt 1 1)
  (opening-hand (delayed (step-begins precombat-main :of you) :once (add-mana you {G})))
  (hidden wings (keyword flying))
  (activated (cost {0}) (effect :end-of-turn (affect this (grant-own wings)))))"#;
    let c = &cards(src)[0];
    let text = format!("{:?}", c.abilities);
    let i: usize = text.split("GrantOwn(").nth(1).and_then(|s| s.split(')').next()).unwrap().parse().unwrap();
    assert!(matches!(c.abilities[i], tcg_ir::Ability::Hidden(_)), "GrantOwn({i}) names {:?}", c.abilities[i]);
}

// ---- Item 30: `counters-of-kind` looks back ------------------------------------------------------

/// A creature sacrificed as a cost is read as it last existed: its counters are still counted.
/// CR: 608.2h, 122.1
#[test]
fn counters_of_kind_reads_a_departed_object() {
    let src = r#"(card "Test Pet" (cost {0}) (types creature) (pt 1 1))
(card "Test Feed" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (put-counters t +1/+1 3)))
(card "Test Offering" (cost {0}) (types sorcery)
  (spell
    (additional-cost (cost (sacrifice c (permanents (and creature (controlled-by you))))))
    (gain-life you (counters-of-kind c 0))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Pet"], hand: vec!["Test Feed", "Test Offering"], ..Spec::default() },
        Spec::default(),
    );
    let pet = named(&d, "Test Pet").unwrap();
    d.cast(P0, "Test Feed", &[TargetChoice::Object(pet)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P0, "Test Offering", &[], vec![Response::Object(pet)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 23, "three +1/+1 counters, as it last existed");
}

// ---- Item 34: `excess-damage` is this damage's ---------------------------------------------------

/// "The excess damage dealt this way": damage with no excess is 0, not the excess of an earlier
/// damage event to the same permanent.
/// CR: 120.10, 120.6
#[test]
fn excess_damage_is_zero_when_this_damage_has_none() {
    let src = r#"(card "Test Wall" (cost {0}) (types creature) (pt 1 1) (keyword indestructible))
(card "Test Blast" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (damage this 3 t) (gain-life you (excess-damage t))))
(card "Test Ping" (cost {0}) (types instant)
  (spell (target t (permanents creature))
    (effect :end-of-turn (affect t (modify-pt 0 10)))
    (damage this 1 t)
    (gain-life you (excess-damage t))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Wall"], hand: vec!["Test Blast", "Test Ping"], ..Spec::default() },
        Spec::default(),
    );
    let wall = named(&d, "Test Wall").unwrap();
    d.cast(P0, "Test Blast", &[TargetChoice::Object(wall)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 22, "3 damage to a 1/1: 2 excess");
    d.cast(P0, "Test Ping", &[TargetChoice::Object(wall)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 22, "1 damage to a 1/11 with 3 damage: no excess");
}

// ---- Item 35: recorded information, looked back at -----------------------------------------------

/// A countered spell is read as it last existed on the stack: what it targeted, and that it was a
/// spell.
/// CR: 608.2h, 115.9b, 115.9c
#[test]
fn a_countered_spell_is_read_as_it_last_existed() {
    let src = r#"(card "Test Pet" (cost {0}) (types creature) (pt 1 1))
(card "Test Bolt" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (damage this 1 t)))
(card "Test Negate" (cost {0}) (types instant)
  (spell (target s (spells any)) (counter s)
    (if (was s (targets creature)) (gain-life you 1))
    (if (was s (targets-only creature)) (gain-life you 2))
    (if (was s spell) (gain-life you 4))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Pet"], hand: vec!["Test Bolt", "Test Negate"], ..Spec::default() },
        Spec::default(),
    );
    let pet = named(&d, "Test Pet").unwrap();
    d.cast(P0, "Test Bolt", &[TargetChoice::Object(pet)], vec![]);
    let bolt = d.game.view(Audience::Omniscient).stack[0].id;
    d.cast(P0, "Test Negate", &[TargetChoice::Object(bolt)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 27, "targets, targets-only and spell, as it last existed");
}

/// An Aura sacrificed as a cost is read as it last existed: what it was attached to.
/// CR: 608.2h, 301.5a
#[test]
fn attached_to_reads_a_departed_attachment() {
    let src = r#"(card "Test Pet" (cost {0}) (types creature) (pt 1 1))
(card "Test Charm" (cost {0}) (types enchantment) (subtypes aura) (enchant creature))
(card "Test Offering" (cost {0}) (types sorcery)
  (spell
    (additional-cost (cost (sacrifice c (permanents (and (subtype aura) (controlled-by you))))))
    (if (was c (attached-to (permanents creature))) (gain-life you 3))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Pet"], hand: vec!["Test Charm", "Test Offering"], ..Spec::default() },
        Spec::default(),
    );
    let pet = named(&d, "Test Pet").unwrap();
    d.cast(P0, "Test Charm", &[TargetChoice::Object(pet)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let charm = named(&d, "Test Charm").unwrap();
    d.cast(P0, "Test Offering", &[], vec![Response::Object(charm)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 23, "it was attached to a creature");
}
