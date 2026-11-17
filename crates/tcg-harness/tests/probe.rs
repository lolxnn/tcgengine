//! M5 architecture probe (§14): one scenario per risky subsystem, run with `checked` in CI.

use tcg_engine::{Audience, DecisionKind, Event, PlayerId, Response, Step, TargetRef};
use tcg_harness::*;

fn to_main(d: &mut Driver, p: u8) {
    d.advance_until(|d| d.at(p, Step::Main1));
}

fn next_main(d: &mut Driver, p: u8) {
    d.respond(Response::Pass);
    to_main(d, p);
}

fn resolve(d: &mut Driver) {
    d.respond(Response::Pass);
    d.advance_until(|d| d.g.view(Audience::Omniscient).stack.is_empty() && d.pending().kind == DecisionKind::Priority);
}

/// Each player plays a land on each of their first `turns` turns, ending at the next main 1.
fn lands(d: &mut Driver, turns: u32) {
    for t in 0..turns {
        to_main(d, (t % 2) as u8);
        d.play_land();
        d.respond(Response::Pass);
    }
}

fn events(d: &Driver) -> Vec<Event> {
    d.g.events(Default::default(), Audience::Omniscient).map(|(_, e)| e).collect()
}

/// CR: 603.2, 603.3, 603.6a, 117.5, 608.2n
#[test]
fn etb_trigger_draws() {
    let db = full_db();
    let mut d = Driver::start(db.clone(), setup(&db, &[("Island", 20), ("Lantern Owl", 20)], &[("Forest", 40)], 20));
    lands(&mut d, 4);
    to_main(&mut d, 0);
    d.play_land();
    let hand = d.hand_len(0);
    assert!(d.cast("Lantern Owl", |_| true));
    // Both pass: the Owl resolves and its trigger goes on the stack before anyone gets priority.
    d.respond(Response::Pass);
    d.respond(Response::Pass);
    let v = d.g.view(Audience::Omniscient);
    assert_eq!(v.stack.len(), 1, "the ETB trigger is on the stack");
    assert!(matches!(&v.stack[0], tcg_engine::ObjView::Known(k) if k.ability));
    assert_eq!(d.pending().player, PlayerId(0), "the active player receives priority (117.3b)");
    resolve(&mut d);
    assert_eq!(d.hand_len(0), hand - 1 + 1, "cast the Owl (-1), drew a card (+1)");
    assert!(events(&d).iter().any(|e| matches!(e, Event::AbilityTriggered { .. })));
    assert!(events(&d).iter().any(|e| matches!(e, Event::AbilityRemoved { .. })));
}

/// CR: 611.2a, 611.2c, 613.4c, 514.2, 704.5g
#[test]
fn until_end_of_turn_pump_saves_a_bear_then_ends() {
    let db = full_db();
    let p0: &[(&str, u32)] = &[("Forest", 16), ("Bramble Bear", 12), ("Surge of Vigor", 12)];
    let mut d = Driver::start(db.clone(), setup(&db, p0, &[("Mountain", 20), ("Ember Bolt", 20)], 21));
    lands(&mut d, 2);
    to_main(&mut d, 0);
    d.play_land();
    assert!(d.cast("Bramble Bear", |_| true));
    resolve(&mut d);
    let bear = d.find("Bramble Bear", 0).unwrap();
    next_main(&mut d, 1);
    d.play_land();
    next_main(&mut d, 0);
    d.play_land();
    assert!(d.cast("Surge of Vigor", |t| *t == TargetRef::Object(bear)));
    resolve(&mut d);
    assert_eq!(d.pt(bear), Some((5, 5, 0)), "layer 7c: +3/+3");
    // Player 0 passes; player 1 bolts the 5/5 in player 0's main phase.
    d.respond(Response::Pass);
    assert_eq!(d.pending().player, PlayerId(1));
    assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Object(bear)));
    resolve(&mut d);
    assert_eq!(d.pt(bear), Some((5, 5, 3)), "3 damage on a 5/5 is not lethal");
    // Cleanup removes the damage and ends the effect at the same time (514.2).
    next_main(&mut d, 1);
    assert_eq!(d.pt(bear), Some((2, 2, 0)));
    assert!(events(&d).iter().any(|e| matches!(e, Event::EffectsEnded)));
}

