//! K4 exit scenarios, part 1: the replacement step (arch: engine.events.propose). Expected results are the
//! stress catalog's traces, confirmed by rulings.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn hand(d: &Driver, p: PlayerId) -> usize {
    d.game.view(Audience::Omniscient).players[p.0 as usize].hand.len()
}

fn library(d: &Driver, p: PlayerId) -> u32 {
    d.game.view(Audience::Omniscient).players[p.0 as usize].library
}

fn tapped(d: &Driver, id: ObjectId) -> bool {
    d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == id && o.tapped)
}

fn on_battlefield(d: &Driver, id: ObjectId) -> bool {
    d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == id)
}

/// Play Glacial Fortress from P0's hand; whether it entered tapped.
fn fortress_enters_tapped(p0_battlefield: Vec<&str>, p1_battlefield: Vec<&str>) -> bool {
    let mut d = scenario(
        Spec { battlefield: p0_battlefield, hand: vec!["Glacial Fortress"], ..Spec::default() },
        Spec { battlefield: p1_battlefield, ..Spec::default() },
    );
    let card = d.find(P0, "Glacial Fortress", false);
    d.answer(Response::PlayLand(card));
    tapped(&d, d.find(P0, "Glacial Fortress", true))
}

/// Glacial Fortress, Blood Moon rulings.
/// CR: 614.1c, 614.12, 305.7
#[test]
fn glacial_fortress_and_blood_moon() {
    assert!(fortress_enters_tapped(vec![], vec![]), "no Plains or Island: tapped");
    assert!(!fortress_enters_tapped(vec!["Island"], vec![]), "with an Island: untapped");
    // 614.12: as it would exist on the battlefield, it's a Mountain without abilities.
    assert!(!fortress_enters_tapped(vec![], vec!["Blood Moon"]), "under Blood Moon: untapped");
}

/// Thought Reflection rulings (two of them: four cards).
/// CR: 614.5, 616.1, 616.1f, 121.2
#[test]
fn two_thought_reflections_draw_four() {
    // Scenario permanents exist before the opening hand, so it is drawn through them too.
    let mut d = scenario(
        Spec {
            battlefield: vec!["Thought Reflection", "Thought Reflection"],
            library: Some(vec!["Island"; 100]),
            ..Spec::default()
        },
        Spec::default(),
    );
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::Upkeep));
    let (h, l) = (hand(&d, P0), library(&d, P0));
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    assert_eq!((hand(&d, P0) - h, l - library(&d, P0)), (4, 4));
}

/// Tainted Remedy and Furnace of Rath rulings.
/// CR: 120.3a, 120.3f, 614.1, 702.15b
#[test]
fn furnace_lifelink_and_tainted_remedy() {
    let mut d = scenario(
        Spec { battlefield: vec!["Child of Night", "Furnace of Rath"], ..Spec::default() },
        Spec { battlefield: vec!["Tainted Remedy"], ..Spec::default() },
    );
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    let child = d.find(P0, "Child of Night", true);
    d.answer(Response::Attack { attacker: child, defender: P1 });
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    // 4 damage (doubled); the lifelink gain of 4 becomes a loss of 4.
    assert_eq!((d.game.life(P0), d.game.life(P1)), (16, 16));
}

/// Circle of Protection: Red rulings.
/// CR: 615.1, 615.7, 609.7
#[test]
fn circle_of_protection_prevents_the_chosen_source_once() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain", "Mountain", "Mountain", "Mountain"],
            hand: vec!["Shock", "Shock"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Circle of Protection: Red", "Plains"], ..Spec::default() },
    );
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    d.answer(Response::Pass);
    let cop = d.find(P1, "Circle of Protection: Red", true);
    d.activate(cop);
    d.pay(vec![]);
    // The only red source is the Shock on the stack: chosen without a decision (609.3).
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P1), 20, "prevented");
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P1), 18, "another source");
}

/// Words of Wind rulings.
/// CR: 614.1a, 614.6, 101.4
#[test]
fn words_of_wind_replaces_the_draw() {
    let mut d = scenario(
        Spec { battlefield: vec!["Words of Wind", "Island"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::Upkeep));
    let words = d.find(P0, "Words of Wind", true);
    d.activate(words);
    d.pay(vec![]);
    let (h0, l0) = (hand(&d, P0), library(&d, P0));
    let h1 = hand(&d, P1);
    // P0 controls two permanents: chooses one; P1's only permanent is chosen for it (609.3).
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::ChooseObject { .. })));
    d.answer(Response::Object(words));
    d.pass_until(|g| g.step() == Some(Step::PrecombatMain));
    assert_eq!(library(&d, P0), l0, "no card drawn");
    assert_eq!(hand(&d, P0), h0 + 1, "Words of Wind returned");
    assert_eq!(hand(&d, P1), h1 + 1, "the Bear returned");
}

/// Library of Leng rulings; Merfolk Looter.
/// CR: 701.9a, 614.1, 402.2
#[test]
fn library_of_leng_keeps_discards_and_hand_size() {
    let mut d = scenario(
        Spec { battlefield: vec!["Library of Leng", "Merfolk Looter"], hand: vec!["Island"], ..Spec::default() },
        Spec::default(),
    );
    let looter = d.find(P0, "Merfolk Looter", true);
    d.activate(looter);
    d.pay(vec![]);
    let l = library(&d, P0);
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::ChooseObject { .. })));
    let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
    d.answer(Response::Object(from[0]));
    assert!(matches!(d.pending(), DecisionKind::YesNo { .. }), "you may put it on top instead");
    d.answer(Response::Bool(true));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(library(&d, P0), l, "drew one, put one back");
    assert!(d.game.view(Audience::Omniscient).players[0].graveyard.is_empty());
    // 402.2: eight cards in hand at cleanup, no discard.
    let h = hand(&d, P0);
    assert!(h > 7);
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(hand(&d, P0), h);
}

/// Cudgel Troll and Wrath of God rulings.
/// CR: 701.19a, 701.19c, 704.5g
#[test]
fn regeneration_and_wrath_of_god() {
    // Lethal damage destroys (704.5g); the shield replaces it.
    let mut d = scenario(
        Spec { battlefield: vec!["Cudgel Troll", "Forest"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain", "Furnace of Rath"], hand: vec!["Shock"], ..Spec::default() },
    );
    let troll = d.find(P0, "Cudgel Troll", true);
    d.activate(troll);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.answer(Response::Pass);
    assert_eq!(d.decider(), P1);
    d.cast(P1, "Shock", &[TargetChoice::Object(troll)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(on_battlefield(&d, troll), "regenerated");
    assert!(tapped(&d, troll));
    assert_eq!(d.game.view(Audience::Omniscient).battlefield.iter().find(|o| o.id == troll).unwrap().damage, 0);
    // "Can't be regenerated" (701.19c).
    let mut d = scenario(
        Spec {
            battlefield: vec!["Cudgel Troll", "Forest", "Plains", "Plains", "Plains", "Plains"],
            hand: vec!["Wrath of God"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let troll = d.find(P0, "Cudgel Troll", true);
    let forest = d.find(P0, "Forest", true);
    d.answer(Response::ActivateMana { source: forest, ability: ManaAbility::Intrinsic(4) });
    d.activate(troll);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P0, "Wrath of God", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(!on_battlefield(&d, troll), "destroyed");
}
