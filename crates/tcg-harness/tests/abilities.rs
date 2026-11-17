//! Wave 3a: activated and mana abilities, costs, tokens, regeneration, enters-tapped.

use tcg_engine::{Audience, DecisionKind, Event, ObjView, PlayerId, Response, Step, TargetRef};
use tcg_harness::*;

fn events(d: &Driver) -> Vec<Event> {
    d.g.events(Default::default(), Audience::Omniscient).map(|(_, e)| e).collect()
}

fn tapped(d: &Driver, o: tcg_engine::ObjectId) -> bool {
    d.g.view(Audience::Omniscient).battlefield.iter().any(|x| matches!(x, ObjView::Known(k) if k.id == o && k.tapped))
}

/// A started game whose player-0 opening hand contains `need` (by name, with multiplicity).
fn start_with(deck0: &[(&str, u32)], deck1: &[(&str, u32)], need: &[&str]) -> Driver {
    let db = oracle_lab_db();
    for seed in 0..5000 {
        let d = Driver::start(db.clone(), setup(&db, deck0, deck1, seed));
        let v = d.g.view(Audience::Omniscient);
        let mut hand: Vec<String> = v.players[0]
            .hand
            .iter()
            .filter_map(|o| match o {
                ObjView::Known(k) => Some(d.g.db().name(k.card).to_string()),
                _ => None,
            })
            .collect();
        if need.iter().all(|n| match hand.iter().position(|h| h == n) {
            Some(i) => {
                hand.remove(i);
                true
            }
            None => false,
        }) {
            return d;
        }
    }
    panic!("no seed deals {need:?}");
}

/// CR: 302.6, 602.5a, 605.3a
#[test]
fn mana_creatures_are_summoning_sick() {
    let mut d = start_with(&[("Forest", 20), ("Llanowar Elves", 20)], &[("Forest", 40)], &["Forest", "Llanowar Elves"]);
    d.advance_until(|d| d.at(0, Step::Main1));
    assert!(d.play_named_land("Forest"));
    assert!(d.cast("Llanowar Elves", |_| true));
    d.resolve_stack();
    let elves = d.find("Llanowar Elves", 0).unwrap();
    assert!(!d.legal().iter().any(|r| matches!(r, Response::ActivateMana { source, .. } if *source == elves)));
    d.respond(Response::Pass);
    d.advance_until(|d| d.at(0, Step::Main1));
    assert!(d.legal().iter().any(|r| matches!(r, Response::ActivateMana { source, .. } if *source == elves)));
}

/// CR: 602.2, 701.8a, 115.1
#[test]
fn royal_assassin_destroys_a_tapped_attacker() {
    let mut d = Driver::board(oracle_lab_db(), [&["Royal Assassin"], &["Lab Bear"]], ["Swamp", "Forest"]);
    assert!(!d.legal().iter().any(|r| matches!(r, Response::Activate { .. })), "no tapped creature to target yet");
    // Player 1 attacks with the bear; player 0 responds in the declare attackers step.
    d.respond(Response::Pass);
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareAttacker) && d.pending().player == PlayerId(1));
    let bear = d.find("Lab Bear", 1).unwrap();
    d.respond(Response::Attack { attacker: bear, defender: PlayerId(0) });
    d.done_declaring();
    d.advance_until(|d| d.pending().player == PlayerId(0) && d.pending().kind == DecisionKind::Priority);
    assert!(d.activate("Royal Assassin", |t| *t == TargetRef::Object(bear)));
    d.resolve_stack();
    assert!(d.find("Lab Bear", 1).is_none());
    assert!(tapped(&d, d.find("Royal Assassin", 0).unwrap()), "{{T}} was paid");
}

