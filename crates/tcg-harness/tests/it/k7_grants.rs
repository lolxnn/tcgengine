//! Granting abilities (docs/architectures/granting-abilities.md): instances with arguments and
//! provenance, inline quoted abilities closed over what they capture, keywords with
//! arguments, casting permissions and alternative costs.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn equip(d: &mut Driver, equipment: ObjectId, to: ObjectId) {
    d.activate(equipment);
    d.answer(Response::Target(TargetChoice::Object(to)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
}

/// Two Blazing Torches on one creature: two instances of the same granted ability, each
/// closed over its own Torch (the captured referent), told apart by `nth`.
/// CR: 113.10, 613.1f
#[test]
fn captured_referent_per_instance() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear", "Blazing Torch", "Blazing Torch"], vec!["Plains"; 2]].concat(),
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    let torches: Vec<ObjectId> = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Blazing Torch"))
        .map(|o| o.id)
        .collect();
    for &t in &torches {
        let act = legal(&d)
            .into_iter()
            .find(|r| matches!(r, Response::Activate { source, .. } if *source == t))
            .expect("equip");
        d.answer(act);
        d.answer(Response::Target(TargetChoice::Object(bear)));
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
    }
    let granted: Vec<Response> =
        legal(&d).into_iter().filter(|r| matches!(r, Response::Activate { source, .. } if *source == bear)).collect();
    assert_eq!(granted.len(), 2, "one instance per Torch: {granted:?}");
    // The second instance sacrifices the Torch that granted it.
    let second = granted.iter().find(|r| matches!(r, Response::Activate { nth: 1, .. })).expect("nth 1").clone();
    d.answer(second);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    // Its cost can only sacrifice its own Torch (the second one attached).
    let mut offered = None;
    for _ in 0..10 {
        match d.pending() {
            DecisionKind::ChooseObject { from, .. } => {
                offered = Some(from.clone());
                d.answer(Response::Object(from[0]));
            }
            DecisionKind::Pay { .. } => {
                let part = legal(&d).into_iter().find(|r| matches!(r, Response::PayPart(_))).expect("a part");
                d.answer(part);
            }
            DecisionKind::ManaAbilities => d.answer(Response::Done),
            _ => break,
        }
    }
    assert_eq!(offered, Some(vec![torches[1]]), "only the Torch that granted this instance");
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[1].life, 18);
    let left: Vec<ObjectId> = torches.iter().copied().filter(|t| v.battlefield.iter().any(|o| o.id == *t)).collect();
    assert_eq!(left, vec![torches[0]], "the second Torch was sacrificed, the first stays");
    let _ = equip;
}

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

/// A granted mana ability can be activated, and counts as mana the player could have: Chromatic
/// Lantern's on a Plains, and Goldspan Dragon's two mana on a Treasure.
/// CR: 605.1a, 605.3a, 613.1f
#[test]
fn granted_mana_abilities() {
    let offered = |d: &tcg_harness::Driver, spell: &str| {
        let mut l = Vec::new();
        d.game.legal(&mut l);
        let s = d.find(P0, spell, false);
        l.contains(&Response::Cast(s))
    };
    for (lantern, castable) in [(true, true), (false, false)] {
        let mut battlefield = vec!["Plains", "Plains"];
        if lantern {
            battlefield.push("Chromatic Lantern");
        }
        // {1}{R}{R}: the Lantern's own mana and two Plains.
        let d = tcg_harness::scenario(
            Spec { battlefield, hand: vec!["Hordeling Outburst"], ..Spec::default() },
            Spec::default(),
        );
        assert_eq!(offered(&d, "Hordeling Outburst"), castable, "with the Lantern: {lantern}");
    }
    let src = r#"(card "Test Gift" (cost {0}) (types sorcery) (spell (create-treasures 1)))"#;
    for (dragon, castable) in [(true, true), (false, false)] {
        let battlefield = if dragon { vec!["Goldspan Dragon"] } else { vec![] };
        let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
        let mut d = tcg_harness::scenario_with(
            tcg_lang::compile_source(src, &prelude).unwrap(),
            Spec { battlefield, hand: vec!["Test Gift", "Grizzly Bears"], ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, "Test Gift", &[], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        assert_eq!(offered(&d, "Grizzly Bears"), castable, "a Treasure's two mana: {dragon}");
    }
}

/// Snapcaster Mage: a granted keyword with an argument evaluated for the card ("its mana
/// cost"); the card is then castable from the graveyard for that cost (a permission coupled
/// with an alternative cost), and exiled after (the rider on its cast record).
/// CR: 702.34a, 601.3, 118.9, 611.2c
#[test]
fn granted_flashback() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Island"; 2], vec!["Mountain"]].concat(),
            hand: vec!["Snapcaster Mage"],
            graveyard: vec!["Shock"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let shock = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    assert!(!legal(&d).contains(&Response::Cast(shock)), "no flashback yet");
    d.cast(P0, "Snapcaster Mage", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Object(shock)));
    d.pass_until(|g| g.stack_len() == 0);
    assert!(d.game.chars(shock).is_some_and(|c| c.has("flashback")), "it has flashback");
    assert!(legal(&d).contains(&Response::Cast(shock)), "castable for {{R}} from the graveyard");
    d.answer(Response::Cast(shock));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[1].life, 18);
    assert!(v.players[0].graveyard.is_empty() && v.exile.len() == 1, "exiled, not put into the graveyard");
}

