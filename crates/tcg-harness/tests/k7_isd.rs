//! Innistrad: double-faced cards (712), transforming (701.27), last turn's history.

use tcg_harness::{P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn main_of(d: &mut tcg_harness::Driver, p: PlayerId) {
    d.pass_until(|g| {
        g.active_player() == p
            && g.step() == Some(Step::PrecombatMain)
            && g.stack_len() == 0
            && g.pending().is_some_and(|x| x.decider == p && matches!(x.kind, DecisionKind::Priority))
    });
}

/// A werewolf transforms at an upkeep after a turn with no spells, and back after a turn in
/// which a player cast two; it stays the same object, with the front face's mana value.
/// CR: 701.27a, 701.27c, 712.6c, 712.6d, 613.7g
#[test]
fn werewolf_transforms_and_back() {
    let mut d = scenario(
        Spec { battlefield: vec!["Gatstaf Shepherd"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain", "Mountain"], hand: vec!["Shock", "Shock"], ..Spec::default() },
    );
    let wolf = d.find(P0, "Gatstaf Shepherd", true);
    main_of(&mut d, P1);
    let c = d.game.chars(wolf).expect("the same object");
    assert_eq!((c.name.as_str(), c.power, c.toughness), ("Gatstaf Howler", Some(3), Some(3)));
    assert!(c.has("intimidate"));
    assert_eq!(c.mana_value, 2, "the front face's mana value");
    d.cast(P1, "Shock", &[TargetChoice::Player(P0)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P1, "Shock", &[TargetChoice::Player(P0)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    main_of(&mut d, P0);
    let c = d.game.chars(wolf).expect("the same object");
    assert_eq!((c.name.as_str(), c.power), ("Gatstaf Shepherd", Some(2)), "two spells last turn: back");
}

/// Delver of Secrets: reveal an instant on top of the library, transform.
/// CR: 701.27, 712.6d
#[test]
fn delver_transforms() {
    let mut d = scenario(
        Spec { battlefield: vec!["Delver of Secrets"], library: Some(vec!["Shock"; 30]), ..Spec::default() },
        Spec::default(),
    );
    let delver = d.find(P0, "Delver of Secrets", true);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(delver).expect("delver");
    assert_eq!((c.name.as_str(), c.power, c.toughness), ("Insectile Aberration", Some(3), Some(2)));
    assert!(c.has("flying"));
}
