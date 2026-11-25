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

/// Gemstone Caverns in an opening hand: the player who isn't the starting player may begin with it on
/// the battlefield with a luck counter, exiling a card from their hand; the starting player gets nothing.
/// CR: 103.6, 103.6a, 103.1
#[test]
fn gemstone_caverns_isnt_for_the_starting_player() {
    let hand = || Spec { hand: vec!["Gemstone Caverns", "Runeclaw Bear"], ..Spec::default() };
    let mut d = tcg_harness::scenario_start(hand(), hand());
    let mut yes = 0;
    for _ in 0..60 {
        if d.game.step() == Some(Step::PrecombatMain) && matches!(d.pending(), DecisionKind::Priority) {
            break;
        }
        match d.pending() {
            DecisionKind::YesNo { reason: Reason::OpeningHand(_) } => {
                yes += 1;
                d.answer(Response::Bool(true));
            }
            DecisionKind::ChoosePlayer { reason: Reason::StartingPlayer, .. } => d.answer(Response::Player(P0)),
            _ => {
                let mut l = Vec::new();
                d.game.legal(&mut l);
                let r = l.iter().find(|r| matches!(r, Response::Pass)).unwrap_or(&l[0]).clone();
                d.answer(r);
            }
        }
    }
    assert!(yes > 0, "the opening-hand action is offered");
    let v = d.game.view(Audience::Omniscient);
    let caverns: Vec<_> =
        v.battlefield.iter().filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Gemstone Caverns")).collect();
    assert_eq!(caverns.len(), 1, "only one player's");
    let start = d.game.active_player();
    assert_ne!(d.game.chars(caverns[0].id).unwrap().controller, start);
    assert!(caverns[0].counters.iter().any(|(k, n)| k == "luck" && *n == 1));
    assert_eq!(v.exile.len(), 1, "a card exiled from that player's hand");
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

/// "This creature can't attack unless defending player is poisoned": no attack while the
/// opponent has no poison counters (no declaration is even asked); once they have one, it may
/// attack them.
/// CR: 508.1c, 122.1f
#[test]
fn cant_attack_unless_the_defending_player_is_poisoned() {
    let mut d = scenario(
        Spec { battlefield: vec!["Chained Throatseeker"], ..Spec::default() },
        Spec { battlefield: vec!["Phyrexian Vatmother"], ..Spec::default() },
    );
    let seeker = d.find(P0, "Chained Throatseeker", true);
    let declaring =
        |g: &Game| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers)));
    let offered = |d: &tcg_harness::Driver| {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        legal.iter().any(|r| matches!(r, Response::Attack { attacker, .. } if *attacker == seeker))
    };
    let poison = |d: &tcg_harness::Driver| {
        d.game.view(Audience::Omniscient).players[1].counters.iter().find(|(k, _)| k == "poison").map_or(0, |c| c.1)
    };
    // This turn: the opponent has no poison; combat passes without the Throatseeker attacking.
    let first = d.game.turn_number();
    assert_eq!(poison(&d), 0);
    d.pass_until(|g| g.active_player() == P0 && (declaring(g) || g.step() == Some(Step::PostcombatMain)));
    assert!(!(declaring(&d.game) && offered(&d)), "the opponent isn't poisoned");
    // The opponent's upkeep gives them a poison counter (Vatmother); our next combat offers the attack.
    d.pass_until(|g| g.turn_number() > first + 1 && g.active_player() == P0 && declaring(g));
    assert_eq!(poison(&d), 1, "Vatmother's counter");
    assert!(declaring(&d.game) && offered(&d), "the opponent is poisoned now");
}

/// "You may have this creature assign its combat damage as though it weren't blocked": blocked
/// by a Bear, its controller says yes and the damage goes to the player (poison: infect); saying
/// no, it goes to the Bear (-1/-1 counters).
/// CR: 510.1b, 510.1c, 702.90b
#[test]
fn assign_combat_damage_as_though_unblocked() {
    for yes in [true, false] {
        let mut d = scenario(
            Spec { battlefield: vec!["Spinebiter"], ..Spec::default() },
            Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
        );
        d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
        let spinebiter = d.find(P0, "Spinebiter", true);
        d.answer(Response::Attack { attacker: spinebiter, defender: P1 });
        d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))));
        let bear = d.find(P1, "Runeclaw Bear", true);
        d.answer(Response::Block { blocker: bear, attacker: spinebiter });
        d.pass_until(|g| {
            g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::YesNo { reason: Reason::AsThoughUnblocked(_) }))
        });
        assert_eq!(d.game.pending().map(|p| p.decider), Some(P0), "the attacker's controller chooses");
        d.answer(Response::Bool(yes));
        d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
        let v = d.game.view(Audience::Omniscient);
        let poison = v.players[1].counters.iter().find(|(k, _)| k == "poison").map_or(0, |c| c.1);
        let bear_alive = v.battlefield.iter().any(|o| o.id == bear);
        if yes {
            assert_eq!(poison, 3, "as though unblocked: 3 poison");
            assert!(bear_alive, "the Bear takes nothing");
        } else {
            assert_eq!(poison, 0);
            assert!(!bear_alive, "three -1/-1 counters on a 2/2");
        }
    }
}

