//! Fixes found by the K8 probe's agents: subtypes replaced by set (205.1a).

use tcg_harness::{Driver, P0, Spec, repo_root, scenario};
use tcg_ir::CardType;
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn idle(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
}

/// Setting a creature type replaces creature types only: an Equipment made a creature, then a
/// Frog, is still an Equipment (h1-08's report of Fog on the Barrow-Downs).
/// CR: 205.1a, 205.3g, 205.3m
#[test]
fn setting_a_creature_type_keeps_other_subtypes() {
    let mut d = scenario(
        Spec {
            // Swamps first: the driver taps lands in order.
            battlefield: [vec!["Swamp"; 2], vec!["Island"; 6], vec!["Sword of Body and Mind"]].concat(),
            hand: vec!["Tezzeret, Agent of Bolas", "Turn to Frog"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let sword = d.find(P0, "Sword of Body and Mind", true);
    d.cast(P0, "Tezzeret, Agent of Bolas", &[], vec![]);
    idle(&mut d);
    let tez = d.find(P0, "Tezzeret, Agent of Bolas", true);
    let acts: Vec<Response> =
        legal(&d).into_iter().filter(|r| matches!(r, Response::Activate { source, .. } if *source == tez)).collect();
    d.answer(acts[1].clone()); // −1: target artifact becomes a 5/5 artifact creature
    d.answer(Response::Target(TargetChoice::Object(sword)));
    d.pay(vec![]); // the loyalty cost
    idle(&mut d);
    assert!(d.game.chars(sword).unwrap().is(CardType::Creature));
    d.cast(P0, "Turn to Frog", &[TargetChoice::Object(sword)], vec![]);
    idle(&mut d);
    let c = d.game.chars(sword).unwrap();
    assert!(c.subtypes.iter().any(|s| s == "frog"), "{:?}", c.subtypes);
    assert!(c.subtypes.iter().any(|s| s == "equipment"), "205.1a: the artifact type stays: {:?}", c.subtypes);
}

/// Setting card types removes the subtypes of the types lost: a Goblin Warrior enchanted by One
/// with the Stars is an enchantment with no creature types (One with the Stars' ruling).
/// CR: 205.1a, 613.1d
#[test]
fn setting_card_types_removes_the_subtypes_of_lost_types() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Island"; 4], vec!["Goblin Piker"]].concat(),
            hand: vec!["One with the Stars"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let piker = d.find(P0, "Goblin Piker", true);
    assert!(d.game.chars(piker).unwrap().subtypes.iter().any(|s| s == "goblin"));
    d.cast(P0, "One with the Stars", &[TargetChoice::Object(piker)], vec![]);
    idle(&mut d);
    let c = d.game.chars(piker).unwrap();
    assert!(c.is(CardType::Enchantment) && !c.is(CardType::Creature), "{:?}", c.types);
    assert!(c.subtypes.is_empty(), "205.1a: the creature types go with the creature type: {:?}", c.subtypes);
}

/// "Isn't a creature" removes the creature type only: a God below its devotion is a legendary
/// enchantment with no creature type (the 2020 Theros rulings), and keeps a card type another
/// effect with an earlier timestamp gave it, which setting its types would have removed.
/// CR: 205.1a, 613.1d
#[test]
fn isnt_a_creature_removes_only_the_creature_type() {
    let src = r#"(card "Artifact Maker" (cost {0}) (types artifact)
  (static (affect (permanents enchantment) (add-types artifact))))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Artifact Maker", "Erebos, God of the Dead"], ..Spec::default() },
        Spec::default(),
    );
    let god = d.find(P0, "Erebos, God of the Dead", true);
    let c = d.game.chars(god).unwrap();
    assert!(!c.is(CardType::Creature), "devotion 1: not a creature");
    assert!(c.is(CardType::Enchantment) && c.is(CardType::Artifact), "its other types stay: {:?}", c.types);
    assert!(c.subtypes.is_empty(), "the creature type God goes: {:?}", c.subtypes);
}

/// The subtype sets the kernel uses are the CR's own lists.
/// CR: 205.3g, 205.3h, 205.3i, 205.3j, 205.3k
#[test]
fn subtype_sets_match_the_cr() {
    let cr = std::fs::read_to_string(repo_root().join("docs/cr/cr.txt")).unwrap().replace('\u{2019}', "'");
    let list = |rule: &str| -> Vec<String> {
        let line = cr.lines().find(|l| l.starts_with(&format!("{rule} "))).expect("rule");
        // "… The land types are Cave, Desert, …, and Urza's. Of that list, …"
        let start = line.find(". The ").expect("the list's sentence");
        let after = &line[start..];
        let rest = &after[after.find(" types are ").expect("the list") + " types are ".len()..];
        let end = rest.find(". ").or_else(|| rest.rfind('.')).unwrap();
        let mut v: Vec<String> = rest[..end]
            .replace(", and ", ", ")
            .replace(" and ", ", ")
            .split(", ")
            .map(|s| {
                let s = s.split(" (").next().unwrap();
                tcg_kernel::subtypes::normalized(s)
            })
            .collect();
        v.sort();
        v.dedup();
        v
    };
    use tcg_kernel::subtypes as st;
    let ours = |a: &[&str]| -> Vec<String> { a.iter().map(|s| s.to_string()).collect() };
    assert_eq!(ours(&st::ARTIFACT), list("205.3g"));
    assert_eq!(ours(&st::ENCHANTMENT), list("205.3h"));
    assert_eq!(ours(&st::LAND), list("205.3i"));
    assert_eq!(ours(&st::PLANESWALKER), list("205.3j"));
    assert_eq!(ours(&st::SPELL), list("205.3k"));
}

/// Morbid counts a creature token that died, although the token has ceased to exist (704.5d)
/// by the time the condition is checked: turn history reads the permanent as it last existed.
/// CR: 608.2h, 704.5d, 700.4
#[test]
fn morbid_counts_a_token_that_died() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Plains"], vec!["Mountain"; 6]].concat(),
            hand: vec!["Master's Call", "Shock", "Brimstone Volley"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Master's Call", &[], vec![]);
    idle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    let token = v
        .battlefield
        .iter()
        .find(|o| o.controller == P0 && o.card.is_none() || d.game.chars(o.id).is_some_and(|c| c.name == "Myr"))
        .map(|o| o.id)
        .expect("a Myr token");
    d.cast(P0, "Shock", &[TargetChoice::Object(token)], vec![]);
    idle(&mut d);
    d.cast(P0, "Brimstone Volley", &[TargetChoice::Player(tcg_harness::P1)], vec![]);
    idle(&mut d);
    assert_eq!(
        d.game.view(Audience::Omniscient).players[1].life,
        15,
        "morbid: 5 damage, a creature (a token) died this turn"
    );
}

/// "The same name as this creature" is this creature's name now: Evil Twin, a copy of Runeclaw
/// Bear, can destroy the Bear (a probe agent's doubt about same-name-as).
/// CR: 201.2, 707.2
#[test]
fn same_name_reads_the_copied_name() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Swamp"; 3], vec!["Island"; 3]].concat(),
            hand: vec!["Evil Twin"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let bear = d.find(tcg_harness::P1, "Runeclaw Bear", true);
    d.cast(P0, "Evil Twin", &[], vec![]);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    // With one creature to copy, the choice makes itself.
    if matches!(d.pending(), DecisionKind::ChooseObject { .. }) {
        d.answer(Response::Object(bear));
    }
    idle(&mut d);
    let twin = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .find(|o| o.controller == P0 && d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear"))
        .map(|o| o.id)
        .expect("the twin");
    d.pass_until(|g| {
        g.turn_number() == 3
            && g.step() == Some(Step::PrecombatMain)
            && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
    });
    let act = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == twin))
        .expect("the twin's ability");
    d.answer(act);
    let targets = match d.pending() {
        DecisionKind::ChooseTarget { among, .. } => among,
        k => panic!("{k:?}"),
    };
    assert!(targets.contains(&TargetChoice::Object(bear)), "the Bear shares the twin's name: {targets:?}");
}

