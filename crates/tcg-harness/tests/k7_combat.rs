//! Combat constructs from Scars of Mirrodin: block event patterns, "becomes blocked",
//! "attacks each combat if able", "blocks … if able".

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

fn done(d: &mut Driver) {
    if legal(d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
}

fn to_attackers(d: &mut Driver) {
    d.pass_until(|g| {
        g.active_player() == P0 && pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers)))
    });
}

fn to_blockers(d: &mut Driver) {
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Blockers))));
}

fn power(d: &Driver, id: ObjectId) -> Option<i32> {
    d.game.chars(id).and_then(|c| c.power)
}

/// "Becomes blocked" triggers once, however many creatures block.
/// CR: 509.3c
#[test]
fn becomes_blocked_triggers_once() {
    let mut d = scenario(
        Spec { battlefield: vec!["Ichorclaw Myr"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Elite Vanguard"], ..Spec::default() },
    );
    let myr = d.find(P0, "Ichorclaw Myr", true);
    let b1 = d.find(P1, "Runeclaw Bear", true);
    let b2 = d.find(P1, "Elite Vanguard", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: myr, defender: P1 });
    done(&mut d);
    to_blockers(&mut d);
    d.answer(Response::Block { blocker: b1, attacker: myr });
    d.answer(Response::Block { blocker: b2, attacker: myr });
    done(&mut d);
    d.pass_until(|g| g.stack_len() == 0 && g.step() == Some(Step::DeclareBlockers));
    assert_eq!(power(&d, myr), Some(3), "+2/+2 once: 1 + 2");
}

/// "Becomes blocked by a creature" triggers once per blocker.
/// CR: 509.3d
#[test]
fn blocked_by_triggers_per_blocker() {
    let mut d = scenario(
        Spec { battlefield: vec!["Infiltration Lens", "Siege Mastodon", "Plains"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Elite Vanguard"], ..Spec::default() },
    );
    let lens = d.find(P0, "Infiltration Lens", true);
    let mastodon = d.find(P0, "Siege Mastodon", true);
    d.activate(lens);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Object(mastodon)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: mastodon, defender: P1 });
    done(&mut d);
    to_blockers(&mut d);
    let b1 = d.find(P1, "Runeclaw Bear", true);
    let b2 = d.find(P1, "Elite Vanguard", true);
    d.answer(Response::Block { blocker: b1, attacker: mastodon });
    d.answer(Response::Block { blocker: b2, attacker: mastodon });
    done(&mut d);
    let mut mays = 0;
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    while d.game.step() == Some(Step::DeclareBlockers) {
        if pending(&d.game, |k| matches!(k, DecisionKind::YesNo { .. })) {
            mays += 1;
            d.answer(Response::Bool(true));
        } else if pending(&d.game, |k| matches!(k, DecisionKind::ChooseNumber { .. })) {
            // Two triggers at once: which goes on the stack first.
            d.answer(Response::Number(0));
        } else if d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)) {
            d.answer(Response::Pass);
        } else {
            break;
        }
    }
    assert_eq!(mays, 2, "one trigger per blocking creature");
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), hand + 4);
}

/// "Whenever this blocks a creature with flying": the attacker is part of the pattern.
/// CR: 509.3d
#[test]
fn blocks_pattern_filters_the_attacker() {
    let mut d = scenario(
        Spec { battlefield: vec!["Serra Angel", "Runeclaw Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Ezuri's Archers", "Ezuri's Archers"], ..Spec::default() },
    );
    let angel = d.find(P0, "Serra Angel", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let archers: Vec<ObjectId> = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Ezuri's Archers"))
        .map(|o| o.id)
        .collect();
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: angel, defender: P1 });
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    done(&mut d);
    to_blockers(&mut d);
    d.answer(Response::Block { blocker: archers[0], attacker: angel });
    d.answer(Response::Block { blocker: archers[1], attacker: bear });
    done(&mut d);
    d.pass_until(|g| g.stack_len() == 0 && g.step() == Some(Step::DeclareBlockers));
    assert_eq!(power(&d, archers[0]), Some(4), "blocked a flyer: +3/+0");
    assert_eq!(power(&d, archers[1]), Some(1), "blocked a non-flyer: nothing");
}

/// Blocked by a creature: destroy it, gain life equal to its toughness (last known).
/// CR: 509.3d, 608.2h
#[test]
fn engulfing_slagwurm_eats_its_blocker() {
    let mut d = scenario(
        Spec { battlefield: vec!["Engulfing Slagwurm"], ..Spec::default() },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    let wurm = d.find(P0, "Engulfing Slagwurm", true);
    let mastodon = d.find(P1, "Siege Mastodon", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: wurm, defender: P1 });
    done(&mut d);
    to_blockers(&mut d);
    d.answer(Response::Block { blocker: mastodon, attacker: wurm });
    done(&mut d);
    d.pass_until(|g| g.stack_len() == 0 && g.step() == Some(Step::DeclareBlockers));
    let v = d.game.view(Audience::Omniscient);
    assert!(v.battlefield.iter().all(|o| o.id != mastodon), "destroyed");
    assert_eq!(v.players[0].life, 25, "gained its toughness, 5");
}

/// "Attacks each combat if able": the declaration can't end without it.
/// CR: 508.1d
#[test]
fn attacks_each_combat_if_able() {
    let mut d = scenario(Spec { battlefield: vec!["Flameborn Hellion"], ..Spec::default() }, Spec::default());
    let hellion = d.find(P0, "Flameborn Hellion", true);
    to_attackers(&mut d);
    let l = legal(&d);
    assert!(!l.contains(&Response::Done), "it must attack");
    assert!(l.contains(&Response::Attack { attacker: hellion, defender: P1 }));
}

/// "Target creature blocks this creature this turn if able."
/// CR: 509.1c
#[test]
fn must_block_if_able() {
    let mut d = scenario(
        Spec { battlefield: vec!["Tangle Angler", "Forest"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let angler = d.find(P0, "Tangle Angler", true);
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.activate(angler);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: angler, defender: P1 });
    done(&mut d);
    to_blockers(&mut d);
    let l = legal(&d);
    assert!(!l.contains(&Response::Done), "not blocking breaks the requirement");
    assert!(l.contains(&Response::Block { blocker: bear, attacker: angler }));
}