/// "Creatures can't attack you … unless their controller pays {W/P} for each of those
/// creatures": the cost is paid after the declaration (2 life here); refusing it makes the
/// declaration illegal and it's made again.
/// CR: 508.1h, 508.1j, 508.1, 107.4f
#[test]
fn attacking_through_norns_annex_costs_w_p_per_creature() {
    for pay in [true, false] {
        let mut d = scenario(
            Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
            Spec { battlefield: vec!["Norn's Annex"], ..Spec::default() },
        );
        d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
        let bear = d.find(P0, "Runeclaw Bear", true);
        d.answer(Response::Attack { attacker: bear, defender: P1 });
        if matches!(d.pending(), DecisionKind::Declare(DeclareKind::Attackers)) {
            d.answer(Response::Done);
        }
        assert!(matches!(d.pending(), DecisionKind::Pay { .. }), "the cost to attack: {:?}", d.pending());
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        if pay {
            let life = legal.iter().find(|r| matches!(r, Response::PayPart(_))).cloned().expect("2 life for {W/P}");
            d.answer(life);
            d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
            assert_eq!(d.game.life(P0), 18, "2 life paid");
            assert_eq!(d.game.life(P1), 18, "the Bear attacked");
        } else {
            d.answer(Response::Cancel);
            assert!(
                matches!(d.pending(), DecisionKind::Declare(DeclareKind::Attackers)),
                "the declaration is made again"
            );
            d.answer(Response::Done);
            d.pass_until(|g| g.step() == Some(Step::EndOfCombat) || g.step() == Some(Step::PostcombatMain));
            assert_eq!((d.game.life(P0), d.game.life(P1)), (20, 20), "no attack, nothing paid");
        }
    }
}

/// "Untap all artifacts you control during each other player's untap step": tapped artifacts
/// untap in the opponent's untap step, Galvanic Juggernaut too ("doesn't untap during your untap
/// step" is about your own).
/// CR: 502.3
#[test]
fn artifacts_untap_during_each_other_players_untap_step() {
    let mut d = scenario(
        Spec { battlefield: vec!["Unwinding Clock", "Myr Reservoir", "Galvanic Juggernaut"], ..Spec::default() },
        Spec::default(),
    );
    let (reservoir, juggernaut) = (d.find(P0, "Myr Reservoir", true), d.find(P0, "Galvanic Juggernaut", true));
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let tap = legal
        .into_iter()
        .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == reservoir))
        .expect("the Reservoir's mana ability");
    d.answer(tap);
    // Juggernaut attacks each combat if able: it taps attacking.
    d.pass_until(|g| g.active_player() == P0 && g.step() == Some(Step::EndOfCombat));
    let tapped = |d: &tcg_harness::Driver, o: ObjectId| {
        d.game.view(Audience::Omniscient).battlefield.iter().any(|x| x.id == o && x.tapped)
    };
    assert!(tapped(&d, reservoir) && tapped(&d, juggernaut), "both tapped in our turn");
    d.pass_until(|g| g.active_player() == P1 && g.step() == Some(Step::Upkeep));
    assert!(!tapped(&d, reservoir), "the Reservoir untapped in the opponent's untap step");
    assert!(!tapped(&d, juggernaut), "so did the Juggernaut: it's not our untap step");
}

