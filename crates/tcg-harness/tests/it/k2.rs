//! K2 exit scenarios (v0.5 §9.5): cards cast normally, played only through the public protocol.

use tcg_harness::{Driver, db};
use tcg_kernel::*;

#[derive(Default)]
struct Spec<'a> {
    battlefield: Vec<&'a str>,
    hand: Vec<&'a str>,
    graveyard: Vec<&'a str>,
    library: Vec<&'a str>,
}

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn scenario(p0: Spec, p1: Spec) -> Driver {
    let db = db();
    let id = |n: &str| db.find(n).unwrap_or_else(|| panic!("{n} not in the pool"));
    let side = |s: &Spec| {
        let mut deck: Vec<CardId> = s.library.iter().map(|n| id(n)).collect();
        deck.extend((0..30).map(|_| id("Plains")));
        PlayerSetup {
            deck,
            battlefield: s.battlefield.iter().map(|n| id(n)).collect(),
            hand: s.hand.iter().map(|n| id(n)).collect(),
            graveyard: s.graveyard.iter().map(|n| id(n)).collect(),
            exile: Vec::new(),
            commanders: Vec::new(),
        }
    };
    let setup =
        Setup { players: vec![side(&p0), side(&p1)], seed: 1, limits: Limits::default(), options: Options::default() };
    let mut d = Driver::start(db, setup);
    // P0's first main phase.
    d.pass_until(|g| {
        g.step() == Some(Step::PrecombatMain) && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
    });
    d
}

fn names(g: &Game, ids: &[ObjectView]) -> Vec<String> {
    let mut v: Vec<String> = ids.iter().filter_map(|o| o.card).map(|c| g.db().get(c).unwrap().name.clone()).collect();
    v.sort();
    v
}

fn battlefield_of(d: &Driver, p: PlayerId) -> Vec<String> {
    let v = d.game.view(Audience::Omniscient);
    names(&d.game, &v.battlefield.iter().filter(|o| o.controller == p).cloned().collect::<Vec<_>>())
}

fn graveyard_of(d: &Driver, p: PlayerId) -> Vec<String> {
    let v = d.game.view(Audience::Omniscient);
    names(&d.game, &v.players[p.0 as usize].graveyard)
}

/// Pass until the stack is empty again (everything on it resolved).
fn resolve_all(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| p.kind == DecisionKind::Priority));
}

/// CR: 601.2a-i, 608.3, 305.6, 106.4
#[test]
fn a_creature_is_cast_and_resolves() {
    let mut d = scenario(
        Spec { battlefield: vec!["Forest", "Forest"], hand: vec!["Runeclaw Bear"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Runeclaw Bear", &[], vec![]);
    assert_eq!(d.game.stack_len(), 1);
    resolve_all(&mut d);
    assert!(battlefield_of(&d, P0).contains(&"Runeclaw Bear".to_string()));
}

/// CR: 115.4, 120.3a, 608.2n, 704.5g
#[test]
fn shock_hits_a_player_or_kills_a_creature() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain", "Mountain"], hand: vec!["Shock", "Shock"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    resolve_all(&mut d);
    assert_eq!(d.game.life(P1), 18);
    assert!(graveyard_of(&d, P0).contains(&"Shock".to_string()), "608.2n");
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.cast(P0, "Shock", &[TargetChoice::Object(bear)], vec![]);
    resolve_all(&mut d);
    assert_eq!(graveyard_of(&d, P1), vec!["Runeclaw Bear"]);
}

/// CR: 701.6a, 117.3c, 117.4
#[test]
fn cancel_counters_a_spell() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
        Spec { battlefield: vec!["Island", "Island", "Island"], hand: vec!["Cancel"], ..Spec::default() },
    );
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    d.answer(Response::Pass); // P0 passes with Shock on the stack; P1 gets priority
    assert_eq!(d.decider(), P1);
    let shock = d.game.stack_top().unwrap();
    d.cast(P1, "Cancel", &[TargetChoice::Object(shock)], vec![]);
    resolve_all(&mut d);
    assert_eq!(d.game.life(P1), 20);
    assert_eq!(graveyard_of(&d, P0), vec!["Shock"]);
}

