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
