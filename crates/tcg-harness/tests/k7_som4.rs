//! Scars of Mirrodin, last gaps: face-down exile, …

use tcg_harness::{P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

/// Exiled face down: no characteristics, hidden from the opponent, known to the player who
/// looked; turned face up when Clone Shell dies, and a creature card comes back.
/// CR: 406.3, 406.3a, 708.2
#[test]
fn face_down_exile_and_turning_face_up() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain"; 6],
            hand: vec!["Clone Shell", "Shock"],
            library: Some(vec!["Runeclaw Bear"; 30]),
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Clone Shell", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. })));
    let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
    d.answer(Response::Object(from[0]));
    // The other three: their order on the bottom.
    while pending(&d.game, |k| matches!(k, DecisionKind::ChooseObject { .. })) {
        let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
        d.answer(Response::Object(from[0]));
    }
    d.pass_until(|g| g.stack_len() == 0);
    let exiled = |a: Audience, d: &tcg_harness::Driver| d.game.view(a).exile.first().cloned().expect("an exiled card");
    let mine = exiled(Audience::Player(P0), &d);
    let theirs = exiled(Audience::Player(P1), &d);
    assert!(mine.card.is_some(), "the player who looked knows it (406.3)");
    assert!(theirs.card.is_none(), "face down: hidden from the opponent");
    assert!(d.game.chars(mine.id).is_some_and(|c| c.name.is_empty() && c.types.is_empty()), "no characteristics");
    let shell = d.find(P0, "Clone Shell", true);
    d.cast(P0, "Shock", &[TargetChoice::Object(shell)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.exile.is_empty(), "turned face up and put onto the battlefield");
    assert!(
        v.battlefield
            .iter()
            .any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear" && c.controller == P0)),
        "the creature card comes back under its controller"
    );
}

fn my_main(d: &mut tcg_harness::Driver) {
    d.pass_until(|g| {
        g.active_player() == P0
            && g.step() == Some(Step::PrecombatMain)
            && g.stack_len() == 0
            && g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority))
    });
}

fn activate_loyalty(d: &mut tcg_harness::Driver, pw: ObjectId, index: u16) {
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let r = legal
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, ability, .. } if *source == pw && *ability == index))
        .expect("available");
    d.answer(r);
}

/// An emblem: an object in the command zone whose abilities work from there; Koth's grants
/// Mountains a damage ability.
/// CR: 114.1, 114.4, 606
#[test]
fn emblem_in_the_command_zone() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain"; 4], hand: vec!["Koth of the Hammer"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Koth of the Hammer", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let koth = d.find(P0, "Koth of the Hammer", true);
    let mountain = d.find(P0, "Mountain", true);
    for _ in 0..2 {
        activate_loyalty(&mut d, koth, 0);
        d.answer(Response::Target(TargetChoice::Object(mountain)));
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        // To the next turn of Koth's controller.
        d.pass_until(|g| g.active_player() == P1);
        my_main(&mut d);
    }
    activate_loyalty(&mut d, koth, 2);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).command.len(), 1, "an emblem in the command zone");
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let ping = legal
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == mountain))
        .expect("Mountains have the emblem's ability");
    d.answer(ping);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 19);
}

/// "Creatures can't be blocked this turn."
/// CR: 611.2c
#[test]
fn creatures_cant_be_blocked_this_turn() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear"], vec!["Plains"; 3], vec!["Island"; 2]].concat(),
            hand: vec!["Venser, the Sojourner"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    d.cast(P0, "Venser, the Sojourner", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let venser = d.find(P0, "Venser, the Sojourner", true);
    activate_loyalty(&mut d, venser, 1);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    if legal.contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| matches!(g.step(), Some(Step::DeclareBlockers | Step::CombatDamage | Step::EndOfCombat)));
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(!legal.iter().any(|r| matches!(r, Response::Block { .. })), "no blocks possible");
}

