//! CR-tagged scenarios. Each test lists the rules it covers in a `/// CR:` line, from which
//! `docs/cr/coverage.md` is generated (`scripts/cr-coverage.sh`).

use tcg_engine::{
    Audience, DecisionKind, Game, GameSetup, LossReason, PlayerId, PlayerSetup, Response, SetupError, Status, Step,
    TargetRef,
};
use tcg_harness::*;

fn to_main(d: &mut Driver, p: u8) {
    d.advance_until(|d| d.at(p, Step::Main1));
}

fn next_main(d: &mut Driver, p: u8) {
    d.respond(Response::Pass);
    to_main(d, p);
}

/// Pass until the stack is empty.
fn resolve(d: &mut Driver) {
    d.respond(Response::Pass);
    d.advance_until(|d| d.g.view(Audience::Omniscient).stack.is_empty() && d.pending().kind == DecisionKind::Priority);
}

const BOLTS: &[(&str, u32)] = &[("Mountain", 20), ("Ember Bolt", 20)];
const BEARS: &[(&str, u32)] = &[("Forest", 20), ("Bramble Bear", 20)];

/// Turns 1–4: both players play lands; player 1 casts a Bramble Bear on turn 4.
fn bolts_vs_bear(seed: u64) -> Driver {
    let db = mvp_db();
    let mut d = Driver::start(db.clone(), setup(&db, BOLTS, BEARS, seed));
    to_main(&mut d, 0);
    assert!(d.play_land());
    next_main(&mut d, 1);
    assert!(d.play_land());
    next_main(&mut d, 0);
    assert!(d.play_land());
    next_main(&mut d, 1);
    assert!(d.play_land());
    assert!(d.cast("Bramble Bear", |_| true));
    resolve(&mut d);
    assert_eq!(d.battlefield_names(1).iter().filter(|n| *n == "Bramble Bear").count(), 1);
    d
}

/// CR: 120.3e, 704.5g, 608.2n, 601.2a-i, 117.3c
#[test]
fn bolt_kills_bear() {
    let mut d = bolts_vs_bear(1);
    next_main(&mut d, 0);
    let bear = d.find("Bramble Bear", 1).unwrap();
    assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Object(bear)));
    resolve(&mut d);
    assert!(d.find("Bramble Bear", 1).is_none());
    assert_eq!(d.graveyard_names(1), ["Bramble Bear"]);
    assert_eq!(d.graveyard_names(0), ["Ember Bolt"]);
}

/// CR: 115.4, 120.3a, 119.3
#[test]
fn bolt_to_face() {
    let mut d = bolts_vs_bear(1);
    next_main(&mut d, 0);
    assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Player(PlayerId(1))));
    resolve(&mut d);
    assert_eq!(d.life(1), 17);
}

/// CR: 608.2b, 400.7, 405.5
#[test]
fn second_bolt_fizzles_when_its_target_is_gone() {
    let mut d = bolts_vs_bear(1);
    next_main(&mut d, 0);
    let bear = d.find("Bramble Bear", 1).unwrap();
    assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Object(bear)));
    // Holding priority (117.3c), cast a second one at the same bear: it resolves first (405.5).
    assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Object(bear)));
    resolve(&mut d);
    let fizzled =
        d.g.events(Default::default(), Audience::Omniscient)
            .any(|(_, e)| matches!(e, tcg_engine::Event::ZoneChanged { cause: tcg_engine::MoveCause::Fizzled, .. }));
    assert!(fizzled, "the first bolt's only target became a new object; it must not resolve");
    assert_eq!(d.graveyard_names(0), ["Ember Bolt", "Ember Bolt"]);
}

/// CR: 701.6a, 115.1, 117.3b
#[test]
fn hard_no_counters_a_bolt() {
    let db = mvp_db();
    let mut d = Driver::start(db.clone(), setup(&db, BOLTS, &[("Island", 20), ("Hard No", 20)], 2));
    for t in 0..4 {
        to_main(&mut d, (t % 2) as u8);
        assert!(d.play_land());
        d.respond(Response::Pass);
    }
    to_main(&mut d, 0);
    assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Player(PlayerId(1))));
    d.respond(Response::Pass); // player 0 passes with Bolt on the stack
    assert_eq!(d.pending().player, PlayerId(1));
    assert!(d.cast("Hard No", |t| matches!(t, TargetRef::Object(_))));
    resolve(&mut d);
    assert_eq!(d.life(1), 20);
    assert_eq!(d.graveyard_names(0), ["Ember Bolt"]);
    assert_eq!(d.graveyard_names(1), ["Hard No"]);
}