/// Praetor's Grasp: the opponent's card is exiled face down and its caster may play it while it
/// stays exiled: a creature is cast (and enters under the caster's control), a land is played as
/// the caster's land play.
/// CR: 406.3, 601.3, 305.1, 400.7
#[test]
fn praetors_grasp_plays_the_exiled_card() {
    for target in ["Runeclaw Bear", "Forest"] {
        let mut d = scenario(
            Spec {
                battlefield: vec!["Swamp", "Swamp", "Swamp", "Forest", "Forest"],
                hand: vec!["Praetor's Grasp"],
                ..Spec::default()
            },
            // A full library (the opening hand draws seven), three of each card searched for.
            Spec {
                library: Some(
                    core::iter::repeat_n("Plains", 30)
                        .chain(["Runeclaw Bear", "Forest"].into_iter().flat_map(|c| core::iter::repeat_n(c, 3)))
                        .collect(),
                ),
                ..Spec::default()
            },
        );
        let is = |d: &tcg_harness::Driver, o: ObjectId, n: &str| d.game.chars(o).is_some_and(|c| c.name == n);
        let mine = |d: &tcg_harness::Driver| {
            d.game
                .view(Audience::Omniscient)
                .battlefield
                .iter()
                .filter(|o| o.controller == P0 && is(d, o.id, target))
                .count()
        };
        let before = mine(&d);
        let grasp = d.find(P0, "Praetor's Grasp", false);
        d.answer(Response::Cast(grasp));
        d.answer(Response::Target(TargetChoice::Player(P1)));
        d.pay(vec![]);
        d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. })));
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        let card = legal
            .iter()
            .find_map(|r| match r {
                Response::Object(o) if is(&d, *o, target) => Some(*o),
                _ => None,
            })
            .expect("found by the search");
        d.answer(Response::Object(card));
        d.pass_until(|g| g.stack_len() == 0);
        // Face down, it has no name (708.2): find it by its card.
        let exiled = d
            .game
            .view(Audience::Omniscient)
            .exile
            .iter()
            .find(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == target))
            .map(|o| o.id)
            .expect("exiled");
        d.game.legal(&mut legal);
        if target == "Forest" {
            assert!(legal.contains(&Response::PlayLand(exiled)), "the land can be played: {legal:?}");
            d.answer(Response::PlayLand(exiled));
        } else {
            assert!(legal.contains(&Response::Cast(exiled)), "the creature can be cast: {legal:?}");
            d.answer(Response::Cast(exiled));
            d.pay(vec![]);
            d.pass_until(|g| g.stack_len() == 0);
        }
        assert_eq!(mine(&d), before + 1, "{target}: under the caster's control");
    }
}

/// "{T}, Sacrifice this land: Destroy target land. Its controller may search …": the sacrifice
/// isn't offered before the {T} (sacrificed first, the land couldn't tap: a payment that can't
/// finish); then the land is destroyed and its controller fetches a basic land.
/// CR: 601.2h, 602.2b, 701.8, 701.23
#[test]
fn ghost_quarter_pays_tap_before_sacrifice_and_resolves() {
    let mut d = scenario(
        Spec { battlefield: vec!["Ghost Quarter"], ..Spec::default() },
        Spec {
            battlefield: vec!["Forest"],
            library: Some(
                core::iter::repeat_n("Forest", 20).chain(core::iter::repeat_n("Runeclaw Bear", 20)).collect(),
            ),
            ..Spec::default()
        },
    );
    let (gq, forest) = (d.find(P0, "Ghost Quarter", true), d.find(P1, "Forest", true));
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let act =
        legal.into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == gq)).expect("activate");
    d.answer(act);
    d.answer(Response::Target(TargetChoice::Object(forest)));
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let parts: Vec<&Response> = legal.iter().filter(|r| matches!(r, Response::PayPart(_))).collect();
    assert_eq!(parts.len(), 1, "only the {{T}} first: {legal:?}");
    d.answer(parts[0].clone());
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let sac = legal.iter().find(|r| matches!(r, Response::PayPart(_))).cloned().expect("then the sacrifice");
    d.answer(sac);
    d.answer(Response::Object(gq));
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::YesNo { .. })));
    assert_eq!(d.game.pending().map(|p| p.decider), Some(P1), "the land's controller may search");
    d.answer(Response::Bool(true));
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let pick = legal.iter().find(|r| matches!(r, Response::Object(_))).cloned().expect("a basic land");
    d.answer(pick);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let name = |o: &ObjectView| o.card.and_then(|c| d.game.db().get(c)).map(|c| c.name.clone()).unwrap_or_default();
    assert!(!v.battlefield.iter().any(|o| o.id == forest), "the targeted Forest is destroyed");
    assert!(v.battlefield.iter().any(|o| o.controller == P1 && name(o) == "Forest"), "a new Forest");
    assert!(v.players[0].graveyard.iter().any(|o| name(o) == "Ghost Quarter"), "Ghost Quarter sacrificed");
}

