//! K4 exit scenarios, part 3b: Auras and triggered mana abilities. Expected results are the
//! stress catalog's traces, confirmed by rulings.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn controller_of(d: &Driver, name: &str) -> Option<PlayerId> {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield
        .iter()
        .find(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == name))
        .map(|o| o.controller)
}

fn in_hand(d: &Driver, p: PlayerId, name: &str) -> bool {
    d.game.view(Audience::Omniscient).players[p.0 as usize]
        .hand
        .iter()
        .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == name))
}

/// Mind Control (C6).
/// CR: 303.4a, 303.4f, 613.1b
#[test]
fn mind_control_takes_the_enchanted_creature() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island"; 5], hand: vec!["Mind Control"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.cast(P0, "Mind Control", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(controller_of(&d, "Runeclaw Bear"), Some(P0));
}

/// Angelic Destiny rulings (C12).
/// CR: 400.7f, 704.5m, 603.10a
#[test]
fn angelic_destiny_returns_to_hand() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear"], vec!["Plains"; 8]].concat(),
            hand: vec!["Angelic Destiny", "Wrath of God"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Angelic Destiny", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(bear).unwrap();
    assert_eq!((c.power, c.toughness), (Some(6), Some(6)));
    assert!(c.has("flying") && c.has("first-strike") && c.subtypes.contains(&"angel".to_string()));
    d.cast(P0, "Wrath of God", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(in_hand(&d, P0, "Angelic Destiny"), "the new object in the graveyard went to hand");
}

/// Mana Reflection, Overgrowth rulings (C19).
/// CR: 106.12, 605.1b, 605.4a, 614.1
#[test]
fn mana_reflection_and_overgrowth_during_a_cast() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Forest", "Forest", "Forest", "Mana Reflection"],
            hand: vec!["Overgrowth", "Cudgel Troll"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let forests: Vec<ObjectId> = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == "Forest"))
        .map(|o| o.id)
        .collect();
    // Two Forests pay {2}{G} (each produces GG); one G floats.
    d.cast(P0, "Overgrowth", &[TargetChoice::Object(forests[2])], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.pool(P0).iter().sum::<u32>(), 1);
    // Casting Cudgel Troll ({2}{G}{G}): the enchanted Forest makes GG (reflected) and Overgrowth
    // adds GG (a triggered mana ability, not reflected): 1 + 4 = 5, one left.
    d.cast(P0, "Cudgel Troll", &[], vec![]);
    assert_eq!(d.game.stack_len(), 1, "cast");
    assert_eq!(d.game.pool(P0).iter().sum::<u32>(), 1);
}