/// "Triggers only once each turn" is per ability instance: a new Dionus grants a new ability,
/// which triggers although the old one already did this turn (Dionus's ruling, 2024-11-08).
/// CR: 603.2h, 400.7, 613.1f
#[test]
fn once_each_turn_counts_each_granted_instance() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Plains", "Dionus, Elvish Archdruid", "Llanowar Elves"],
            hand: vec!["Cloudshift"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let elf = d.find(P0, "Llanowar Elves", true);
    let tap = |d: &mut Driver| {
        let r = legal(d).into_iter().find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == elf));
        d.answer(r.expect("the Elves can tap for mana"));
        idle(d);
    };
    let power = |d: &Driver| d.game.chars(elf).and_then(|c| c.power);
    let tapped = |d: &Driver| d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == elf && o.tapped);
    // {W} in the pool first, for Cloudshift (the driver spends the pool before tapping lands).
    let plains = d.find(P0, "Plains", true);
    d.tap_for_mana(plains, 0);
    tap(&mut d);
    assert_eq!((power(&d), tapped(&d)), (Some(2), false), "triggered: untapped, one counter");
    let dionus = d.find(P0, "Dionus, Elvish Archdruid", true);
    d.cast(P0, "Cloudshift", &[TargetChoice::Object(dionus)], vec![]);
    idle(&mut d);
    tap(&mut d);
    assert_eq!((power(&d), tapped(&d)), (Some(3), false), "the new Dionus's ability is a new instance: it triggers");
    tap(&mut d);
    assert_eq!((power(&d), tapped(&d)), (Some(3), true), "that instance has triggered this turn: once each turn");
}