/// CR: 614.1a, 615.1, 615.7
#[test]
fn prevention_shield_prevents_one() {
    let db = full_db();
    let mut d = Driver::start(
        db.clone(),
        setup(&db, &[("Plains", 20), ("Stoneward Sigil", 20)], &[("Mountain", 14), ("Ember Bolt", 26)], 22),
    );
    lands(&mut d, 2);
    to_main(&mut d, 0);
    d.play_land();
    assert!(d.cast("Stoneward Sigil", |_| true));
    resolve(&mut d);
    next_main(&mut d, 1);
    assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Player(PlayerId(0))));
    resolve(&mut d);
    assert_eq!(d.life(0), 18, "3 damage, 1 prevented");
    assert!(events(&d).iter().any(|e| matches!(e, Event::DamagePrevented { amount: 1, .. })));
    // The shield only protects its controller.
    d.play_land();
    assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Player(PlayerId(1))));
    resolve(&mut d);
    assert_eq!(d.life(1), 17);
}

/// CR: 603.6c, 603.10a, 700.4, 608.2h
#[test]
fn dies_trigger_uses_last_known_information() {
    let db = full_db();
    let mut d = Driver::start(
        db.clone(),
        setup(&db, &[("Swamp", 20), ("Mournful Herald", 20)], &[("Mountain", 20), ("Ember Bolt", 20)], 23),
    );
    lands(&mut d, 4);
    to_main(&mut d, 0);
    d.play_land();
    assert!(d.cast("Mournful Herald", |_| true));
    resolve(&mut d);
    let herald = d.find("Mournful Herald", 0).unwrap();
    next_main(&mut d, 1);
    let hand0 = d.hand_len(0);
    assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Object(herald)));
    d.respond(Response::Pass);
    d.respond(Response::Pass); // Bolt resolves; SBA kills the Herald; its trigger goes on the stack
    let trig = events(&d).into_iter().find_map(|e| match e {
        Event::AbilityTriggered { ability, source, .. } => Some((ability, source)),
        _ => None,
    });
    let (_, source) = trig.expect("the dies trigger triggered");
    assert_eq!(source, herald, "the source is the Herald as it last existed on the battlefield");
    assert!(d.g.view(Audience::Omniscient).stack.len() == 1);
    // Controlled by the Herald's controller (from LKI), even though it's player 1's turn.
    assert_eq!(d.pending().player, PlayerId(1), "active player gets priority first");
    resolve(&mut d);
    assert_eq!(d.hand_len(0), hand0 + 1, "the Herald's controller drew");
    assert_eq!(d.graveyard_names(0), ["Mournful Herald"]);
}

/// CR: 603.3b, 704.5g, 510.2
#[test]
fn simultaneous_dies_triggers_are_ordered_by_their_controller() {
    let db = full_db();
    let p0: &[(&str, u32)] = &[("Swamp", 18), ("Mournful Herald", 22)];
    let p1: &[(&str, u32)] = &[("Swamp", 18), ("Mournful Herald", 22)];
    let mut d = Driver::start(db.clone(), setup(&db, p0, p1, 24));
    for t in 0..10 {
        let p = (t % 2) as u8;
        to_main(&mut d, p);
        d.play_land();
        while d.cast("Mournful Herald", |_| true) {
            resolve(&mut d);
        }
        d.respond(Response::Pass);
    }
    // Player 0 attacks with everything; player 1 blocks one-to-one, so pairs of Heralds trade.
    to_main(&mut d, 0);
    d.respond(Response::Pass);
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareAttacker));
    while let Some(a) = d.legal().into_iter().find(|r| matches!(r, Response::Attack { .. })) {
        d.respond(a);
        if !matches!(d.pending().kind, DecisionKind::DeclareAttacker) {
            break;
        }
    }
    d.done_declaring();
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareBlocker));
    let mut used = Vec::new();
    loop {
        let pick = d.legal().into_iter().find(|r| match r {
            Response::Block { blocker, attacker } => !used.contains(blocker) && !used.contains(attacker),
            _ => false,
        });
        let Some(r @ Response::Block { blocker, attacker }) = pick else { break };
        used.extend([blocker, attacker]);
        d.respond(r);
        if !matches!(d.pending().kind, DecisionKind::DeclareBlocker) {
            break;
        }
    }
    d.done_declaring();
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::OrderTriggers { .. }));
    let p = d.pending();
    assert_eq!(p.player, PlayerId(0), "APNAP: the active player orders theirs first (603.3b)");
    let DecisionKind::OrderTriggers { ids } = &p.kind else { unreachable!() };
    assert!(ids.len() >= 2);
    let n = ids.len();
    d.respond(Response::Number((n - 1) as u32));
    d.advance_until(|d| d.pending().kind == DecisionKind::Priority);
    // The non-active player's triggers went on the stack last, so they resolve first.
    let v = d.g.view(Audience::Omniscient);
    assert!(v.stack.len() >= 4);
    let top = match v.stack.last().unwrap() {
        tcg_engine::ObjView::Known(k) => k.controller,
        _ => unreachable!(),
    };
    assert_eq!(top, PlayerId(1));
}
