//! Scars of Mirrodin mechanics: infect, poison counters, counter annihilation (one card each,
//! through the protocol).

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn attackers_of(p: PlayerId) -> impl Fn(&Game) -> bool {
    move |g: &Game| g.active_player() == p && pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers)))
}

/// Close a declaration if it is still open (it closes itself when nothing more can be declared).
fn done(d: &mut Driver) {
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    if legal.contains(&Response::Done) {
        d.answer(Response::Done);
    }
}

fn poison(d: &Driver, p: PlayerId) -> u32 {
    let v = d.game.view(Audience::Omniscient);
    v.players[p.0 as usize].counters.iter().find(|(k, _)| k == "poison").map_or(0, |c| c.1)
}

fn counters(d: &Driver, id: ObjectId, kind: &str) -> u32 {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield
        .iter()
        .find(|o| o.id == id)
        .and_then(|o| o.counters.iter().find(|(k, _)| k == kind))
        .map_or(0, |c| c.1)
}

/// Infect: damage to a player gives poison counters instead of life loss; damage to a creature
/// is -1/-1 counters instead of marked damage.
/// CR: 702.90b, 702.90c, 120.3b, 120.3d
#[test]
fn infect_poisons_players_and_shrinks_creatures() {
    let mut d = scenario(
        Spec { battlefield: vec!["Blight Mamba", "Blight Mamba"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let mambas: Vec<ObjectId> = {
        let v = d.game.view(Audience::Omniscient);
        v.battlefield
            .iter()
            .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Blight Mamba"))
            .map(|o| o.id)
            .collect()
    };
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.pass_until(attackers_of(P0));
    for &m in &mambas {
        d.answer(Response::Attack { attacker: m, defender: P1 });
    }
    done(&mut d);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Blockers))));
    d.answer(Response::Block { blocker: bear, attacker: mambas[0] });
    done(&mut d);
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[1].life, 20, "infect damage doesn't cause life loss");
    assert_eq!(poison(&d, P1), 1, "one poison counter from the unblocked Mamba");
    let bear_view = v.battlefield.iter().find(|o| o.id == bear).expect("the 2/2 Bear survives as a 1/1");
    assert_eq!(bear_view.damage, 0, "infect damage isn't marked");
    assert_eq!(counters(&d, bear, "-1/-1"), 1);
    assert_eq!((bear_view.power, bear_view.toughness), (Some(1), Some(1)));
}

/// Ten or more poison counters: the player loses.
/// CR: 704.5c, 122.1f
#[test]
fn ten_poison_counters_lose_the_game() {
    let mut d = scenario(Spec { battlefield: vec!["Blight Mamba"], ..Spec::default() }, Spec::default());
    let mamba = d.find(P0, "Blight Mamba", true);
    for _ in 0..10 {
        d.pass_until(attackers_of(P0));
        d.answer(Response::Attack { attacker: mamba, defender: P1 });
        done(&mut d);
        d.pass_until(|g| g.outcome().is_some() || g.step() == Some(Step::EndOfCombat));
    }
    assert_eq!(poison(&d, P1), 10);
    assert_eq!(d.game.outcome(), Some(Outcome::Win(P0)));
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 20);
}

/// +1/+1 and -1/-1 counters on the same permanent annihilate in pairs.
/// CR: 704.5q, 122.3
#[test]
fn plus_and_minus_counters_annihilate() {
    let mut d = scenario(
        Spec { battlefield: vec!["Forest"; 4], hand: vec!["Primordial Hydra"], ..Spec::default() },
        Spec { battlefield: vec!["Blight Mamba"], ..Spec::default() },
    );
    // Primordial Hydra ({X}{G}{G}, 0/0) with X = 2: a 2/2 with two +1/+1 counters.
    let hydra_card = d.find(P0, "Primordial Hydra", false);
    d.answer(Response::Cast(hydra_card));
    assert!(pending(&d.game, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. })));
    d.answer(Response::Number(2));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let hydra = d.find(P0, "Primordial Hydra", true);
    assert_eq!(counters(&d, hydra, "+1/+1"), 2);
    // The Mamba attacks on its controller's turn and the Hydra blocks: one -1/-1 counter, then
    // one of each is removed (704.5q): a 1/1 with one +1/+1 counter.
    let mamba = d.find(P1, "Blight Mamba", true);
    d.pass_until(attackers_of(P1));
    d.answer(Response::Attack { attacker: mamba, defender: P0 });
    done(&mut d);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Blockers))));
    d.answer(Response::Block { blocker: hydra, attacker: mamba });
    done(&mut d);
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(counters(&d, hydra, "+1/+1"), 1);
    assert_eq!(counters(&d, hydra, "-1/-1"), 0);
    let v = d.game.view(Audience::Omniscient);
    let h = v.battlefield.iter().find(|o| o.id == hydra).expect("the Hydra survives");
    assert_eq!((h.power, h.toughness, h.damage), (Some(1), Some(1), 0));
}

/// Proliferate: choose permanents and/or players with counters; each gets one more of each kind.
/// CR: 701.34a
#[test]
fn proliferate_adds_a_poison_counter() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Blight Mamba"], vec!["Island"; 3]].concat(),
            hand: vec!["Steady Progress"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let mamba = d.find(P0, "Blight Mamba", true);
    d.pass_until(attackers_of(P0));
    d.answer(Response::Attack { attacker: mamba, defender: P1 });
    done(&mut d);
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    assert_eq!(poison(&d, P1), 1);
    d.cast(P0, "Steady Progress", &[], vec![]);
    // Resolve: proliferate asks whether to give Player 2 another poison counter.
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(poison(&d, P1), 2);
}