/// CR: 115.1, 601.2c
#[test]
fn snuff_only_targets_creature_spells() {
    let db = mvp_db();
    let p1: &[(&str, u32)] = &[("Island", 20), ("Snuff the Spark", 20)];
    let mut d = Driver::start(
        db.clone(),
        setup(&db, &[("Mountain", 10), ("Forest", 10), ("Ember Bolt", 10), ("Bramble Bear", 10)], p1, 3),
    );
    for t in 0..4 {
        to_main(&mut d, (t % 2) as u8);
        d.play_land();
        d.respond(Response::Pass);
    }
    to_main(&mut d, 0);
    d.play_land();
    let has = |d: &mut Driver, n: &str| d.legal().iter().any(|r| d.card_name(r).as_deref() == Some(n));
    assert!(has(&mut d, "Ember Bolt"), "seed must give player 0 a bolt");
    {
        assert!(d.cast("Ember Bolt", |t| *t == TargetRef::Player(PlayerId(1))));
        d.respond(Response::Pass);
        let names: Vec<_> = d.legal().iter().filter_map(|r| d.card_name(r)).collect();
        assert!(!names.contains(&"Snuff the Spark".to_string()), "no creature spell to target");
        resolve(&mut d);
    }
    if d.cast("Bramble Bear", |_| true) {
        d.respond(Response::Pass);
        assert!(d.cast("Snuff the Spark", |_| true), "a creature spell is a legal target");
        resolve(&mut d);
        assert!(d.graveyard_names(0).contains(&"Bramble Bear".to_string()));
    } else {
        panic!("seed did not give player 0 a castable bear; pick another seed");
    }
}

fn attackers(d: &mut Driver) -> Vec<Response> {
    d.legal().into_iter().filter(|r| matches!(r, Response::Attack { .. })).collect()
}

/// Advance from player `p`'s main 1 to their declare-attackers decision.
fn to_attack(d: &mut Driver) {
    d.respond(Response::Pass);
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareAttacker));
}

/// CR: 302.6, 702.10a, 508.1a, 508.1f
#[test]
fn haste_and_summoning_sickness() {
    let db = mvp_db();
    let p0: &[(&str, u32)] = &[("Mountain", 10), ("Forest", 10), ("Ashen Pup", 10), ("Bramble Bear", 10)];
    let mut d = Driver::start(db.clone(), setup(&db, p0, BEARS, 4));
    to_main(&mut d, 0);
    assert!(d.play_named_land("Mountain"));
    assert!(d.cast("Ashen Pup", |_| true));
    resolve(&mut d);
    to_attack(&mut d);
    let pup = d.find("Ashen Pup", 0).unwrap();
    assert_eq!(
        attackers(&mut d),
        [Response::Attack { attacker: pup, defender: PlayerId(1) }],
        "haste lets the pup attack"
    );
    let a = attackers(&mut d)[0];
    d.respond(a);
    d.done_declaring();
    d.advance_until(|d| d.life(1) < 20);
    assert_eq!(d.life(1), 19);
    assert!(
        d.g.view(Audience::Omniscient)
            .battlefield
            .iter()
            .any(|o| matches!(o, tcg_engine::ObjView::Known(k) if k.id == pup && k.tapped))
    );

    // A bear cast this turn can't attack (302.6), but can next turn.
    to_main(&mut d, 0);
    assert!(d.play_named_land("Forest"));
    assert!(d.cast("Bramble Bear", |_| true), "seed must give a bear by turn 3");
    resolve(&mut d);
    let bear = d.find("Bramble Bear", 0).unwrap();
    to_attack(&mut d);
    assert!(!attackers(&mut d).iter().any(|r| matches!(r, Response::Attack { attacker, .. } if *attacker == bear)));
    d.respond(Response::Done);
    to_main(&mut d, 0);
    to_attack(&mut d);
    assert!(attackers(&mut d).iter().any(|r| matches!(r, Response::Attack { attacker, .. } if *attacker == bear)));
}

