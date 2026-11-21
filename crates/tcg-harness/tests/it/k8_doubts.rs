//! The engine questions the K8 probe's agents raised about cards they converted
//! (cards/probe/doubts.tsv), one test per mechanism.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_ir::CardType;
use tcg_kernel::*;

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn idle(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
}

fn named(d: &Driver, p: PlayerId, name: &str) -> Vec<ObjectId> {
    d.game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| o.controller == p && d.game.chars(o.id).is_some_and(|c| c.name == name))
        .map(|o| o.id)
        .collect()
}

fn graveyard_has(d: &Driver, p: PlayerId, name: &str) -> bool {
    d.game.view(Audience::Omniscient).players[p.0 as usize]
        .graveyard
        .iter()
        .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == name))
}

fn activate(d: &mut Driver, source: ObjectId) {
    let r = legal(d).into_iter().find(|r| matches!(r, Response::Activate { source: s, .. } if *s == source));
    d.answer(r.expect("an ability to activate"));
}

/// A destroyed object deals damage by its last known information: Goblin Tinkerer destroys a
/// mana value 3 artifact and is dealt 3.
/// CR: 608.2h, 120.3
#[test]
fn a_destroyed_source_deals_damage_by_last_known_information() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain", "Goblin Tinkerer"], ..Spec::default() },
        Spec { battlefield: vec!["Sword of Body and Mind"], ..Spec::default() },
    );
    let tinkerer = named(&d, P0, "Goblin Tinkerer")[0];
    let sword = named(&d, P1, "Sword of Body and Mind")[0];
    activate(&mut d, tinkerer);
    d.answer(Response::Target(TargetChoice::Object(sword)));
    d.pay(vec![]);
    idle(&mut d);
    assert!(graveyard_has(&d, P1, "Sword of Body and Mind"));
    assert!(graveyard_has(&d, P0, "Goblin Tinkerer"), "3 damage to a 1/2");
}

/// "That many" counts sacrificed tokens too (they're sacrificed, then cease to exist).
/// CR: 701.21a, 704.5d
#[test]
fn sacrificed_tokens_are_counted() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Plains"], vec!["Mountain"; 8], vec!["Runeclaw Bear"]].concat(),
            hand: vec!["Master's Call", "Hellion Eruption"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Master's Call", &[], vec![]);
    idle(&mut d);
    d.cast(P0, "Hellion Eruption", &[], vec![]);
    idle(&mut d);
    assert_eq!(named(&d, P0, "Hellion").len(), 3, "the Bear and two Myr tokens");
}

/// "Up to one other target": with no other attacker, the trigger still resolves for its own
/// counter (608.2b: it isn't countered when no target was chosen).
/// CR: 115.1, 608.2b
#[test]
fn an_up_to_target_left_empty_still_resolves() {
    let mut d = scenario(Spec { battlefield: vec!["Trygon Prime"], ..Spec::default() }, Spec::default());
    let trygon = named(&d, P0, "Trygon Prime")[0];
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: trygon, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| {
        g.step() == Some(Step::DeclareAttackers)
            && g.stack_len() == 0
            && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
            || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. }))
    });
    if matches!(d.pending(), DecisionKind::ChooseTarget { .. }) {
        assert!(legal(&d).contains(&Response::Done), "zero targets is allowed");
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::DeclareBlockers) || g.step() == Some(Step::CombatDamage));
    assert_eq!(d.game.chars(trygon).and_then(|c| c.power), Some(5), "its own +1/+1 counter");
}

/// Damage from several sources at once is one "is dealt damage" for Dromad Purebred: you gain 1
/// life (its 2005 ruling).
/// CR: 510.2, 603.2c
#[test]
fn simultaneous_damage_from_two_blockers_gains_one_life() {
    let mut d = scenario(
        Spec { battlefield: vec!["Dromad Purebred"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Elite Vanguard"], ..Spec::default() },
    );
    let dromad = named(&d, P0, "Dromad Purebred")[0];
    let bear = named(&d, P1, "Runeclaw Bear")[0];
    let vanguard = named(&d, P1, "Elite Vanguard")[0];
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: dromad, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))));
    d.answer(Response::Block { blocker: bear, attacker: dromad });
    d.answer(Response::Block { blocker: vanguard, attacker: dromad });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    // Dromad divides its 1 damage: all to the first blocker.
    d.pass_until(|g| {
        g.step() == Some(Step::EndOfCombat)
            || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseNumber { .. }))
    });
    while let DecisionKind::ChooseNumber { max, .. } = d.pending() {
        d.answer(Response::Number(max));
    }
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 21, "1 life, once");
}

/// 400.7a: an effect that changed a permanent spell's characteristics continues to apply to the
/// permanent it becomes (this test once asserted the opposite; a conversion agent read 400.7a).
/// CR: 400.7a
#[test]
fn an_effect_on_a_permanent_spell_follows_it_onto_the_battlefield() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains", "Forest"], hand: vec!["Elite Vanguard", "Lifelace"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Elite Vanguard", &[], vec![]);
    let spell = d.game.view(Audience::Omniscient).stack[0].id;
    d.cast(P0, "Lifelace", &[TargetChoice::Object(spell)], vec![]);
    idle(&mut d);
    let vanguard = named(&d, P0, "Elite Vanguard")[0];
    let c = d.game.chars(vanguard).unwrap();
    assert!(c.is(CardType::Creature));
    assert_eq!(c.colors, 1 << 4, "green: Lifelace's effect on the spell applies to the permanent");
}

/// A discard paid as a cost is a discard: "if you've discarded a card this turn".
/// CR: 701.9a, 118.3
#[test]
fn a_discard_paid_as_a_cost_counts() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain", "Island", "Island", "Bola Warrior"],
            hand: vec!["Recalibrate", "Plains"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let bola = named(&d, P0, "Bola Warrior")[0];
    let bear = named(&d, P1, "Runeclaw Bear")[0];
    let plains = d.find(P0, "Plains", false);
    activate(&mut d, bola);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![Response::Object(plains)]);
    idle(&mut d);
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    d.cast(P0, "Recalibrate", &[TargetChoice::Object(bear)], vec![]);
    idle(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), hand, "Recalibrate left, a card was drawn");
}