/// "Prevent the next 2 damage": a shield, used up across damage events.
/// CR: 615.7
#[test]
fn prevention_shield_keeps_its_remainder() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Abuna Acolyte", "Rusted Sentinel"], vec!["Mountain"; 3]].concat(),
            hand: vec!["Arc Trail", "Shock"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let acolyte = d.find(P0, "Abuna Acolyte", true);
    let sentinel = d.find(P0, "Rusted Sentinel", true);
    let shield = {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        legal
            .into_iter()
            .find(|r| matches!(r, Response::Activate { source, ability: 1, .. } if *source == acolyte))
            .expect("the 2-damage shield")
    };
    d.answer(shield);
    d.answer(Response::Target(TargetChoice::Object(sentinel)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    // Arc Trail: 2 to the opponent, 1 to the Sentinel (prevented; 1 left).
    d.cast(P0, "Arc Trail", &[TargetChoice::Player(P1), TargetChoice::Object(sentinel)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let damage = |d: &tcg_harness::Driver| {
        d.game.view(Audience::Omniscient).battlefield.iter().find(|o| o.id == sentinel).map(|o| o.damage)
    };
    assert_eq!(damage(&d), Some(0));
    // Shock: 2 to the Sentinel, 1 prevented, 1 dealt.
    d.cast(P0, "Shock", &[TargetChoice::Object(sentinel)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(damage(&d), Some(1), "the shield had 1 left");
}

fn legal_now(d: &tcg_harness::Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

/// Activate every mana ability of these sources, then spend what's offered until paid.
fn pay_with(d: &mut tcg_harness::Driver, sources: &[ObjectId]) {
    for &s in sources {
        let r = legal_now(d)
            .into_iter()
            .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == s))
            .unwrap_or_else(|| panic!("{s:?} has a mana ability: {:?}", legal_now(d)));
        d.answer(r);
        // A cost to choose (tap an untapped creature): the first offered.
        loop {
            match d.pending() {
                DecisionKind::ChooseObject { from, .. } => d.answer(Response::Object(from[0])),
                DecisionKind::Pay { .. } => {
                    // The spell's own payment: the mana abilities are done.
                    let Some(r) = legal_now(d).into_iter().find(|r| matches!(r, Response::PayPart(_))) else {
                        return;
                    };
                    d.answer(r);
                }
                _ => break,
            }
        }
    }
    if pending(&d.game, |k| matches!(k, DecisionKind::ManaAbilities)) {
        d.answer(Response::Done);
    }
}

/// "Spend this mana only to cast Myr spells": offered for a Myr, not for another artifact.
/// CR: 106.6
#[test]
fn restricted_mana() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Myr Reservoir", "Mountain", "Mountain"],
            hand: vec!["Rusted Sentinel", "Iron Myr"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let reservoir = d.find(P0, "Myr Reservoir", true);
    let m: Vec<ObjectId> = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Mountain"))
        .map(|o| o.id)
        .collect();
    let sentinel = d.find(P0, "Rusted Sentinel", false);
    d.answer(Response::Cast(sentinel));
    pay_with(&mut d, &[reservoir, m[0], m[1]]);
    let spend: Vec<Response> = legal_now(&d).into_iter().filter(|r| matches!(r, Response::Spend(_))).collect();
    assert_eq!(spend, vec![Response::Spend(3)], "only the red mana for a non-Myr artifact");
    d.answer(Response::Cancel);
    let myr = d.find(P0, "Iron Myr", false);
    d.answer(Response::Cast(myr));
    // Cancelling rolled the payment back (601.2, 734): the sources are untapped again.
    pay_with(&mut d, &[reservoir, m[0]]);
    while pending(&d.game, |k| matches!(k, DecisionKind::Pay { .. })) {
        let r = legal_now(&d).into_iter().find(|r| matches!(r, Response::Spend(_))).expect("mana for the Myr");
        d.answer(r);
    }
    d.pass_until(|g| g.stack_len() == 0);
    assert!(
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .any(|o| o.id == myr || d.game.chars(o.id).is_some_and(|c| c.name == "Iron Myr"))
    );
}

/// A mana ability whose cost is tapping another creature (605.1a: still a mana ability).
/// CR: 605.1a, 106.6
#[test]
fn grand_architect_mana() {
    let mut d = scenario(
        Spec { battlefield: vec!["Grand Architect", "Island"], hand: vec!["Iron Myr"], ..Spec::default() },
        Spec::default(),
    );
    let architect = d.find(P0, "Grand Architect", true);
    let island = d.find(P0, "Island", true);
    let myr = d.find(P0, "Iron Myr", false);
    d.answer(Response::Cast(myr));
    pay_with(&mut d, &[architect, island]);
    while pending(&d.game, |k| matches!(k, DecisionKind::Pay { .. })) {
        let r = legal_now(&d).into_iter().find(|r| matches!(r, Response::Spend(_))).expect("mana for the artifact");
        d.answer(r);
    }
    d.pass_until(|g| g.stack_len() == 0);
    assert!(
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Iron Myr"))
    );
}