/// CR: 702.9b, 702.17b, 702.3b, 702.20b, 509.1b
#[test]
fn flying_reach_defender_vigilance() {
    let db = mvp_db();
    let p0: &[(&str, u32)] = &[("Plains", 22), ("Cliffside Roc", 18)];
    let p1: &[(&str, u32)] = &[("Island", 10), ("Forest", 10), ("Brinewatch Sentry", 10), ("Bramble Bear", 10)];
    let mut d = Driver::start(db.clone(), setup(&db, p0, p1, 12));
    for t in 0..7 {
        let p = (t % 2) as u8;
        to_main(&mut d, p);
        d.play_land();
        if p == 1 {
            while d.cast("Brinewatch Sentry", |_| true) || d.cast("Bramble Bear", |_| true) {
                resolve(&mut d);
            }
        }
        d.respond(Response::Pass);
    }
    to_main(&mut d, 0);
    assert!(d.cast("Cliffside Roc", |_| true), "four plains by turn 7");
    resolve(&mut d);
    let roc = d.find("Cliffside Roc", 0).unwrap();
    // Next turn: attack with the Roc.
    next_main(&mut d, 1);
    // Defender: the Sentry is never offered as an attacker.
    to_attack(&mut d);
    let sentry = d.find("Brinewatch Sentry", 1);
    assert!(sentry.is_some(), "seed must give player 1 a sentry");
    assert!(
        !attackers(&mut d).iter().any(|r| matches!(r, Response::Attack { attacker, .. } if Some(*attacker) == sentry))
    );
    d.respond(Response::Done);
    to_main(&mut d, 0);
    to_attack(&mut d);
    d.respond(Response::Attack { attacker: roc, defender: PlayerId(1) });
    d.done_declaring();
    // Vigilance: the Roc doesn't tap.
    assert!(
        !d.g.view(Audience::Omniscient)
            .battlefield
            .iter()
            .any(|o| matches!(o, tcg_engine::ObjView::Known(k) if k.id == roc && k.tapped))
    );
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareBlocker));
    let blocks: Vec<_> = d.legal().into_iter().filter(|r| matches!(r, Response::Block { .. })).collect();
    let bear = d.find("Bramble Bear", 1);
    assert!(
        blocks.iter().any(|r| matches!(r, Response::Block { blocker, .. } if Some(*blocker) == sentry)),
        "reach blocks flying"
    );
    let bear = bear.expect("seed must give player 1 a bear");
    assert!(
        !blocks.iter().any(|r| matches!(r, Response::Block { blocker, .. } if *blocker == bear)),
        "no reach, no block"
    );
}

/// CR: 510.1c, 510.2, 704.5g
#[test]
fn attacker_divides_damage_among_blockers() {
    let db = mvp_db();
    let p0: &[(&str, u32)] = &[("Mountain", 20), ("Hill Ogre", 20)];
    let mut d = Driver::start(db.clone(), setup(&db, p0, BEARS, 6));
    for t in 0..8 {
        let p = (t % 2) as u8;
        to_main(&mut d, p);
        d.play_land();
        if p == 1 {
            while d.cast("Bramble Bear", |_| true) {
                resolve(&mut d);
            }
        }
        d.respond(Response::Pass);
    }
    to_main(&mut d, 0);
    assert!(d.cast("Hill Ogre", |_| true));
    resolve(&mut d);
    next_main(&mut d, 1);
    next_main(&mut d, 0);
    let ogre = d.find("Hill Ogre", 0).unwrap();
    to_attack(&mut d);
    d.respond(Response::Attack { attacker: ogre, defender: PlayerId(1) });
    d.done_declaring();
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::DeclareBlocker));
    let blocks: Vec<_> = d.legal().into_iter().filter(|r| matches!(r, Response::Block { .. })).collect();
    assert!(blocks.len() >= 2, "seed must give player 1 two bears");
    d.respond(blocks[0]);
    let second = d.legal().into_iter().find(|r| matches!(r, Response::Block { .. })).unwrap();
    d.respond(second);
    d.done_declaring();
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::AssignCombatDamage { .. }));
    let DecisionKind::AssignCombatDamage { min, max, .. } = d.pending().kind else { unreachable!() };
    assert_eq!((min, max), (0, 3));
    assert_eq!(d.legal(), (0..=3).map(Response::Number).collect::<Vec<_>>(), "free division, no lethal ordering");
    d.respond(Response::Number(2)); // 2 to the first bear, 1 to the second
    d.advance_until(|d| d.pending().kind == DecisionKind::Priority);
    let bears_dead = d.graveyard_names(1).iter().filter(|n| *n == "Bramble Bear").count();
    assert_eq!(bears_dead, 1);
    assert!(d.find("Hill Ogre", 0).is_none(), "two bears deal 4 to a 3/3");
}

