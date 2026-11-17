//! Wave 2: combat keywords and restrictions. Each test sets up a board with one-mana lab
//! creatures, then runs one combat.

use tcg_engine::{Audience, DecisionKind, Event, ObjectId, PlayerId, Response, Step, TargetRef};
use tcg_harness::*;

fn attack_with(d: &mut Driver, names: &[&str]) -> Vec<ObjectId> {
    d.respond(Response::Pass);
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareAttacker));
    let mut ids = Vec::new();
    for n in names {
        let id = d
            .legal()
            .into_iter()
            .find_map(|r| match r {
                Response::Attack { attacker, .. }
                    if d.card_name(&Response::Cast(attacker)).as_deref() == Some(n) && !ids.contains(&attacker) =>
                {
                    Some(attacker)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{n} can't attack"));
        d.respond(Response::Attack { attacker: id, defender: PlayerId(1) });
        ids.push(id);
        if !matches!(d.pending().kind, DecisionKind::DeclareAttacker) {
            break;
        }
    }
    d.done_declaring();
    ids
}

fn to_blocks(d: &mut Driver) {
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareBlocker));
}

fn block(d: &mut Driver, blocker: &str, attacker: ObjectId) {
    let b = d.find(blocker, 1).unwrap();
    d.respond(Response::Block { blocker: b, attacker });
}

fn finish_combat(d: &mut Driver) {
    d.done_declaring();
    d.advance_until(|d| d.g.view(Audience::Omniscient).step == Step::EndCombat);
}

fn alive(d: &Driver, name: &str, p: u8) -> bool {
    d.find(name, p).is_some()
}

/// CR: 702.7b, 702.4b, 510.4
#[test]
fn first_strike_deals_damage_first() {
    let mut d = Driver::board(lab_db(), [&["Lab First Striker"], &["Lab Bear"]], ["Plains", "Forest"]);
    let a = attack_with(&mut d, &["Lab First Striker"]);
    to_blocks(&mut d);
    block(&mut d, "Lab Bear", a[0]);
    finish_combat(&mut d);
    assert!(alive(&d, "Lab First Striker", 0), "the 2/1 first striker kills the bear before it strikes back");
    assert!(!alive(&d, "Lab Bear", 1));
    let damage_steps =
        d.g.events(Default::default(), Audience::Omniscient)
            .filter(|(_, e)| matches!(e, Event::StepBegan { step: Step::CombatDamage }))
            .count();
    assert_eq!(damage_steps, 2, "a second combat damage step was added");
}

/// CR: 702.4b
#[test]
fn double_strike_hits_twice() {
    let mut d = Driver::board(lab_db(), [&["Lab Double Striker"], &["Lab Bear"]], ["Plains", "Forest"]);
    attack_with(&mut d, &["Lab Double Striker"]);
    to_blocks(&mut d);
    finish_combat(&mut d);
    assert_eq!(d.life(1), 16);
}

/// CR: 702.19b, 510.1c
#[test]
fn trample_assigns_lethal_then_excess() {
    let mut d = Driver::board(lab_db(), [&["Lab Trampler"], &["Lab Bear"]], ["Forest", "Forest"]);
    let a = attack_with(&mut d, &["Lab Trampler"]);
    to_blocks(&mut d);
    block(&mut d, "Lab Bear", a[0]);
    d.done_declaring();
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::AssignCombatDamage { .. }));
    assert!(
        matches!(d.pending().kind, DecisionKind::AssignCombatDamage { min: 2, max: 4, .. }),
        "lethal (2) is the minimum"
    );
    d.respond(Response::Number(2));
    d.advance_until(|d| d.g.view(Audience::Omniscient).step == Step::EndCombat);
    assert_eq!(d.life(1), 18, "2 of 4 trampled over");
    assert!(!alive(&d, "Lab Bear", 1));
}

/// CR: 702.2b, 702.2c, 702.19b, 704.5h
#[test]
fn deathtouch_makes_one_damage_lethal() {
    let mut d = Driver::board(lab_db(), [&["Lab Trample Deathtoucher"], &["Lab Wall"]], ["Forest", "Plains"]);
    let a = attack_with(&mut d, &["Lab Trample Deathtoucher"]);
    to_blocks(&mut d);
    block(&mut d, "Lab Wall", a[0]);
    d.done_declaring();
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::AssignCombatDamage { .. }));
    assert!(matches!(d.pending().kind, DecisionKind::AssignCombatDamage { min: 1, max: 3, .. }));
    d.respond(Response::Number(1));
    d.advance_until(|d| d.g.view(Audience::Omniscient).step == Step::EndCombat);
    assert!(!alive(&d, "Lab Wall", 1), "1 deathtouch damage destroys the 0/4 wall");
    assert_eq!(d.life(1), 18);
}

