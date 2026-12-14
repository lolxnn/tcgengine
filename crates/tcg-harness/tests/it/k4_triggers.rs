//! K4 exit scenarios, part 2: triggered abilities (arch: engine.triggers.model). Expected results are the stress
//! catalog's traces, confirmed by rulings.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn library(d: &Driver, p: PlayerId) -> u32 {
    d.game.view(Audience::Omniscient).players[p.0 as usize].library
}

fn graveyard(d: &Driver, p: PlayerId) -> usize {
    d.game.view(Audience::Omniscient).players[p.0 as usize].graveyard.len()
}

/// P0 passes; P1 Shocks P0's creature.
fn shock_creature(d: &mut Driver, name: &str) {
    let target = d.find(P0, name, true);
    d.answer(Response::Pass);
    d.cast(P1, "Shock", &[TargetChoice::Object(target)], vec![]);
    d.pass_until(|g| g.stack_len() == 0 || pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
}

/// Goblin Arsonist, Rest in Peace rulings (C11).
/// CR: 603.6c, 603.10a, 603.3d, 700.4, 614.6
#[test]
fn goblin_arsonist_dies_but_not_into_exile() {
    let mut d = scenario(
        Spec { battlefield: vec!["Goblin Arsonist"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    shock_creature(&mut d, "Goblin Arsonist");
    // Look-back: it triggers from the graveyard; its controller chooses the target now.
    assert!(matches!(d.pending(), DecisionKind::ChooseTarget { .. }));
    assert_eq!(d.decider(), P0);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    assert_eq!(d.game.life(P1), 19);
    // Under Rest in Peace it's exiled instead: it didn't die, nothing triggers.
    let mut d = scenario(
        Spec { battlefield: vec!["Goblin Arsonist"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain", "Rest in Peace"], hand: vec!["Shock"], ..Spec::default() },
    );
    shock_creature(&mut d, "Goblin Arsonist");
    assert_eq!(d.game.stack_len(), 0);
    assert_eq!(graveyard(&d, P0), 0);
    assert_eq!(d.game.life(P1), 20);
}

/// Rest in Peace: "When this enters, exile all graveyards."
/// CR: 603.6a, 603.3
#[test]
fn rest_in_peace_exiles_all_graveyards() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Plains", "Plains"],
            hand: vec!["Rest in Peace"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec { graveyard: vec!["Runeclaw Bear", "Shock"], ..Spec::default() },
    );
    d.cast(P0, "Rest in Peace", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0 && g.battlefield_len() == 3);
    // The trigger went on the stack; let it resolve.
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!((graveyard(&d, P0), graveyard(&d, P1)), (0, 0));
}

/// Morbid Opportunist rulings; Wrath of God (C13).
/// CR: 603.10a, 603.2c, 700.4
#[test]
fn morbid_opportunist_triggers_once_for_a_wrath() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Morbid Opportunist", "Runeclaw Bear", "Plains", "Plains", "Plains", "Plains"],
            hand: vec!["Wrath of God"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear", "Runeclaw Bear"], ..Spec::default() },
    );
    let l = library(&d, P0);
    d.cast(P0, "Wrath of God", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0 && g.battlefield_len() == 4);
    d.pass_until(|g| g.stack_len() == 0);
    // It died too, but leaves-the-battlefield abilities look back: one draw for the batch.
    assert_eq!(library(&d, P0), l - 1);
}

/// Panharmonicon, Torpor Orb rulings; Gravedigger (C29).
/// CR: 603.2d, 603.3b, 603.6a
#[test]
fn panharmonicon_doubles_and_torpor_orb_suppresses() {
    let setup = |p1: Vec<&'static str>| {
        scenario(
            Spec {
                battlefield: vec!["Panharmonicon", "Swamp", "Swamp", "Swamp", "Swamp"],
                hand: vec!["Gravedigger"],
                graveyard: vec!["Runeclaw Bear", "Siege Mastodon"],
                ..Spec::default()
            },
            Spec { battlefield: p1, ..Spec::default() },
        )
    };
    let mut d = setup(vec![]);
    d.cast(P0, "Gravedigger", &[], vec![]);
    d.pass_until(|g| !pending(g, |k| matches!(k, DecisionKind::Priority)));
    // Two instances: P0 orders them, then targets each.
    assert!(matches!(d.pending(), DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { .. }, .. }));
    d.answer(Response::Number(0));
    for i in 0..2 {
        d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
        let DecisionKind::ChooseTarget { among, .. } = d.pending() else { unreachable!() };
        assert_eq!(among.len(), 2);
        d.answer(Response::Target(among[i]));
    }
    for _ in 0..2 {
        d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
        d.answer(Response::Bool(true));
    }
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(graveyard(&d, P0), 0, "both creature cards returned");
    // Torpor Orb: creatures entering don't cause abilities to trigger (suppression first).
    let mut d = setup(vec!["Torpor Orb"]);
    d.cast(P0, "Gravedigger", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(pending(&d.game, |k| matches!(k, DecisionKind::Priority)));
    assert_eq!(graveyard(&d, P0), 2);
}

/// Sylvan Library rulings (C24).
/// CR: 603.6, 119.4, 121.2
#[test]
fn sylvan_library_draws_and_puts_back() {
    let mut d = scenario(Spec { battlefield: vec!["Sylvan Library"], ..Spec::default() }, Spec::default());
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::Draw));
    let l = library(&d, P0);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true)); // draw two additional cards
    // Choose two cards drawn this turn (three are eligible).
    for _ in 0..2 {
        let DecisionKind::ChooseObject { from, .. } = d.pending() else { panic!("{:?}", d.pending()) };
        assert!(from.len() >= 2);
        d.answer(Response::Object(from[0]));
    }
    // First: pay 4 life. Second: put it back.
    d.answer(Response::Bool(true));
    d.pay(vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(false));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 16);
    // `l` was read after the turn's draw (504.1 happens before the trigger goes on the stack).
    assert_eq!(l - library(&d, P0), 1, "drew two more, put one back");
}
