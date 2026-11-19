//! Fixes found by the K8 probe's agents: subtypes replaced by set (205.1a).

use tcg_harness::{Driver, P0, Spec, repo_root, scenario};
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
