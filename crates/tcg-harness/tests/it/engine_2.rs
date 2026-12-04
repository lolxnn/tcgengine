//! Engine fixes of 2026-12-04: cards put on a library's top or bottom together are arranged by
//! their owner (401.4); turn history of a player who left the game (800.4i).

use tcg_harness::{Driver, P0, P1, P2, Spec, scenario_n, scenario_with_n};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn hand(d: &Driver, p: PlayerId) -> Vec<ObjectId> {
    d.game.view(Audience::Omniscient).players[p.0 as usize].hand.iter().map(|o| o.id).collect()
}

/// The object `o` became when it moved (400.7).
fn became(d: &Driver, o: ObjectId) -> ObjectId {
    d.game
        .events(Audience::Omniscient)
        .iter()
        .find_map(|e| match e {
            Event::Move { object, new: Some(n), .. } if *object == o => Some(*n),
            _ => None,
        })
        .unwrap_or_else(|| panic!("{o:?} didn't move"))
}

/// The pending order question: who is asked, which end, and among what.
fn order_question(d: &Driver) -> Option<(PlayerId, Option<bool>, Vec<ObjectId>)> {
    let p = d.game.pending()?;
    match &p.kind {
        DecisionKind::ChooseObject { reason: Reason::Order { bottom }, from, .. } => {
            Some((p.decider, *bottom, from.clone()))
        }
        _ => None,
    }
}

const TUCK: &str = r#"
(card "Test Tuck" (cost {0}) (types sorcery)
  (spell (move (cards-in (players) hand) :to library :position bottom)))
(card "Test Tuck Ordered" (cost {0}) (types sorcery)
  (spell
    (choose cs (cards-in you hand) :by you :count (count (cards-in you hand)) :in-order)
    (move cs :to library :position bottom)))"#;

/// Cards put on the bottom of their libraries together: each owner arranges theirs, in APNAP order;
/// the last card of a library is placed without a question. Before: no question, the effect's order.
/// CR: 401.4, 101.4
#[test]
fn owners_arrange_cards_put_on_the_bottom_together() {
    let lib = || Some(vec!["Plains"; 30]);
    let mut d = scenario_with_n(
        cards(TUCK),
        vec![
            Spec { hand: vec!["Test Tuck", "Forest", "Island", "Mountain"], library: lib(), ..Spec::default() },
            Spec { hand: vec!["Swamp", "Forest"], library: lib(), ..Spec::default() },
        ],
        Options::default(),
    );
    let mine: Vec<ObjectId> = hand(&d, P0);
    let theirs: Vec<ObjectId> = hand(&d, P1);
    d.cast(P0, "Test Tuck", &[], vec![]);
    let mine: Vec<ObjectId> = mine.into_iter().filter(|o| hand(&d, P0).contains(o)).collect();
    d.pass_until(|g| g.stack_len() == 0 || g.pending().is_some_and(|p| !matches!(p.kind, DecisionKind::Priority)));
    // P0 first (APNAP), one card at a time, until one is left.
    let mut chosen = Vec::new();
    for left in (2..=mine.len()).rev() {
        let (who, bottom, from) = order_question(&d).expect("the owner is asked the order");
        assert_eq!((who, bottom, from.len()), (P0, Some(true), left));
        // The reverse of the effect's order.
        let pick = *from.last().unwrap();
        chosen.push(pick);
        d.answer(Response::Object(pick));
    }
    for left in (2..=theirs.len()).rev() {
        let (who, _, from) = order_question(&d).expect("the other owner is asked too");
        assert_eq!((who, from.len()), (P1, left));
        d.answer(Response::Object(from[0]));
    }
    assert!(order_question(&d).is_none(), "nothing more to arrange");
    d.pass_until(|g| g.stack_len() == 0);
    let last: Vec<ObjectId> = mine.iter().copied().filter(|o| !chosen.contains(o)).collect();
    chosen.extend(last);
    // Each is put after the previous one: the first chosen ends innermost, the last at the bottom.
    let lib0 = d.game.library(P0).to_vec();
    let at: Vec<usize> =
        chosen.iter().map(|&o| lib0.iter().position(|&x| x == became(&d, o)).expect("in the library")).collect();
    let expect: Vec<usize> = (0..chosen.len()).rev().collect();
    assert_eq!(at, expect, "in the chosen order, from the bottom");
    assert!(hand(&d, P1).is_empty() && hand(&d, P0).is_empty(), "every hand went to its owner's library");
}

