//! K4 exit scenarios, part 3a: durations and links (arch: engine.events.pipeline). Expected results are the stress
//! catalog's traces, confirmed by rulings.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn controller_of(d: &Driver, name: &str) -> Option<PlayerId> {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield
        .iter()
        .find(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == name))
        .map(|o| o.controller)
}

/// Target the first object offered whose card has this name.
fn target_named(d: &mut Driver, name: &str) {
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    let DecisionKind::ChooseTarget { among, .. } = d.pending() else { unreachable!() };
    let v = d.game.view(Audience::Omniscient);
    let t = *among
        .iter()
        .find(|t| match t {
            TargetChoice::Object(o) => v
                .battlefield
                .iter()
                .chain(v.players.iter().flat_map(|p| p.graveyard.iter()))
                .any(|x| x.id == *o && x.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == name)),
            _ => false,
        })
        .unwrap_or_else(|| panic!("no {name} among {among:?}"));
    d.answer(Response::Target(t));
}

/// Banishing Light rulings (C34).
/// CR: 610.3, 610.3c
#[test]
fn banishing_light_returns_what_it_exiled() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains", "Plains", "Plains"], hand: vec!["Banishing Light"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Forest", "Forest"], hand: vec!["Naturalize"], ..Spec::default() },
    );
    d.cast(P0, "Banishing Light", &[], vec![]);
    target_named(&mut d, "Runeclaw Bear");
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(controller_of(&d, "Runeclaw Bear"), None, "exiled");
    d.answer(Response::Pass);
    let light = d.find(P0, "Banishing Light", true);
    d.cast(P1, "Naturalize", &[TargetChoice::Object(light)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(controller_of(&d, "Runeclaw Bear"), Some(P1), "returned under its owner's control");
}

/// Act of Treason.
/// CR: 613.1b, 302.6, 702.10b, 514.2
#[test]
fn act_of_treason_until_end_of_turn_with_haste() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain", "Mountain", "Mountain"], hand: vec!["Act of Treason"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.cast(P0, "Act of Treason", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(controller_of(&d, "Runeclaw Bear"), Some(P0));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P1), 18, "haste: it could attack");
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(controller_of(&d, "Runeclaw Bear"), Some(P1));
}

/// Old Man of the Sea rulings (C32).
/// CR: 611.2b, 502.3, 614.1
#[test]
fn old_man_of_the_sea_holds_while_tapped() {
    let start = || {
        let mut d = scenario(
            Spec { battlefield: vec!["Old Man of the Sea"], ..Spec::default() },
            Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
        );
        let old = d.find(P0, "Old Man of the Sea", true);
        d.activate(old);
        target_named(&mut d, "Runeclaw Bear"); // 601.2c targets, then 601.2h costs
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        assert_eq!(controller_of(&d, "Runeclaw Bear"), Some(P0));
        d.pass_until(|g| g.turn_number() == 3 && pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
        d
    };
    // Choose not to untap it: control stays.
    let mut d = start();
    d.answer(Response::Bool(true));
    d.pass_until(|g| g.step() == Some(Step::PrecombatMain));
    assert_eq!(controller_of(&d, "Runeclaw Bear"), Some(P0));
    // Untap it: the duration ends, for good.
    let mut d = start();
    d.answer(Response::Bool(false));
    d.pass_until(|g| g.step() == Some(Step::PrecombatMain));
    assert_eq!(controller_of(&d, "Runeclaw Bear"), Some(P1));
}

/// Willbreaker rulings (C33).
/// CR: 603.2, 115, 611.2b
#[test]
fn willbreaker_takes_targets_while_you_control_it() {
    let mut d = scenario(
        Spec { battlefield: vec!["Willbreaker", "Mountain"], hand: vec!["Shock"], ..Spec::default() },
        Spec {
            battlefield: vec!["Siege Mastodon", "Mountain", "Furnace of Rath"],
            hand: vec!["Shock"],
            ..Spec::default()
        },
    );
    let mastodon = d.find(P1, "Siege Mastodon", true);
    d.cast(P0, "Shock", &[TargetChoice::Object(mastodon)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(controller_of(&d, "Siege Mastodon"), Some(P0), "taken when it became the target");
    d.answer(Response::Pass);
    let wb = d.find(P0, "Willbreaker", true);
    d.cast(P1, "Shock", &[TargetChoice::Object(wb)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(controller_of(&d, "Willbreaker"), None, "died");
    assert_eq!(controller_of(&d, "Siege Mastodon"), Some(P1), "control ends with Willbreaker");
}

/// Roil Elemental rulings (C33).
/// CR: 603.6a, 611.2b
#[test]
fn roil_elemental_landfall() {
    let mut d = scenario(
        Spec { battlefield: vec!["Roil Elemental"], hand: vec!["Island"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let island = d.find(P0, "Island", false);
    d.answer(Response::PlayLand(island));
    target_named(&mut d, "Runeclaw Bear");
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    assert_eq!(controller_of(&d, "Runeclaw Bear"), Some(P0));
}

/// A "for as long as" duration that is false while the spell is on the stack and begins during
/// its resolution applies: Aquitect's Will puts the flood counter on, then the land is an Island.
/// CR: 611.2b
#[test]
fn a_while_duration_begun_during_resolution_applies() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island", "Mountain"], hand: vec!["Aquitect's Will"], ..Spec::default() },
        Spec::default(),
    );
    let mountain = d.find(P0, "Mountain", true);
    d.cast(P0, "Aquitect's Will", &[TargetChoice::Object(mountain)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(mountain).unwrap();
    assert!(c.subtypes.iter().any(|s| s == "island"), "{:?}", c.subtypes);
}