/// CR: 704.5b, 103.8a, 104.2a
#[test]
fn drawing_from_an_empty_library_loses() {
    let db = mvp_db();
    let mut d = Driver::start(db.clone(), setup(&db, &[("Forest", 8)], &[("Forest", 8)], 7));
    d.advance_until(|_| false);
    let Status::Over(o) = d.g.status() else { panic!() };
    // P0 skips its first draw (103.8a), so P1 is first to draw from an empty library (turn 4).
    assert_eq!(o.winners, [PlayerId(0)]);
    assert_eq!(o.losers, [(PlayerId(1), LossReason::EmptyLibrary)]);
    assert_eq!(d.g.turn_number(), 4);
}

/// CR: 104.3a
#[test]
fn concession() {
    let db = mvp_db();
    let mut d = Driver::start(db.clone(), setup(&db, BOLTS, BEARS, 8));
    d.g.concede(PlayerId(0)).unwrap();
    let Status::Over(o) = d.g.status() else { panic!() };
    assert_eq!(o.winners, [PlayerId(1)]);
    assert!(d.g.concede(PlayerId(1)).is_err());
    let r = d.g.replay();
    assert_eq!(Game::from_replay(db, &r).unwrap().state_hash(), d.g.state_hash());
}

/// CR: 103.1, 103.4, 103.5
#[test]
fn london_mulligan() {
    let db = mvp_db();
    let mut g = Game::new(db.clone(), setup(&db, BOLTS, BEARS, 9)).unwrap();
    let id = |g: &Game| match g.status() {
        Status::Pending(p) => p.clone(),
        _ => panic!(),
    };
    assert_eq!(id(&g).kind, DecisionKind::ChooseStartingPlayer);
    g.respond(id(&g).id, Response::Player(PlayerId(1))).unwrap();
    // Starting player declares first.
    assert_eq!((id(&g).player, id(&g).kind), (PlayerId(1), DecisionKind::Mulligan));
    g.respond(id(&g).id, Response::Mulligan).unwrap();
    assert_eq!(id(&g).player, PlayerId(0));
    g.respond(id(&g).id, Response::Keep).unwrap();
    // After the simultaneous mulligan, P1 decides again and keeps: one card goes to the bottom.
    assert_eq!((id(&g).player, id(&g).kind), (PlayerId(1), DecisionKind::Mulligan));
    g.respond(id(&g).id, Response::Keep).unwrap();
    assert_eq!(id(&g).kind, DecisionKind::PutOnBottom { n: 1 });
    let mut legal = Vec::new();
    g.legal(&mut legal);
    assert_eq!(legal.len(), 7);
    g.respond(id(&g).id, legal[0]).unwrap();
    let v = g.view(Audience::Omniscient);
    assert_eq!(v.players[1].hand.len(), 6);
    assert_eq!(v.players[1].library, 34);
    assert_eq!(v.active, PlayerId(1));
}

/// CR: 514.1, 402.2
#[test]
fn cleanup_discards_to_hand_size() {
    let db = mvp_db();
    let mut d = Driver::start(db.clone(), setup(&db, &[("Bramble Bear", 20)], &[("Bramble Bear", 20)], 10));
    d.advance_until(|d| matches!(d.pending().kind, DecisionKind::ChooseObjects { .. }));
    let p = d.pending();
    assert_eq!(p.player, PlayerId(1), "P0 skipped its draw; P1 has 8 cards at its first cleanup");
    assert_eq!(
        p.kind,
        DecisionKind::ChooseObjects { reason: tcg_engine::ChoiceReason::DiscardToHandSize, min: 1, max: 1 }
    );
    let r = d.legal()[0];
    d.respond(r);
    assert_eq!(d.g.view(Audience::Omniscient).players[1].hand.len(), 7);
}

/// CR: 305.2, 305.6, 500.4, 605.3a
#[test]
fn lands_and_mana() {
    let db = mvp_db();
    let mut d = Driver::start(db.clone(), setup(&db, BOLTS, BEARS, 11));
    to_main(&mut d, 0);
    assert!(d.play_land());
    assert!(!d.legal().iter().any(|r| matches!(r, Response::PlayLand(_))), "one land per turn");
    assert!(d.pick(|r| matches!(r, Response::ActivateMana { mana: tcg_ir::ManaType::R, .. })));
    assert_eq!(d.g.view(Audience::Omniscient).players[0].pool, [tcg_ir::ManaType::R]);
    d.respond(Response::Pass);
    d.advance_until(|d| d.g.view(Audience::Omniscient).step != Step::Main1);
    assert!(d.g.view(Audience::Omniscient).players[0].pool.is_empty(), "mana empties between steps");
}

