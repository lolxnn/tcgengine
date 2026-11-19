//! New Phyrexia: Phyrexian mana.

use tcg_harness::{P0, P1, Spec, scenario};
use tcg_kernel::*;

fn probe(lands: Vec<&'static str>) -> tcg_harness::Driver {
    scenario(Spec { battlefield: lands, hand: vec!["Gitaxian Probe"], ..Spec::default() }, Spec::default())
}

/// A Phyrexian symbol can be paid with 2 life: Gitaxian Probe ({U/P}) is castable with no mana.
/// CR: 107.4f, 119.4, 601.2h
#[test]
fn phyrexian_mana_paid_with_life() {
    let mut d = probe(vec![]);
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    d.cast(P0, "Gitaxian Probe", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 18, "2 life for {{U/P}}");
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), hand, "−1 cast, +1 drawn");
}

/// The same symbol paid with mana of its color: no life is paid.
/// CR: 107.4f, 601.2h
#[test]
fn phyrexian_mana_paid_with_mana() {
    let mut d = probe(vec!["Island"]);
    let island = d.find(P0, "Island", true);
    let probe = d.find(P0, "Gitaxian Probe", false);
    d.answer(Response::Cast(probe));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    if matches!(d.pending(), DecisionKind::ManaAbilities) {
        d.tap_for_mana(island, 1);
    }
    if matches!(d.pending(), DecisionKind::ManaAbilities) {
        d.answer(Response::Done);
    }
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(legal.contains(&Response::Spend(1)), "blue pays it: {legal:?}");
    assert!(legal.iter().any(|r| matches!(r, Response::PayPart(_))), "or 2 life: {legal:?}");
    d.answer(Response::Spend(1));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 20, "paid with mana");
}

/// A Phyrexian symbol counts toward mana value and color.
/// CR: 107.4f, 202.2, 202.3
#[test]
fn phyrexian_symbols_count_for_mana_value_and_color() {
    let d = probe(vec![]);
    let probe = d.find(P0, "Gitaxian Probe", false);
    let c = d.game.chars(probe).expect("in hand");
    assert_eq!(c.mana_value, 1);
    assert_eq!(c.colors, 1 << 1, "blue");
}

/// "You may reveal this card from your opening hand. If you do, at the beginning of the first
/// upkeep, create a 1/1 red Phyrexian Goblin": offered after the mulligans; the delayed trigger
/// fires at the first upkeep.
/// CR: 103.6, 103.6b, 603.7
#[test]
fn a_card_revealed_from_the_opening_hand() {
    let mut d =
        tcg_harness::scenario_start(Spec { hand: vec!["Chancellor of the Forge"], ..Spec::default() }, Spec::default());
    d.pass_until(|g| {
        g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::YesNo { reason: Reason::OpeningHand(_) }))
    });
    d.answer(Response::Bool(true));
    d.pass_until(|g| {
        g.step() == Some(Step::PrecombatMain) && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
    });
    let goblins = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Phyrexian Goblin"))
        .count();
    assert_eq!(goblins, 1, "one Goblin at the first upkeep");
}

/// Melira: you can't get poison counters, your creatures can't have -1/-1 counters put on them.
/// CR: 122.1
#[test]
fn melira_stops_poison_and_minus_counters() {
    let mut d = tcg_harness::scenario(
        Spec { battlefield: vec!["Melira, Sylvok Outcast", "Phyrexian Vatmother", "Runeclaw Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Swamp"], hand: vec!["Virulent Wound"], ..Spec::default() },
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    // P0's upkeep has passed: the Vatmother's poison counter wasn't given.
    let poison = |d: &tcg_harness::Driver| {
        d.game.view(Audience::Omniscient).players[0].counters.iter().find(|(k, _)| k == "poison").map_or(0, |c| c.1)
    };
    assert_eq!(poison(&d), 0, "no poison counter at the upkeep");
    d.pass_until(|g| {
        g.active_player() == P1
            && g.step() == Some(Step::PrecombatMain)
            && g.stack_len() == 0
            && g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority))
    });
    d.cast(P1, "Virulent Wound", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let o = v.battlefield.iter().find(|o| o.id == bear).expect("the Bear");
    assert!(o.counters.is_empty(), "{:?}", o.counters);
}