/// CR: 118.12, 605.3a
#[test]
fn mana_leak_counters_unless_its_controller_pays() {
    for pays in [true, false] {
        let mut d = scenario(
            Spec { battlefield: vec!["Forest"; 5], hand: vec!["Runeclaw Bear"], ..Spec::default() },
            Spec { battlefield: vec!["Island", "Island"], hand: vec!["Mana Leak"], ..Spec::default() },
        );
        d.cast(P0, "Runeclaw Bear", &[], vec![]);
        d.answer(Response::Pass);
        let bear = d.game.stack_top().unwrap();
        d.cast(P1, "Mana Leak", &[TargetChoice::Object(bear)], vec![]);
        d.answer(Response::Pass);
        d.answer(Response::Pass); // Mana Leak resolves: P0 is asked whether to pay
        assert_eq!(d.decider(), P0);
        d.answer(Response::Bool(pays));
        if pays {
            d.pay(vec![]);
        }
        resolve_all(&mut d);
        assert_eq!(battlefield_of(&d, P0).contains(&"Runeclaw Bear".to_string()), pays);
    }
}

/// CR: 601.2f, 601.2h, 608.2h, 701.21a
#[test]
fn fling_uses_the_sacrificed_creatures_last_known_power() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain", "Mountain", "Bonebreaker Giant"], hand: vec!["Fling"], ..Spec::default() },
        Spec::default(),
    );
    let giant = d.find(P0, "Bonebreaker Giant", true);
    d.cast(P0, "Fling", &[TargetChoice::Player(P1)], vec![Response::Object(giant)]);
    assert_eq!(graveyard_of(&d, P0), vec!["Bonebreaker Giant"], "sacrificed as a cost");
    resolve_all(&mut d);
    assert_eq!(d.game.life(P1), 16);
}

/// CR: 101.4, 701.13, 400.7j
#[test]
fn living_death_swaps_graveyards_and_battlefields() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Swamp", "Swamp", "Swamp", "Swamp", "Swamp", "Coral Merfolk"],
            hand: vec!["Living Death"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Elite Vanguard"], graveyard: vec!["Bonebreaker Giant"], ..Spec::default() },
    );
    d.cast(P0, "Living Death", &[], vec![]);
    resolve_all(&mut d);
    let mine = battlefield_of(&d, P0);
    assert!(mine.contains(&"Runeclaw Bear".to_string()) && !mine.contains(&"Coral Merfolk".to_string()), "{mine:?}");
    assert!(battlefield_of(&d, P1).contains(&"Bonebreaker Giant".to_string()));
    assert!(graveyard_of(&d, P0).contains(&"Coral Merfolk".to_string()));
    assert_eq!(graveyard_of(&d, P1), vec!["Elite Vanguard"]);
}

/// CR: 400.7, 400.7j
#[test]
fn cloudshift_returns_a_new_object() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains", "Runeclaw Bear"], hand: vec!["Cloudshift"], ..Spec::default() },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Cloudshift", &[TargetChoice::Object(bear)], vec![]);
    resolve_all(&mut d);
    let again = d.find(P0, "Runeclaw Bear", true);
    assert_ne!(again, bear, "400.7: a new object");
}

/// CR: 101.4, 609.3, 701.9a, 701.21a
#[test]
fn smallpox_hits_each_player() {
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp", "Swamp", "Runeclaw Bear"], hand: vec!["Smallpox"], ..Spec::default() },
        Spec { battlefield: vec!["Island", "Elite Vanguard"], ..Spec::default() },
    );
    let hands_before: Vec<usize> = (0..2).map(|p| d.game.view(Audience::Omniscient).players[p].hand.len()).collect();
    d.cast(P0, "Smallpox", &[], vec![]);
    // Answer every choice with the first option.
    for _ in 0..50 {
        if d.game.stack_len() == 0 {
            break;
        }
        match d.pending() {
            DecisionKind::ChooseObject { from, .. } => d.answer(Response::Object(from[0])),
            _ => d.answer(Response::Pass),
        }
    }
    assert_eq!((d.game.life(P0), d.game.life(P1)), (19, 19));
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[0].hand.len(), hands_before[0] - 2, "Smallpox cast, one card discarded");
    assert_eq!(v.players[1].hand.len(), hands_before[1] - 1);
    // One creature and one land each: P0 keeps its second Swamp; P1 had one of each.
    assert_eq!(battlefield_of(&d, P0), vec!["Swamp"]);
    assert!(battlefield_of(&d, P1).is_empty());
}

/// CR: 701.23, 701.23b
#[test]
fn doubling_chant_finds_a_creature_with_the_same_name() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Forest"; 6].into_iter().chain(["Runeclaw Bear"]).collect(),
            hand: vec!["Doubling Chant"],
            library: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Doubling Chant", &[], vec![]);
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    match d.pending() {
        DecisionKind::ChooseObject { from, can_stop: true, .. } => d.answer(Response::Object(from[0])),
        other => panic!("expected the search: {other:?}"),
    }
    resolve_all(&mut d);
    assert_eq!(battlefield_of(&d, P0).iter().filter(|n| *n == "Runeclaw Bear").count(), 2);
}