/// An order already chosen (`choose … :in-order`) is kept: the player isn't asked twice.
/// CR: 401.4
#[test]
fn an_ordered_choice_is_not_asked_again() {
    let mut d = scenario_with_n(
        cards(TUCK),
        vec![
            Spec { hand: vec!["Test Tuck Ordered", "Forest", "Island", "Mountain"], ..Spec::default() },
            Spec::default(),
        ],
        Options::default(),
    );
    d.cast(P0, "Test Tuck Ordered", &[], vec![]);
    let n = hand(&d, P0).len();
    let mut asked = 0;
    for _ in 0..200 {
        if d.game.stack_len() == 0 && matches!(d.pending(), DecisionKind::Priority) {
            break;
        }
        match d.pending() {
            DecisionKind::ChooseObject { from, .. } => {
                asked += 1;
                d.answer(Response::Object(from[0]));
            }
            _ => d.answer(Response::Pass),
        }
    }
    assert_eq!(asked, n, "one question per card, by the ordered choice only");
}

/// 800.4i, ruling (Theater of Horrors, 2019-01-25): an opponent who lost life this turn and then
/// left the game still counts. Life lost by them is counted by "life your opponents have lost this
/// turn" (Bloodsoaked Insight) too; the number of opponents counts only those still in the game.
/// CR: 800.4i, 800.4a
#[test]
fn life_lost_by_an_opponent_who_left_still_counts() {
    let mut d = scenario_n(
        vec![
            Spec {
                battlefield: vec!["Mountain", "Mountain", "Swamp", "Swamp", "Swamp", "Swamp", "Theater of Horrors"],
                hand: vec!["Lightning Bolt", "Bloodsoaked Insight"],
                library: Some(vec!["Shock"; 30]),
                ..Spec::default()
            },
            Spec::default(),
            Spec::default(),
        ],
        Options::default(),
    );
    // Theater exiled the top card of P0's library at the beginning of the upkeep.
    let exiled: Vec<ObjectId> = d.game.view(Audience::Omniscient).exile.iter().map(|o| o.id).collect();
    assert_eq!(exiled.len(), 1, "Theater exiled a card");
    let insight = d.find(P0, "Bloodsoaked Insight", false);
    assert!(!legal(&d).contains(&Response::Cast(exiled[0])), "no opponent lost life yet");
    assert!(!legal(&d).contains(&Response::Cast(insight)), "{{5}}{{B/R}}{{B/R}} with four Swamps");
    d.cast(P0, "Lightning Bolt", &[TargetChoice::Player(P2)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.game.concede(P2).unwrap();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
    assert!(d.game.view(Audience::Omniscient).players[2].lost);
    let l = legal(&d);
    assert!(l.contains(&Response::Cast(exiled[0])), "the opponent who left lost life this turn");
    assert!(l.contains(&Response::Cast(insight)), "3 less: {{2}}{{B/R}}{{B/R}} with four Swamps");
}

/// "If an opponent lost 2 or more life this turn" (`some-player` over the opponents around turn
/// history): an opponent who lost the life and then left the game counts (800.4i; Theater of
/// Horrors' ruling, 2019-01-25). One who left counts only for what they did: "if an opponent has
/// N or less life" isn't about them. Before: the player who left wasn't among the opponents.
/// CR: 800.4i
#[test]
fn some_opponent_who_left_still_lost_life_this_turn() {
    let quests = |leave: bool| {
        let mut d = scenario_n(
            vec![
                Spec {
                    battlefield: vec!["Mountain", "Bloodchief Ascension"],
                    hand: vec!["Lightning Bolt"],
                    ..Spec::default()
                },
                Spec::default(),
                Spec::default(),
            ],
            Options::default(),
        );
        d.cast(P0, "Lightning Bolt", &[TargetChoice::Player(P2)], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        if leave {
            d.game.concede(P2).unwrap();
        }
        for _ in 0..500 {
            if d.game.turn_number() > 1 {
                break;
            }
            let r = match d.pending() {
                DecisionKind::YesNo { .. } => Response::Bool(true),
                DecisionKind::Priority => Response::Pass,
                _ => legal(&d)[0].clone(),
            };
            d.answer(r);
        }
        let v = d.game.view(Audience::Omniscient);
        let a = d.find(P0, "Bloodchief Ascension", true);
        v.battlefield.iter().find(|o| o.id == a).map_or(0, |o| o.counters.iter().map(|c| c.1).sum::<u32>())
    };
    assert_eq!(quests(false), 1, "an opponent lost 3 life");
    assert_eq!(quests(true), 1, "and then left the game: they still lost it this turn");
    // What a player who left is now doesn't count.
    let src = r#"(card "Test Low" (cost {0}) (types instant)
      (spell (if (some-player q (opponents) (<= (life q) 17)) (gain-life you 5))))"#;
    let mut d = scenario_with_n(
        cards(src),
        vec![
            Spec { battlefield: vec!["Mountain"], hand: vec!["Lightning Bolt", "Test Low"], ..Spec::default() },
            Spec::default(),
            Spec::default(),
        ],
        Options::default(),
    );
    d.cast(P0, "Lightning Bolt", &[TargetChoice::Player(P2)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.game.concede(P2).unwrap();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
    d.cast(P0, "Test Low", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 20, "the player who left at 17 life is no opponent with 17 or less");
}