/// "Choose one or both": both modes chosen, each with its own target; both happen, in order.
/// CR: 700.2, 700.2d, 601.2c
#[test]
fn choose_one_or_both_modes() {
    let mut d = tcg_harness::scenario(
        Spec {
            battlefield: vec!["Plains"; 3],
            hand: vec!["Remember the Fallen"],
            graveyard: vec!["Runeclaw Bear", "Darksteel Relic"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let spell = d.find(P0, "Remember the Fallen", false);
    d.answer(Response::Cast(spell));
    d.answer(Response::Number(3)); // both modes
    let gy = d.game.view(Audience::Omniscient).players[0].graveyard.clone();
    let named =
        |n: &str| gy.iter().find(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == n)).unwrap().id;
    let (bear, relic) = (named("Runeclaw Bear"), named("Darksteel Relic"));
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.answer(Response::Target(TargetChoice::Object(relic)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let in_hand = |n: &str| {
        v.players[0].hand.iter().any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == n))
    };
    assert!(in_hand("Runeclaw Bear") && in_hand("Darksteel Relic"), "both returned");
}

fn castable(d: &tcg_harness::Driver, card: ObjectId) -> bool {
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    legal.contains(&Response::Cast(card))
}

/// A spell isn't offered when no source can make a color it needs: with Urborg, Seachrome
/// Coast taps for {B}, {W} or {U}; nothing makes {R}, so Crimson Mage ({1}{R}) can't be cast.
/// CR: 601.2, 601.2g, 305.6
#[test]
fn not_castable_without_a_source_of_its_color() {
    let d = scenario(
        Spec {
            battlefield: vec!["Seachrome Coast", "Urborg, Tomb of Yawgmoth"],
            hand: vec!["Crimson Mage"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let mage = d.find(P0, "Crimson Mage", false);
    assert!(!castable(&d, mage), "no source makes {{R}}");
}

/// A land with two mana abilities (Plains made a Swamp by Urborg) taps once, for one of their
/// colors: exact, not a guess. With a source of {R}, Crimson Mage is castable; without, it isn't.
/// CR: 305.6, 106.12, 601.2g
#[test]
fn a_land_with_two_mana_abilities_is_one_exact_source() {
    for (bf, ok) in [
        (vec!["Plains", "Urborg, Tomb of Yawgmoth"], false),
        (vec!["Seachrome Coast", "Urborg, Tomb of Yawgmoth"], false),
        (vec!["Mountain", "Urborg, Tomb of Yawgmoth"], true),
        (vec!["Plains", "Mountain"], true),
    ] {
        let d =
            scenario(Spec { battlefield: bf.clone(), hand: vec!["Crimson Mage"], ..Spec::default() }, Spec::default());
        let mage = d.find(P0, "Crimson Mage", false);
        assert_eq!(castable(&d, mage), ok, "{bf:?}");
    }
}

/// An Aura spell targets what it will enchant: with nothing to enchant it can't be cast.
/// CR: 303.4a, 601.2c
#[test]
fn an_aura_needs_something_to_enchant() {
    for (bf, ok) in [(vec!["Forest"], false), (vec!["Forest", "Darksteel Relic"], true)] {
        let d = scenario(
            Spec { battlefield: bf.clone(), hand: vec!["Viridian Harvest"], ..Spec::default() },
            Spec::default(),
        );
        let h = d.find(P0, "Viridian Harvest", false);
        assert_eq!(castable(&d, h), ok, "{bf:?}");
    }
}

/// "4 damage divided as you choose among any number of targets": each target receives at least
/// one (601.2d), so at most four targets; with more creatures around, the fifth isn't offered.
/// CR: 601.2c, 601.2d
#[test]
fn a_division_has_at_most_as_many_targets_as_its_amount() {
    let mut d = scenario(
        Spec {
            battlefield: vec![
                "Mountain",
                "Mountain",
                "Mountain",
                "Mountain",
                "Mountain",
                "Mountain",
                "Darksteel Relic",
            ],
            hand: vec!["Kuldotha Flamefiend"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"; 5], ..Spec::default() },
    );
    d.cast(P0, "Kuldotha Flamefiend", &[], vec![]);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. })));
    let bears: Vec<ObjectId> =
        d.game.view(Audience::Omniscient).battlefield.iter().filter(|o| o.controller == P1).map(|o| o.id).collect();
    assert_eq!(bears.len(), 5);
    for (i, &b) in bears.iter().enumerate() {
        let asking = d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. }));
        if i == 4 {
            assert!(!asking, "a fifth target for 4 damage");
            break;
        }
        assert!(asking, "target {} asked", i + 1);
        d.answer(Response::Target(TargetChoice::Object(b)));
    }
}

