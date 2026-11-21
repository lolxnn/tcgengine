//! The duplicated-path audit (2026-11-21): a rules event produced by two code paths where one
//! lost a property of the other. Each test is a suspect from the audit, confirmed or refuted.

use tcg_harness::{P0, P1, Spec};
use tcg_kernel::{Audience, DecisionKind, Options, Response};

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

fn legal(d: &tcg_harness::Driver) -> Vec<Response> {
    let mut v = Vec::new();
    d.game.legal(&mut v);
    v
}

fn settle(d: &mut tcg_harness::Driver) {
    for _ in 0..40 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            Some(DecisionKind::Priority) | None => break,
            _ => {
                let l = legal(d);
                let r = l.iter().find(|r| matches!(r, Response::Object(_))).cloned().unwrap_or_else(|| l[0].clone());
                d.answer(r);
            }
        }
    }
}

/// S1. 111.1, 614.1c: a token enters the battlefield, so "creatures enter tapped" applies to it.
/// CR: 111.1, 614.1c
#[test]
fn token_gets_enters_replacements() {
    let src = r#"(card "Slow Entry" (cost {0}) (types enchantment)
  (static (replace (enters h creature) (modify tapped))))
(card "Make Token" (cost {0}) (types sorcery)
  (spell (create-tokens 1 (token "Soldier" (types creature) (subtypes soldier) (pt 1 1)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Slow Entry"], hand: vec!["Make Token"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Make Token", &[], vec![]);
    settle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    let t = v.battlefield.iter().find(|o| o.token).expect("the token");
    assert!(t.tapped, "the token entered tapped");
}

/// S3. 701.26a: only an untapped permanent can be tapped: tapping a tapped creature doesn't
/// make it "become tapped" again.
/// CR: 701.26a
#[test]
fn tapping_a_tapped_permanent_does_nothing() {
    let src = r#"(card "Tap Watcher" (cost {0}) (types enchantment)
  (triggered (becomes-tapped x creature) (gain-life you 1)))
(card "Tap All" (cost {0}) (types sorcery)
  (spell (for-each c (permanents creature) (tap c))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Tap Watcher", "Runeclaw Bear"], hand: vec!["Tap All", "Tap All"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Tap All", &[], vec![]);
    settle(&mut d);
    assert_eq!(d.game.life(P0), 21);
    d.cast(P0, "Tap All", &[], vec![]);
    settle(&mut d);
    assert_eq!(d.game.life(P0), 21, "already tapped: no second 'becomes tapped'");
}

/// S4. 305.6, 602.5: a basic land's mana ability is an activated ability; "can't activate"
/// stops it.
/// CR: 305.6, 602.5
#[test]
fn intrinsic_mana_ability_obeys_cant_activate() {
    let src = r#"(card "Land Lock" (cost {0}) (types enchantment)
  (static (affect (permanents land) (cant-activate))))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Land Lock", "Mountain"], ..Spec::default() },
        Spec::default(),
    );
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::ActivateMana { .. })), "{:?}", legal(&d));
}

/// S7. 104.2b and "your opponents can't win the game": a player who can't win doesn't, and nobody
/// loses for it.
/// CR: 104.2b
#[test]
fn cant_win_is_obeyed() {
    let src = r#"(card "Angel Lock" (cost {0}) (types enchantment)
  (static (forbid (wins-game p (opponents)))))
(card "I Win" (cost {0}) (types sorcery) (spell (win-game you)))"#;
    let sides = vec![
        Spec { hand: vec!["I Win"], ..Spec::default() },
        Spec { battlefield: vec!["Angel Lock"], ..Spec::default() },
        Spec::default(),
    ];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    d.cast(P0, "I Win", &[], vec![]);
    settle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.players.iter().all(|p| !p.lost), "P0 can't win, so no one loses");
    let _ = P1;
}

/// S8. 119.8: while a player's life total can't change, a cost that involves paying life can't be
/// paid.
/// CR: 119.8
#[test]
fn life_cost_unpayable_when_life_cant_change() {
    let src = r#"(card "Life Lock" (cost {0}) (types enchantment)
  (static (affect you (life-cant-change))))
