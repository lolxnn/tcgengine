//! Scars of Mirrodin, second batch of primitives: the defending player, cost reduction, token
//! copies of objects (one card each, through the protocol).

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn named(d: &Driver, name: &str) -> Vec<ObjectId> {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield.iter().filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == name)).map(|o| o.id).collect()
}

fn attack_with(d: &mut Driver, ids: &[ObjectId]) {
    d.pass_until(|g| {
        g.active_player() == P0 && pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers)))
    });
    for &a in ids {
        d.answer(Response::Attack { attacker: a, defender: P1 });
    }
    if legal(d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
}

/// "Can't be blocked as long as defending player controls an artifact."
/// CR: 506.2, 509.1b
#[test]
fn defending_player_condition() {
    for (with_artifact, blockable) in [(true, false), (false, true)] {
        let p1 = if with_artifact { vec!["Runeclaw Bear", "Memnite"] } else { vec!["Runeclaw Bear"] };
        let mut d = scenario(
            Spec { battlefield: vec!["Scrapdiver Serpent"], ..Spec::default() },
            Spec { battlefield: p1, ..Spec::default() },
        );
        let serpent = d.find(P0, "Scrapdiver Serpent", true);
        attack_with(&mut d, &[serpent]);
        d.pass_until(|g| matches!(g.step(), Some(Step::DeclareBlockers | Step::CombatDamage | Step::EndOfCombat)));
        let can_block =
            d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Blockers)))
                && legal(&d).iter().any(|r| matches!(r, Response::Block { attacker, .. } if *attacker == serpent));
        assert_eq!(can_block, blockable, "artifact on the defending side: {with_artifact}");
    }
}

/// Tap X Myr: +X/+0 and X damage to the player it attacks.
/// CR: 508.1b
#[test]
fn battlesphere_hits_what_it_attacks() {
    let mut d = scenario(
        Spec { battlefield: vec!["Myr Battlesphere", "Copper Myr", "Copper Myr"], ..Spec::default() },
        Spec::default(),
    );
    let sphere = d.find(P0, "Myr Battlesphere", true);
    let myr = named(&d, "Copper Myr");
    attack_with(&mut d, &[sphere]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. })));
    for m in myr {
        d.answer(Response::Object(m));
    }
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    // 2 from the trigger, then 4 + 2 combat damage.
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 12);
}

/// The total cost: the mana cost minus reductions, generic part not below {0}.
/// CR: 601.2f
#[test]
fn metalcraft_cost_reduction_on_the_stack() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain", "Memnite", "Memnite", "Memnite", "Island", "Island"],
            hand: vec!["Shock", "Stoic Rebuttal"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    let shock = d.game.view(Audience::Omniscient).stack[0].id;
    let rebuttal = d.find(P0, "Stoic Rebuttal", false);
    d.answer(Response::Cast(rebuttal));
    d.answer(Response::Target(TargetChoice::Object(shock)));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Pay { .. } | DecisionKind::ManaAbilities)));
    assert_eq!(d.game.paying().map(|p| p.0), Some(0), "{{1}}{{U}}{{U}} minus {{1}}: no generic left");
}

/// Imprint an instant: instants cost {2} less (Incinerate {1}{R} costs {R}).
/// CR: 601.2f, 205.2a
#[test]
fn semblance_anvil_reduces_shared_types() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island", "Island", "Island", "Mountain"],
            hand: vec!["Semblance Anvil", "Shock", "Incinerate"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Semblance Anvil", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. })));
    let shock = d.find(P0, "Shock", false);
    d.answer(Response::Object(shock));
    d.pass_until(|g| g.stack_len() == 0);
    let inc = d.find(P0, "Incinerate", false);
    d.answer(Response::Cast(inc));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Pay { .. } | DecisionKind::ManaAbilities)));
    assert_eq!(d.game.paying().map(|p| p.0), Some(0), "{{1}}{{R}} minus {{2}}: {{R}}");
}

/// A token that's a copy of a permanent.
/// CR: 707.2, 111.10
#[test]
fn token_copy_of_a_permanent() {
    let mut d = scenario(
        Spec { battlefield: vec!["Myr Propagator", "Plains", "Plains", "Plains"], ..Spec::default() },
        Spec::default(),
    );
    let prop = d.find(P0, "Myr Propagator", true);
    d.activate(prop);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let all = named(&d, "Myr Propagator");
    assert_eq!(all.len(), 2);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.battlefield.iter().filter(|o| all.contains(&o.id) && o.token).count(), 1, "one is a token");
}

/// Mimic Vat: a dying creature is imprinted; the copy token has haste and is exiled at the
/// next end step.
/// CR: 707.2, 603.7
#[test]
fn mimic_vat_hasty_copy_until_end_step() {
    let mut d = scenario(
        Spec { battlefield: [vec!["Mimic Vat"], vec!["Mountain"; 4]].concat(), hand: vec!["Shock"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.cast(P0, "Shock", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    d.pass_until(|g| g.stack_len() == 0);
    let vat = d.find(P0, "Mimic Vat", true);
    d.activate(vat);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let copies = named(&d, "Runeclaw Bear");
    assert_eq!(copies.len(), 1, "a copy of the exiled Bear");
    assert!(d.game.chars(copies[0]).is_some_and(|c| c.has("haste")), "it gains haste");
    d.pass_until(|g| g.step() == Some(Step::Cleanup) || g.turn_number() > 1);
    assert!(named(&d, "Runeclaw Bear").is_empty(), "exiled at the beginning of the end step");
}