/// "Spend only mana produced by creatures to cast this spell": lands' mana can't pay it,
/// creatures' can.
/// CR: 106.3, 109.2, 601.2g
#[test]
fn spend_only_mana_produced_by_creatures() {
    let d = scenario(
        Spec { battlefield: vec!["Forest", "Forest"], hand: vec!["Myr Superion"], ..Spec::default() },
        Spec::default(),
    );
    let myr = d.find(P0, "Myr Superion", false);
    assert!(!castable(&d, myr), "two lands' mana can't cast it");

    let mut d = scenario(
        Spec {
            battlefield: vec!["Llanowar Elves", "Birds of Paradise", "Forest"],
            hand: vec!["Myr Superion"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let myr = d.find(P0, "Myr Superion", false);
    assert!(castable(&d, myr), "two creatures' mana casts it");
    // The Forest's {G} goes into the pool first: it can't pay, so it's never offered or spent.
    let forest = d.find(P0, "Forest", true);
    d.tap_for_mana(forest, 4);
    d.answer(Response::Cast(myr));
    for _ in 0..8 {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        match d.pending() {
            DecisionKind::ManaAbilities => {
                assert!(
                    !legal.iter().any(|r| matches!(r, Response::ActivateMana { source, .. } if *source == forest)),
                    "the Forest isn't offered"
                );
                let r = legal.iter().find(|r| matches!(r, Response::ActivateMana { .. })).cloned();
                d.answer(r.unwrap_or(Response::Done));
            }
            DecisionKind::ChooseNumber { .. } => d.answer(Response::Number(0)),
            DecisionKind::Pay { .. } => {
                let spend = legal.iter().find(|r| matches!(r, Response::Spend(_))).cloned().expect("creature mana");
                d.answer(spend);
            }
            _ => break,
        }
    }
    d.pass_until(|g| g.stack_len() == 0);
    let on_battlefield = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Myr Superion"));
    assert!(on_battlefield, "Myr Superion resolved");
    assert_eq!(d.game.pool(P0)[4], 1, "the Forest's {{G}} is left");
}

/// With a card in the game that looks at sources, which green pays is the player's choice: green
/// from a Forest and green from Llanowar Elves are two options (keeping the Elves' for Myr
/// Superion).
/// CR: 106.3, 601.2h
#[test]
fn which_mana_pays_is_a_choice_when_sources_matter() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Llanowar Elves", "Forest", "Forest"],
            hand: vec!["Runeclaw Bear", "Myr Superion"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let (elves, forest) = (d.find(P0, "Llanowar Elves", true), d.find(P0, "Forest", true));
    let elves_ability = {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        legal
            .into_iter()
            .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == elves))
            .expect("Elves")
    };
    d.answer(elves_ability);
    d.tap_for_mana(forest, 4);
    let bear = d.find(P0, "Runeclaw Bear", false);
    d.answer(Response::Cast(bear));
    if matches!(d.pending(), DecisionKind::ManaAbilities) {
        d.answer(Response::Done);
    }
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let units: Vec<&Response> = legal.iter().filter(|r| matches!(r, Response::Spend(s) if *s >= 6)).collect();
    assert_eq!(units.len(), 2, "one green per kind of source: {legal:?}");
    assert!(!legal.contains(&Response::Spend(4)), "not a bare green: {legal:?}");
}

/// "Whenever you cast a spell with {P} in its mana cost, this artifact deals damage equal to
/// that spell's mana value to any target."
/// CR: 107.4f, 603.2
#[test]
fn rage_extractor_sees_phyrexian_symbols() {
    let mut d = scenario(
        Spec { battlefield: vec!["Rage Extractor"], hand: vec!["Gitaxian Probe"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Gitaxian Probe", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| {
        g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. })) || g.stack_len() == 0
    });
    assert!(d.game.stack_len() > 0, "the trigger asks for a target");
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P1), 19, "1 damage: Probe's mana value");
}

/// Each mana pool empties at the end of each step and phase, restricted mana too: Myr
/// Reservoir's {C}{C} (spend only on Myr) is gone when the main phase ends.
/// CR: 106.4, 106.6
#[test]
fn restricted_mana_empties_with_the_pool() {
    let mut d = scenario(Spec { battlefield: vec!["Myr Reservoir"], ..Spec::default() }, Spec::default());
    let reservoir = d.find(P0, "Myr Reservoir", true);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let tap = legal
        .into_iter()
        .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == reservoir))
        .expect("the Reservoir's mana ability");
    d.answer(tap);
    assert_eq!(d.game.mana_units(P0).len(), 2, "{{C}}{{C}}, restricted");
    d.pass_until(|g| g.step() != Some(Step::PrecombatMain));
    assert!(d.game.mana_units(P0).is_empty(), "emptied at the end of the step: {:?}", d.game.mana_units(P0));
}
