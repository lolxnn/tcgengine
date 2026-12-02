//! Master plan step 6: the runtime invariants (`tcg_kernel::invariants`), and scenarios for the
//! cases the random games don't reach (`docs/reports/2026-12-02-step-6-invariants.md`).

use tcg_harness::{P0, P1, Spec, scenario, scenario_with};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

/// 2b's candidates: a state-based action replaced or forbidden into nothing (704.3 repeats the
/// check only if actions were performed), and regeneration against deathtouch.
const SBA: &str = r#"
(card "Test Wall" (cost {0}) (types creature) (pt 0 2) (static (forbid (destroyed _ (is this)))))
(card "Test Troll" (cost {0}) (types creature) (pt 2 2) (activated (cost {0}) (regenerate this)))
(card "Test Shock" (cost {0}) (types instant) (spell (target t (permanents)) (damage this 3 t)))
(card "Test Sting" (cost {0}) (types instant) (keyword deathtouch)
  (spell (target t (permanents)) (damage this 1 t)))
"#;

fn sba_scenario(p0_battlefield: &str, p1_hand: &str) -> tcg_harness::Driver {
    scenario_with(
        cards(SBA),
        Spec { battlefield: vec![p0_battlefield], hand: vec![p1_hand], ..Spec::default() },
        Spec::default(),
    )
}

/// A creature that can't be destroyed, with lethal damage: 704.5g's destruction can't happen
/// (101.2), so the check performs nothing and isn't repeated (704.3); the game goes on and the
/// creature stays, its damage marked. In checked mode, 2b would name a check that repeats.
/// CR: 704.3, 704.5g, 101.2, 614.17
#[test]
fn lethal_damage_on_a_creature_that_cant_be_destroyed_doesnt_loop() {
    let mut d = sba_scenario("Test Wall", "Test Shock");
    let wall = d.find(P0, "Test Wall", true);
    d.cast(P0, "Test Shock", &[TargetChoice::Object(wall)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let o = v.battlefield.iter().find(|o| o.id == wall).expect("the Wall stays");
    assert_eq!(o.damage, 3);
    assert!(d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
}

/// The same with deathtouch (704.5h).
/// CR: 704.3, 704.5h, 101.2
#[test]
fn deathtouch_on_a_creature_that_cant_be_destroyed_doesnt_loop() {
    let mut d = sba_scenario("Test Wall", "Test Sting");
    let wall = d.find(P0, "Test Wall", true);
    d.cast(P0, "Test Sting", &[TargetChoice::Object(wall)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(d.game.battlefield().contains(&wall), "the Wall stays");
    assert!(d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    // 514.2: the cleanup step removes the damage (checked: none at the next turn's start).
    d.pass_until(|g| g.turn_number() == 2);
    assert!(d.game.battlefield().contains(&wall));
}

/// Regeneration replaces 704.5h's destruction (701.19a); the deathtouch damage was dealt before
/// that check, so the next check doesn't destroy the creature again (704.5h: "since the last time
/// state-based actions were checked").
/// CR: 701.19a, 704.5h, 704.3
#[test]
fn regeneration_against_deathtouch_holds() {
    let mut d = sba_scenario("Test Troll", "Test Sting");
    let troll = d.find(P0, "Test Troll", true);
    d.activate(troll);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P0, "Test Sting", &[TargetChoice::Object(troll)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let o = v.battlefield.iter().find(|o| o.id == troll).expect("regenerated, the Troll stays");
    assert!(o.tapped, "regeneration taps it");
    assert_eq!(o.damage, 0, "and removes its damage");
    let _ = P1;
}

/// Invariant 4's hidden-zone captures (an effect binding what it moved into a library or a hand;
/// 400.7j speaks of public zones), gathered over random games for a judgement by the rules: run
/// with `--ignored`, `TCG_SEEDS` games. Each distinct line is printed with its count.
#[test]
#[ignore]
fn hidden_zone_captures_over_random_games() {
    let db = tcg_harness::db();
    let n = std::env::var("TCG_SEEDS").ok().and_then(|s| s.parse().ok()).unwrap_or(30u64);
    let flags = tcg_harness::par_seeds(0..n, |seed| {
        let mut g = Game::new(db.clone(), tcg_harness::random_setup(&db, seed, Limits::default())).unwrap();
        g.set_checked(true);
        let mut rng = tcg_base::Pcg64::new(u128::from(seed), 3);
        let mut buf = Vec::new();
        let mut out = Vec::new();
        while let Some(r) = tcg_harness::random_response(&g, &mut rng, &mut buf) {
            let id = g.pending().unwrap().id;
            g.respond(id, r).unwrap();
            out.extend(g.take_capture_flags().into_iter().map(|f| format!("seed {seed}: {f}")));
        }
        out
    });
    let mut all: Vec<String> = flags.into_iter().flatten().collect();
    all.sort();
    for f in &all {
        println!("{f}");
    }
    println!("{} hidden-zone captures", all.len());
}

fn on_battlefield(d: &tcg_harness::Driver, name: &str) -> Vec<ObjectId> {
    d.game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == name))
        .map(|o| o.id)
        .collect()
}

/// An Equipment that leaves and returns while its equip ability is on the stack is a new object
/// (400.7): the ability's source is gone, so it attaches nothing, and the new Equipment stays
/// unattached (a follow to the new object would need a reason: none applies).
/// CR: 400.7, 702.6a, 701.3b
#[test]
fn equip_of_an_equipment_that_was_flickered_does_nothing() {
    let mut d = scenario(
        Spec {
            battlefield: vec![
                "Greatsword",
                "Runeclaw Bear",
                "Plains",
                "Plains",
                "Plains",
                "Island",
                "Island",
                "Island",
            ],
            hand: vec!["Ghostly Flicker"],
            ..Spec::default()
        },
        Spec::default(),
    );
    assert!(d.game.checked(), "scenarios run checked");
    let sword = d.find(P0, "Greatsword", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let plains = d.find(P0, "Plains", true);
    d.activate(sword);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    assert_eq!(d.game.stack_len(), 1, "the equip ability waits");
    d.cast(P0, "Ghostly Flicker", &[TargetChoice::Object(sword), TargetChoice::Object(plains)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let new = on_battlefield(&d, "Greatsword");
    assert_eq!(new.len(), 1);
    assert_ne!(new[0], sword, "a new object");
    let v = d.game.view(Audience::Omniscient);
    let o = v.battlefield.iter().find(|o| o.id == new[0]).unwrap();
    assert_eq!(o.attached, None, "the new Greatsword isn't attached by the old one's ability");
    assert_eq!(d.game.chars(bear).unwrap().power, Some(2));
    // The ability proposes no attachment at all (the old Equipment is gone, 701.3b); were one
    // proposed, `follow` would refuse it: the flicker's move isn't of its batch (122.6).
    assert!(!d.game.events(Audience::Omniscient).iter().any(|e| matches!(e, Event::Attach { .. })));
}
