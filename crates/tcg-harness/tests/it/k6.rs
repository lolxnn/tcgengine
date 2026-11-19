//! K6 scenarios: the mechanics added for M12 (wave 2), one card each, through the protocol.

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

fn on_battlefield(d: &Driver, name: &str) -> Vec<ObjectId> {
    d.game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == name))
        .map(|o| o.id)
        .collect()
}

fn targets(d: &mut Driver, p: PlayerId, spell: &str) -> Vec<TargetChoice> {
    let card = d.find(p, spell, false);
    d.answer(Response::Cast(card));
    let DecisionKind::ChooseTarget { among, .. } = d.pending() else { panic!("{:?}", d.pending()) };
    d.answer(Response::Cancel);
    among
}

/// CR: 702.11b, 702.16b
#[test]
fn hexproof_and_protection_against_targets() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
        Spec { battlefield: vec!["Sacred Wolf", "Runeclaw Bear"], ..Spec::default() },
    );
    let wolf = d.find(P1, "Sacred Wolf", true);
    let bear = d.find(P1, "Runeclaw Bear", true);
    let among = targets(&mut d, P0, "Shock");
    assert!(!among.contains(&TargetChoice::Object(wolf)) && among.contains(&TargetChoice::Object(bear)));
}

/// CR: 702.12b, 704.5g
#[test]
fn indestructible_survives_wrath() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear"], vec!["Plains"; 10]].concat(),
            hand: vec!["Aegis Angel", "Wrath of God"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Aegis Angel", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P0, "Wrath of God", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(on_battlefield(&d, "Runeclaw Bear"), vec![bear], "indestructible");
    assert!(on_battlefield(&d, "Aegis Angel").is_empty());
}

/// CR: 702.14c, 509.1b
#[test]
fn islandwalk_and_unblockable() {
    let mut d = scenario(
        Spec { battlefield: vec!["Lurking Crocodile", "Tormented Soul"], ..Spec::default() },
        Spec { battlefield: vec!["Island", "Runeclaw Bear"], ..Spec::default() },
    );
    let croc = d.find(P0, "Lurking Crocodile", true);
    let soul = d.find(P0, "Tormented Soul", true);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: croc, defender: P1 });
    d.answer(Response::Attack { attacker: soul, defender: P1 });
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P1), 17, "no block was possible");
}

/// CR: 301.5, 702.6a, 702.6b
#[test]
fn equipment_attaches_and_follows_its_creature() {
    let mut d = scenario(
        Spec { battlefield: vec!["Greatsword", "Runeclaw Bear", "Plains", "Plains", "Plains"], ..Spec::default() },
        Spec::default(),
    );
    let sword = d.find(P0, "Greatsword", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.activate(sword);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.chars(bear).unwrap().power, Some(5));
}

/// CR: 607.2a, 610.3
#[test]
fn oblivion_ring_returns_its_linked_card() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains", "Plains", "Plains"], hand: vec!["Oblivion Ring"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Forest", "Forest"], hand: vec!["Naturalize"], ..Spec::default() },
    );
    d.cast(P0, "Oblivion Ring", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pass_until(|g| g.stack_len() == 0);
    assert!(on_battlefield(&d, "Runeclaw Bear").is_empty());
    d.answer(Response::Pass);
    let ring = d.find(P0, "Oblivion Ring", true);
    d.cast(P1, "Naturalize", &[TargetChoice::Object(ring)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(on_battlefield(&d, "Runeclaw Bear").len(), 1, "the leaves trigger returned it");
}

/// CR: 601.2i, 603.2
#[test]
fn cast_triggers() {
    let mut d = scenario(
        Spec { battlefield: vec!["Dragon's Claw", "Mountain"], hand: vec!["Shock"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (21, 18));
}

/// CR: 611.3a
#[test]
fn conditional_static() {
    let d = scenario(Spec { battlefield: vec!["Griffin Rider"], ..Spec::default() }, Spec::default());
    let rider = d.find(P0, "Griffin Rider", true);
    assert_eq!(d.game.chars(rider).unwrap().power, Some(1));
    let d =
        scenario(Spec { battlefield: vec!["Griffin Rider", "Assault Griffin"], ..Spec::default() }, Spec::default());
    let rider = d.find(P0, "Griffin Rider", true);
    let c = d.game.chars(rider).unwrap();
    assert!(c.power == Some(4) && c.has("flying"));
}

/// CR: 502.3, 101.2
#[test]
fn doesnt_untap_during_the_next_untap_step() {
    let mut d = scenario(
        Spec { battlefield: vec!["Arbalest Elite", "Plains", "Plains", "Plains"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let elite = d.find(P0, "Arbalest Elite", true);
    // P1 attacks on turn 2; P0 shoots the attacker.
    d.pass_until(|g| {
        g.turn_number() == 2 && pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers)))
    });
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.answer(Response::Attack { attacker: bear, defender: P0 });
    d.pass_until(|g| g.step() == Some(Step::DeclareBlockers) || pending(g, |k| matches!(k, DecisionKind::Declare(_))));
    d.pass_until(|g| {
        g.step() == Some(Step::DeclareBlockers)
            && g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority))
    });
    d.activate(elite);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    let tapped = d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == elite && o.tapped);
    assert!(tapped, "it didn't untap in P0's next untap step");
    d.pass_until(|g| g.turn_number() == 5 && g.step() == Some(Step::PrecombatMain));
    let tapped = d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == elite && o.tapped);
    assert!(!tapped, "only that one untap step");
}

/// CR: 305.2, 106.1
#[test]
fn extra_land_drops_and_variable_mana() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Rites of Flourishing", "Elvish Archdruid", "Llanowar Elves"],
            hand: vec!["Forest", "Forest"],
            ..Spec::default()
        },
        Spec::default(),
    );
    for _ in 0..2 {
        let land = d.find(P0, "Forest", false);
        d.answer(Response::PlayLand(land));
    }
    let druid = d.find(P0, "Elvish Archdruid", true);
    let l = legal(&d);
    let r = l.iter().find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == druid)).unwrap().clone();
    d.answer(r);
    assert_eq!(d.game.pool(P0)[4], 2, "{{G}} for each of two Elves");
}

/// CR: 702.16e, 615.12, 101.2
#[test]
fn combust_cant_be_countered() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain", "Mountain"], hand: vec!["Combust"], ..Spec::default() },
        Spec {
            battlefield: vec!["Siege Mastodon", "Island", "Island", "Island"],
            hand: vec!["Cancel"],
            ..Spec::default()
        },
    );
    let mastodon = d.find(P1, "Siege Mastodon", true);
    d.cast(P0, "Combust", &[TargetChoice::Object(mastodon)], vec![]);
    let combust = d.game.stack_top().unwrap();
    d.answer(Response::Pass);
    d.cast(P1, "Cancel", &[TargetChoice::Object(combust)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(on_battlefield(&d, "Siege Mastodon").is_empty(), "Combust resolved");
}