(card "Life Engine" (cost {0}) (types artifact)
  (activated (cost (pay-life 2)) (draw you 1)))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Life Lock", "Life Engine"], ..Spec::default() },
        Spec::default(),
    );
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { .. })), "{:?}", legal(&d));
}

/// S1. 306.5b, 614.1c: a token copy of a planeswalker enters with its loyalty; "creatures enter
/// with an additional +1/+1 counter" applies to tokens.
/// CR: 306.5b, 614.1c, 111.1
#[test]
fn tokens_enter_like_everything_else() {
    let src = r#"(card "Walker" (cost {0}) (types planeswalker) (loyalty 3))
(card "Copy Walker" (cost {0}) (types sorcery)
  (spell (for-each w (permanents planeswalker) (create-token-copy w))))
(card "Extra Counter" (cost {0}) (types enchantment)
  (static (replace (enters h creature) (modify (with-counters +1/+1 1)))))
(card "Make Token" (cost {0}) (types sorcery)
  (spell (create-tokens 1 (token "Soldier" (types creature) (subtypes soldier) (pt 1 1)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Extra Counter"],
            hand: vec!["Walker", "Copy Walker", "Make Token"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Walker", &[], vec![]);
    settle(&mut d);
    d.cast(P0, "Copy Walker", &[], vec![]);
    settle(&mut d);
    d.cast(P0, "Make Token", &[], vec![]);
    settle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    let walker_token = v.battlefield.iter().find(|o| o.token && d.game.chars(o.id).is_some_and(|c| c.name == "Walker"));
    assert!(
        walker_token.is_some_and(|o| o.counters.iter().any(|(k, n)| k == "loyalty" && *n == 3)),
        "the copy survived with 3 loyalty"
    );
    let soldier =
        v.battlefield.iter().find(|o| o.token && d.game.chars(o.id).is_some_and(|c| c.name == "Soldier")).unwrap();
    assert_eq!(d.game.chars(soldier.id).unwrap().power, Some(2), "1/1 plus the counter");
}

/// Firing coverage flagged Shrine of Boundless Growth's upkeep trigger: never fired in 20 games.
#[test]
fn shrine_upkeep_trigger_fires() {
    let mut d = tcg_harness::scenario(
        Spec { battlefield: vec!["Shrine of Boundless Growth"], ..Spec::default() },
        Spec::default(),
    );
    let shrine = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Shrine of Boundless Growth"))
        .unwrap();
    let t0 = d.game.view(Audience::Omniscient).turn;
    d.pass_until(|g| g.view(Audience::Omniscient).turn == t0 + 2 && g.step() == Some(tcg_kernel::Step::Draw));
    let v = d.game.view(Audience::Omniscient);
    let counters: u32 =
        v.battlefield.iter().find(|o| o.id == shrine).map_or(0, |o| o.counters.iter().map(|c| c.1).sum());
    assert!(counters >= 1, "an upkeep passed: a charge counter ({counters})");
}

/// Firing coverage flagged Nim Deathmantle's "whenever a nontoken creature is put into your
/// graveyard from the battlefield": never fired in 40 games.
#[test]
fn nim_deathmantle_dies_trigger_fires() {
    let src = r#"(card "Kill All" (cost {0}) (types sorcery) (spell (for-each c (permanents creature) (destroy c))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Nim Deathmantle", "Runeclaw Bear"], hand: vec!["Kill All"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Kill All", &[], vec![]);
    let mut asked = false;
    for _ in 0..40 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            Some(DecisionKind::Priority) | None => break,
            Some(k) => {
                asked = true;
                let _ = k;
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    let triggered = d.game.log().iter().any(|e| matches!(e.env.event, tcg_kernel::Event::AbilityTriggered { .. }));
    assert!(triggered, "the Bear died: Nim Deathmantle triggers (asked: {asked})");
}