/// Choices "in any order" say where the cards go: Ponder's three go back on top; scry's first
/// choice is the cards for the bottom (the page shows the order as it will be).
/// CR: 401.4, 701.22a
#[test]
fn ordered_choices_name_their_library_end() {
    for (spell, lands, want) in [("Ponder", vec!["Island"], Some(false)), ("Opt", vec!["Island"], Some(true))] {
        let mut d = scenario(Spec { battlefield: lands, hand: vec![spell], ..Spec::default() }, Spec::default());
        d.cast(P0, spell, &[], vec![]);
        d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. })));
        match d.pending() {
            DecisionKind::ChooseObject { reason: Reason::Order { bottom }, .. } => assert_eq!(bottom, want, "{spell}"),
            k => panic!("{spell}: {k:?}"),
        }
    }
}

/// Triggered abilities that aren't their card's own say where they come from, so they can be
/// shown: the Chancellors' delayed triggers (603.7) name the ability that created them; battle
/// cry's triggers (702.91a) name the keyword.
/// CR: 603.3b, 603.7, 702.91a
#[test]
fn triggers_name_their_origin() {
    let mut d = tcg_harness::scenario_start(
        Spec { hand: vec!["Chancellor of the Forge", "Chancellor of the Forge"], ..Spec::default() },
        Spec::default(),
    );
    for _ in 0..2 {
        d.pass_until(|g| {
            g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::YesNo { reason: Reason::OpeningHand(_) }))
        });
        d.answer(Response::Bool(true));
    }
    d.pass_until(|g| {
        g.pending()
            .is_some_and(|p| matches!(p.kind, DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { .. }, .. }))
    });
    let DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { abilities, .. }, .. } = d.pending() else {
        unreachable!()
    };
    assert!(abilities.iter().all(|a| matches!(a.2, Some(TriggerOrigin::Ability(_)))), "delayed: {abilities:?}");

    let mut d = scenario(
        Spec { battlefield: vec!["Goblin Wardriver", "Goblin Wardriver"], ..Spec::default() },
        Spec::default(),
    );
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    for n in 0..2 {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        let a = legal
            .iter()
            .find(|r| matches!(r, Response::Attack { .. }))
            .cloned()
            .unwrap_or_else(|| panic!("attacker {n}"));
        d.answer(a);
    }
    if matches!(d.pending(), DecisionKind::Declare(DeclareKind::Attackers)) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| {
        g.pending()
            .is_some_and(|p| matches!(p.kind, DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { .. }, .. }))
    });
    let DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { abilities, .. }, .. } = d.pending() else {
        unreachable!()
    };
    assert!(
        abilities.iter().all(|a| a.2 == Some(TriggerOrigin::Keyword("battle-cry".into()))),
        "battle cry: {abilities:?}"
    );
}

/// "As an additional cost to cast this spell, exile a creature card from your graveyard": each
/// card is offered once (it was offered twice, and the page's dialog failed on the duplicates);
/// the cast completes.
/// CR: 601.2b, 601.2h, 118.8
#[test]
fn a_cost_choice_offers_each_card_once() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island", "Island", "Island"],
            hand: vec!["Stitched Drake"],
            graveyard: vec!["Runeclaw Bear", "Darksteel Myr"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let drake = d.find(P0, "Stitched Drake", false);
    d.answer(Response::Cast(drake));
    for _ in 0..12 {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        match d.pending() {
            DecisionKind::ChooseObject { .. } => {
                let mut seen = Vec::new();
                for r in &legal {
                    assert!(!seen.contains(r), "offered twice: {r:?} in {legal:?}");
                    seen.push(r.clone());
                }
                let objects = legal.iter().filter(|r| matches!(r, Response::Object(_))).count();
                assert_eq!(objects, 2, "the two creature cards: {legal:?}");
                d.answer(legal[0].clone());
            }
            DecisionKind::Priority if d.game.stack_len() > 0 => break,
            // Tap the Islands, then pay.
            DecisionKind::ManaAbilities => d.answer(
                legal.iter().find(|r| matches!(r, Response::ActivateMana { .. })).cloned().unwrap_or(Response::Done),
            ),
            _ => d.answer(
                legal
                    .iter()
                    .find(|r| matches!(r, Response::PayPart(_) | Response::Spend(_) | Response::Done))
                    .cloned()
                    .unwrap_or(legal[0].clone()),
            ),
        }
    }
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(
        v.battlefield
            .iter()
            .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Stitched Drake")),
        "the Drake resolved"
    );
    assert_eq!(v.players[0].graveyard.len(), 1, "one card exiled for the cost");
}