/// CR: 701.19a, 506.4, 702.19b
#[test]
fn regeneration_replaces_destruction() {
    let mut d = Driver::board(oracle_lab_db(), [&["Lab Trampler"], &["Cudgel Troll"]], ["Forest", "Forest"]);
    // One more round, so player 1's lands (tapped for the troll) untap in their untap step.
    d.respond(Response::Pass);
    d.advance_until(|d| d.at(0, Step::Main1));
    d.respond(Response::Pass);
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareAttacker));
    let trampler = d.find("Lab Trampler", 0).unwrap();
    d.respond(Response::Attack { attacker: trampler, defender: PlayerId(1) });
    d.done_declaring();
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareBlocker));
    let troll = d.find("Cudgel Troll", 1).unwrap();
    d.respond(Response::Block { blocker: troll, attacker: trampler });
    d.done_declaring();
    // In the declare blockers step: player 0 passes, player 1 regenerates the troll.
    d.respond(Response::Pass);
    assert_eq!(d.pending().player, PlayerId(1));
    assert!(d.activate("Cudgel Troll", |_| true));
    d.resolve_stack();
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::AssignCombatDamage { .. }));
    assert!(matches!(d.pending().kind, DecisionKind::AssignCombatDamage { min: 3, max: 4, .. }));
    d.respond(Response::Number(3));
    d.advance_until(|d| d.g.view(Audience::Omniscient).step == Step::EndCombat);
    assert!(d.find("Cudgel Troll", 1) == Some(troll), "regenerated, not destroyed");
    assert!(tapped(&d, troll));
    assert!(events(&d).iter().any(|e| matches!(e, Event::Regenerated { obj } if *obj == troll)));
    assert_eq!(d.life(1), 19, "1 damage trampled over");
    assert!(d.find("Lab Trampler", 0).is_none(), "the troll still dealt its 4 damage");
}

/// CR: 111.1, 111.4, 704.5d
#[test]
fn tokens_cease_to_exist_off_the_battlefield() {
    let mut d = Driver::board(oracle_lab_db(), [&["Jade Mage"], &["Unsummon"]], ["Forest", "Island"]);
    assert!(d.activate("Jade Mage", |_| true), "three forests by now");
    d.resolve_stack();
    let token = d.find("Saproling Token", 0).expect("a token was created");
    d.respond(Response::Pass);
    assert_eq!(d.pending().player, PlayerId(1));
    assert!(d.cast("Unsummon", |t| *t == TargetRef::Object(token)));
    d.resolve_stack();
    let v = d.g.view(Audience::Omniscient);
    assert!(d.find("Saproling Token", 0).is_none());
    assert!(
        v.players[0].hand.iter().all(|o| !matches!(o, ObjView::Known(k) if d.g.db().name(k.card) == "Saproling Token"))
    );
    assert!(events(&d).iter().any(|e| matches!(e, Event::Ceased { .. })));
}

/// CR: 701.21a, 602.2b, 601.2h
#[test]
fn sacrifice_as_a_cost() {
    let mut d = Driver::board(oracle_lab_db(), [&["Brindle Boar"], &["Lab Bear"]], ["Forest", "Forest"]);
    assert!(d.activate("Brindle Boar", |_| true));
    assert!(d.find("Brindle Boar", 0).is_none(), "sacrificed while activating");
    d.resolve_stack();
    assert_eq!(d.life(0), 24);
}

/// CR: 614.1c, 614.1d, 305.6
#[test]
fn checklands_enter_tapped_unless() {
    let mut d = start_with(
        &[("Dragonskull Summit", 20), ("Swamp", 20)],
        &[("Forest", 40)],
        &["Dragonskull Summit", "Dragonskull Summit", "Swamp"],
    );
    d.advance_until(|d| d.at(0, Step::Main1));
    assert!(d.play_named_land("Dragonskull Summit"));
    let first = d.find("Dragonskull Summit", 0).unwrap();
    assert!(tapped(&d, first), "no Swamp or Mountain yet");
    d.respond(Response::Pass);
    d.advance_until(|d| d.at(0, Step::Main1));
    assert!(d.play_named_land("Swamp"));
    d.respond(Response::Pass);
    d.advance_until(|d| d.at(0, Step::Main1));
    assert!(d.play_named_land("Dragonskull Summit"));
    let v = d.g.view(Audience::Omniscient);
    let summits: Vec<bool> = v
        .battlefield
        .iter()
        .filter_map(|o| match o {
            ObjView::Known(k) if d.g.db().name(k.card) == "Dragonskull Summit" => Some(k.tapped),
            _ => None,
        })
        .collect();
    assert!(summits.contains(&false), "the second one enters untapped: {summits:?}");
}

/// CR: 734 (activation reversed exactly)
#[test]
fn cancelled_activation_restores_the_state() {
    let mut d = Driver::board(oracle_lab_db(), [&["Alabaster Mage"], &["Lab Bear"]], ["Plains", "Forest"]);
    let before = d.g.state_hash();
    let r = d.legal().into_iter().find(|r| matches!(r, Response::Activate { .. })).expect("activatable");
    d.respond(r);
    assert!(matches!(d.pending().kind, DecisionKind::ChooseTarget { .. }));
    d.respond(Response::Cancel);
    assert_eq!(d.g.state_hash(), before);
}