/// CR: 702.15b, 120.3f
#[test]
fn lifelink_gains_life() {
    let mut d = Driver::board(lab_db(), [&["Lab Lifelinker"], &["Lab Wall"]], ["Plains", "Plains"]);
    attack_with(&mut d, &["Lab Lifelinker"]);
    to_blocks(&mut d);
    finish_combat(&mut d);
    assert_eq!((d.life(0), d.life(1)), (22, 18));
}

/// CR: 702.111b, 509.1c, 734
#[test]
fn menace_needs_two_blockers() {
    let mut d = Driver::board(lab_db(), [&["Lab Menace"], &["Lab Bear", "Lab Bear"]], ["Mountain", "Forest"]);
    let a = attack_with(&mut d, &["Lab Menace"]);
    to_blocks(&mut d);
    let bears: Vec<ObjectId> = d
        .legal()
        .into_iter()
        .filter_map(|r| match r {
            Response::Block { blocker, .. } => Some(blocker),
            _ => None,
        })
        .collect();
    assert_eq!(bears.len(), 2);
    d.respond(Response::Block { blocker: bears[0], attacker: a[0] });
    let legal = d.legal();
    assert!(!legal.contains(&Response::Done), "one blocker on a menace creature is illegal");
    assert!(legal.contains(&Response::Cancel));
    d.respond(Response::Block { blocker: bears[1], attacker: a[0] });
    assert!(d.legal().contains(&Response::Done) || d.pending().kind != DecisionKind::DeclareBlocker);
    finish_combat(&mut d);
    assert!(!alive(&d, "Lab Menace", 0));
}

/// CR: 702.12b
#[test]
fn indestructible_survives_lethal_damage() {
    let mut d = Driver::board(lab_db(), [&["Lab Indestructible"], &["Lab Bear"]], ["Plains", "Forest"]);
    let a = attack_with(&mut d, &["Lab Indestructible"]);
    to_blocks(&mut d);
    block(&mut d, "Lab Bear", a[0]);
    finish_combat(&mut d);
    assert!(alive(&d, "Lab Indestructible", 0));
}

/// CR: 702.16f, 702.16e
#[test]
fn protection_from_red_prevents_blocks() {
    let mut d = Driver::board(lab_db(), [&["Lab Pro Red"], &["Lab Red Bear"]], ["Plains", "Mountain"]);
    let a = attack_with(&mut d, &["Lab Pro Red"]);
    to_blocks(&mut d);
    let red = d.find("Lab Red Bear", 1).unwrap();
    assert!(!d.legal().contains(&Response::Block { blocker: red, attacker: a[0] }));
}

/// CR: 702.14c
#[test]
fn islandwalk_is_unblockable_against_islands() {
    let mut d = Driver::board(lab_db(), [&["Lab Islandwalker"], &["Lab Blue Bear"]], ["Island", "Island"]);
    attack_with(&mut d, &["Lab Islandwalker"]);
    d.advance_until(|d| d.g.view(Audience::Omniscient).step == Step::EndCombat);
    assert_eq!(d.life(1), 18, "no block was possible, so the declaration was skipped");
    let mut d = Driver::board(lab_db(), [&["Lab Islandwalker"], &["Lab Bear"]], ["Island", "Forest"]);
    attack_with(&mut d, &["Lab Islandwalker"]);
    to_blocks(&mut d);
    assert!(d.legal().iter().any(|r| matches!(r, Response::Block { .. })));
}

/// CR: 702.11b, 115.1
#[test]
fn hexproof_blocks_opponents_targeting() {
    let mut d = Driver::board(lab_db(), [&["Lab Red Bear", "Lab Shock"], &["Lab Hexproof"]], ["Mountain", "Forest"]);
    let hex = d.find("Lab Hexproof", 1).unwrap();
    let shock = d.legal().into_iter().find(|r| d.card_name(r).as_deref() == Some("Lab Shock"));
    if let Some(r) = shock {
        d.respond(r);
        let legal = d.legal();
        assert!(!legal.contains(&Response::Target(TargetRef::Object(hex))));
        assert!(legal.contains(&Response::Target(TargetRef::Player(PlayerId(1)))));
    } else {
        panic!("seed should leave a castable Lab Shock");
    }
}

/// CR: 509.1b (restrictions printed as abilities)
#[test]
fn printed_block_restrictions() {
    let db = oracle_db();
    // Tormented Soul can't block; Skywinder Drake can block only creatures with flying. In both
    // cases there is no legal block, so the declaration is skipped and the Vanguard connects.
    for (blocker, land) in [("Tormented Soul", "Swamp"), ("Skywinder Drake", "Island")] {
        let mut d = Driver::board(db.clone(), [&["Elite Vanguard"], &[blocker]], ["Plains", land]);
        attack_with(&mut d, &["Elite Vanguard"]);
        d.advance_until(|d| d.g.view(Audience::Omniscient).step == Step::EndCombat);
        assert_eq!(d.life(1), 18, "{blocker}");
    }
}
