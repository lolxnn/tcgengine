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