/// Rooftop Storm: an alternative cost from a static ability, offered as a choice (601.2b);
/// no permission is involved (the creature is cast from the hand).
/// CR: 118.9, 601.2b
#[test]
fn alternative_cost_choice() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Rooftop Storm"],
            hand: vec!["Stitched Drake"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let drake = d.find(P0, "Stitched Drake", false);
    assert!(legal(&d).contains(&Response::Cast(drake)), "castable for {{0}} (no lands)");
    d.answer(Response::Cast(drake));
    // Only the alternative cost can be paid: no choice to make.
    let bear = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.pay(vec![Response::Object(bear)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Stitched Drake"))
    );
    // With lands, both ways are payable: the player chooses.
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Rooftop Storm"], vec!["Island"; 3]].concat(),
            hand: vec!["Stitched Drake"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let drake = d.find(P0, "Stitched Drake", false);
    d.answer(Response::Cast(drake));
    assert!(
        pending(&d.game, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::CastingCost, max: 1, .. })),
        "{:?}",
        d.pending()
    );
    d.answer(Response::Number(1));
    let bear = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.pay(vec![Response::Object(bear)]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(
        v.battlefield.iter().filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Island")).all(|o| !o.tapped),
        "{{0}} paid"
    );
}

/// Skaab Ruinator: a permission without an alternative cost ("you may cast this card from your
/// graveyard"); it isn't exiled afterwards.
/// CR: 601.3
#[test]
fn permission_without_alternative_cost() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island"; 3],
            graveyard: vec!["Skaab Ruinator", "Runeclaw Bear", "Siege Mastodon", "Elite Vanguard"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let ruinator = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    assert!(legal(&d).contains(&Response::Cast(ruinator)));
    d.answer(Response::Cast(ruinator));
    let others: Vec<Response> =
        d.game.view(Audience::Omniscient).players[0].graveyard.iter().map(|o| Response::Object(o.id)).collect();
    d.pay(others);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.battlefield.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Skaab Ruinator")));
    assert_eq!(v.exile.len(), 3, "the three creature cards");
}

/// Runic Repetition: "an exiled card with flashback" reads the keyword on a card in exile.
/// CR: 702.34a
#[test]
fn has_flashback_in_exile() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Mountain"; 2], vec!["Island"; 6]].concat(),
            hand: vec!["Runic Repetition"],
            graveyard: vec!["Desperate Ravings"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let ravings = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.answer(Response::Cast(ravings));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0 && !pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. })));
    let exiled = d.game.view(Audience::Omniscient).exile.first().map(|o| o.id).expect("exiled by flashback");
    d.cast(P0, "Runic Repetition", &[TargetChoice::Object(exiled)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(
        d.game.view(Audience::Omniscient).players[0]
            .hand
            .iter()
            .any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Desperate Ravings"))
    );
}

/// Grant by query copies instances with their arguments: Experiment Kraj gets the ability a
/// Blazing Torch granted the Bear; Kraj's instance still names that Torch (the captured
/// referent) while its provenance is Kraj's static ability.
/// CR: 613.1f, 113.10
#[test]
fn query_grant_keeps_referents() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Experiment Kraj", "Runeclaw Bear", "Blazing Torch"], vec!["Plains"; 2]].concat(),
            ..Spec::default()
        },
        Spec::default(),
    );
    let kraj = d.find(P0, "Experiment Kraj", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let torch = d.find(P0, "Blazing Torch", true);
    equip(&mut d, torch, bear);
    // Kraj puts a +1/+1 counter on the Bear: the Bear's abilities become Kraj's too.
    let counter = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, card, .. } if *source == kraj && d.game.db().get(*card).is_some_and(|c| c.name == "Experiment Kraj")))
        .expect("Kraj's own ability");
    d.answer(counter);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    // Next turn, Kraj is untapped: it has the Torch's granted ability.
    d.pass_until(|g| g.active_player() == P1);
    d.pass_until(|g| {
        g.active_player() == P0
            && g.step() == Some(Step::PrecombatMain)
            && g.stack_len() == 0
            && g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority))
    });
    let borrowed = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, card, .. } if *source == kraj && d.game.db().get(*card).is_some_and(|c| c.name == "Blazing Torch")))
        .expect("the Torch's ability, by query");
    d.answer(borrowed);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    let mut offered = None;
    for _ in 0..10 {
        match d.pending() {
            DecisionKind::ChooseObject { from, .. } => {
                offered = Some(from.clone());
                d.answer(Response::Object(from[0]));
            }
            DecisionKind::Pay { .. } => {
                let part = legal(&d).into_iter().find(|r| matches!(r, Response::PayPart(_))).expect("a part");
                d.answer(part);
            }
            DecisionKind::ManaAbilities => d.answer(Response::Done),
            _ => break,
        }
    }
    assert_eq!(offered, Some(vec![torch]), "Kraj's copy still sacrifices that Torch");
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[1].life, 18);
    assert!(v.battlefield.iter().find(|o| o.id == kraj).is_some_and(|o| o.tapped), "Kraj tapped ({{T}}: this is Kraj)");
}