/// CR: 601.2
/// Illegal-action reversal: everything since announcement is undone.
#[test]
fn cancelling_a_cast_reverses_everything() {
    let mut d = bolts_vs_bear(1);
    next_main(&mut d, 0);
    let before = d.g.state_hash();
    let hand_before = d.g.view(Audience::Omniscient).players[0].hand.clone();
    let cast = d.legal().into_iter().find(|r| matches!(r, Response::Cast(_))).unwrap();
    d.respond(cast);
    d.pick(|r| matches!(r, Response::Target(TargetRef::Player(_))));
    assert!(d.pick(|r| matches!(r, Response::ActivateMana { .. })));
    assert!(matches!(d.pending().kind, DecisionKind::PayCost { .. }));
    d.respond(Response::Cancel);
    assert_eq!(d.g.state_hash(), before);
    assert_eq!(d.g.view(Audience::Omniscient).players[0].hand, hand_before);
}

/// Capability gating (SPEC §10.6): unsupported features are named with their CR section.
#[test]
fn unsupported_cards_are_rejected_loudly() {
    use tcg_ir::*;
    let mut kiln = build::creature("Kiln Keeper", "{1}{R}", "goblin", 1, 1, &[]);
    kiln.faces[0].abilities.push(AbilityDef::Activated {
        // A mana ability with a mana cost is still gated (605).
        cost: Cost { mana: Some(build::mana("{1}").unwrap()), tap: true, sacrifice_self: false },
        effect: Effect {
            body: vec![build::act(Action::AddMana { mana: build::mana("{R}").unwrap() })],
            ..Default::default()
        },
        timing: Timing::Instant,
        mana: true,
    });
    // Event-based triggers ("whenever a creature dies") are still gated.
    let mut herald = build::creature("Grim Witness", "{2}{B}", "spirit", 2, 2, &[]);
    herald.faces[0].abilities.push(AbilityDef::Triggered {
        trigger: TriggerSpec::Whenever { event: EventKind::ZoneChanged, subject: Selector::Type(CardType::Creature) },
        condition: None,
        effect: Effect {
            body: vec![build::act(Action::Draw { who: PlayerRef::You, n: Quantity::Const(1) })],
            ..Default::default()
        },
    });
    let gale = build::creature(
        "Gale Strider",
        "{2}{U}",
        "elemental",
        2,
        2,
        &[
            Keyword::Flying,
            Keyword::Ward(Cost { mana: Some(build::mana("{2}").unwrap()), tap: false, sacrifice_self: false }),
        ],
    );
    for (card, rule) in [(kiln, "605"), (herald, "603.2"), (gale, "702.21")] {
        let mut set = CardSet::new(vec![card.clone()]);
        analysis::finalize(&mut set);
        match tcg_engine::CardDb::from_ir(set.clone(), &tcg_engine::capabilities()) {
            Err(tcg_engine::DbError::Unsupported { rule: r, .. }) => assert_eq!(r, rule, "{}", card.name),
            other => panic!("{} should be rejected, got {other:?}", card.name),
        }
        // With --allow-unsupported the db builds, but decks containing the card are rejected.
        let db = std::sync::Arc::new(
            tcg_engine::CardDb::from_ir(set, &tcg_engine::capabilities().allowing_unsupported()).unwrap(),
        );
        let s = GameSetup::new(vec![PlayerSetup::new(vec![tcg_ir::CardId(0)]), PlayerSetup::new(vec![])], 0);
        assert!(matches!(Game::new(db, s), Err(SetupError::UnplayableCard(_))));
    }
}

/// SPEC §10.1/§10.6: the IR's attached analysis must match the engine's.
#[test]
fn analysis_mismatch_is_rejected() {
    let mut cards = mvp_cards();
    if let tcg_ir::AbilityDef::Spell(e) = &mut cards[6].faces[0].abilities[0] {
        e.info.reads = tcg_ir::FieldSet::EMPTY;
    }
    let r = tcg_engine::CardDb::from_ir(tcg_ir::CardSet::new(cards), &tcg_engine::capabilities());
    assert!(matches!(r, Err(tcg_engine::DbError::AnalysisMismatch { .. })));
}

/// Multiplayer (CR 800) is not supported yet: rejected, not approximated (P1).
#[test]
fn multiplayer_is_rejected_for_now() {
    let db = mvp_db();
    let s = GameSetup::new(vec![PlayerSetup::new(vec![]), PlayerSetup::new(vec![]), PlayerSetup::new(vec![])], 0);
    assert_eq!(Game::new(db, s).err(), Some(SetupError::UnsupportedPlayerCount(3)));
}
