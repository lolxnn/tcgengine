//! Keyword actions defined in the prelude by composition (no kernel verb of their own): scry,
//! surveil, mill, fight, investigate; and choosing an order ("in any order").

use tcg_harness::{P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn choose_object(g: &Game) -> bool {
    pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. }))
}

/// A library with these cards and enough Plains for the opening hand (103.4) and the draws.
fn library(names: &[&'static str]) -> Option<Vec<&'static str>> {
    Some([names.to_vec(), vec!["Plains"; 20]].concat())
}

/// Scry 1, the card goes to the bottom: the card drawn is another one.
/// CR: 701.22a
#[test]
fn scry_puts_the_top_card_on_the_bottom() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island"],
            hand: vec!["Opt"],
            library: library(&["Plains", "Forest", "Mountain", "Swamp"]),
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Opt", &[], vec![]);
    d.pass_until(choose_object);
    let DecisionKind::ChooseObject { from, can_stop, .. } = d.pending() else { unreachable!() };
    assert_eq!(from.len(), 1, "scry 1 looks at one card");
    assert!(can_stop, "any number, zero included");
    let top = from[0];
    d.answer(Response::Object(top));
    d.pass_until(|g| g.stack_len() == 0);
    // The draw took another card: the scried one is on the bottom (as a new object, 400.7).
    let drawn: Vec<ObjectId> = d
        .game
        .events(Audience::Omniscient)
        .iter()
        .filter_map(|e| match e {
            Event::Draw { player, card: Some(c) } if *player == P0 => Some(*c),
            _ => None,
        })
        .collect();
    assert_ne!(drawn.last(), Some(&top), "the scried card wasn't drawn");
    let to_bottom = d.game.events(Audience::Omniscient).iter().any(
        |e| matches!(e, Event::Move { object, to: Zone::Library, position: Position::Bottom, .. } if *object == top),
    );
    if !to_bottom {
        let log: Vec<String> =
            d.game.events(Audience::Omniscient).iter().rev().take(10).map(|e| format!("{e:?}")).collect();
        panic!("not moved to the bottom: {log:#?}");
    }
}

/// Surveil 1, the card goes to the graveyard.
/// CR: 701.25a
#[test]
fn surveil_puts_the_card_into_the_graveyard() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island"],
            hand: vec!["Consider"],
            library: library(&["Plains", "Forest", "Mountain", "Swamp"]),
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Consider", &[], vec![]);
    d.pass_until(choose_object);
    let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
    let top = from[0];
    d.answer(Response::Object(top));
    d.pass_until(|g| g.stack_len() == 0);
    // The card is a new object in the graveyard (400.7): the one that left the library.
    let moved = d
        .game
        .events(Audience::Omniscient)
        .iter()
        .any(|e| matches!(e, Event::Move { object, to: Zone::Graveyard, .. } if *object == top));
    assert!(moved, "the chosen card was put into the graveyard");
    assert_eq!(d.game.view(Audience::Omniscient).players[0].graveyard.len(), 2, "it and Consider");
}

/// Mill 2: the top two cards of the target's library go to their graveyard.
/// CR: 701.17a
#[test]
fn mill_moves_cards_from_library_to_graveyard() {
    let mut d =
        scenario(Spec { battlefield: vec!["Island"], hand: vec!["Thought Scour"], ..Spec::default() }, Spec::default());
    let before = d.game.view(Audience::Omniscient).players[1].library;
    d.cast(P0, "Thought Scour", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[1].library, before - 2);
    assert_eq!(v.players[1].graveyard.len(), 2);
}

/// Fight: each deals damage equal to its power to the other.
/// CR: 701.14a
#[test]
fn fight_deals_damage_both_ways() {
    let mut d = scenario(
        Spec { battlefield: vec!["Forest", "Siege Mastodon"], hand: vec!["Prey Upon"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let mastodon = d.find(P0, "Siege Mastodon", true);
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.cast(P0, "Prey Upon", &[TargetChoice::Object(mastodon), TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.battlefield.iter().all(|o| o.id != bear), "the 3/5 Mastodon kills the 2/2 Bear");
    let m = v.battlefield.iter().find(|o| o.id == mastodon).expect("the Mastodon survives");
    assert_eq!(m.damage, 2, "and is dealt the Bear's 2");
}

/// Investigate: a Clue token; {2}, sacrifice it: draw a card.
/// CR: 701.16a, 111.10f
#[test]
fn investigate_creates_a_clue_that_draws() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains"; 3], hand: vec!["Thraben Inspector"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Thraben Inspector", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let clue = d.find(P0, "Clue", true);
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    d.activate(clue);
    d.pay(vec![Response::Object(clue)]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.battlefield.iter().all(|o| o.id != clue), "sacrificed");
    assert_eq!(v.players[0].hand.len(), hand + 1, "drew a card");
}

/// "In any order": with every card to be chosen, the player still chooses them one by one.
/// CR: 401.4, 609.3
#[test]
fn ponder_lets_the_player_order_the_cards() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island"],
            hand: vec!["Ponder"],
            library: library(&["Plains", "Forest", "Mountain", "Swamp"]),
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Ponder", &[], vec![]);
    d.pass_until(choose_object);
    let DecisionKind::ChooseObject { from, remaining, .. } = d.pending() else { unreachable!() };
    assert_eq!((from.len(), remaining), (3, 3), "the order of all three is chosen");
}
