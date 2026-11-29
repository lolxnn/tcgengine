//! Auto-pay, tested; and a diagnostic: for every spell offered at priority in random games, start it
//! on a copy, answer its choices, and let auto-pay pay. Where auto-pay stops, a search of every way to
//! pay from where the payment began says whether the cost could be paid at all (auto-pay's fault) or
//! not (the engine offered what can't be paid). `AUDIT_SEEDS=N` games (40); `AUDIT_SHOW=Name,Name`
//! prints the steps of those cards' failed payments.
//!   cargo nextest run --release -p tcg-play --run-ignored only auto_audit --no-capture

use super::*;
use tcg_harness::{Spec, scenario_with};
use tcg_kernel::{DecisionKind, Response};

/// Cast `spell` from P0's hand on these lands, auto-pay paying: whether it was cast.
fn auto_pays(lands: Vec<&'static str>, spell: &'static str) -> bool {
    auto_pays_against(lands, Vec::new(), spell)
}

/// `auto_pays`, the opponent controlling `theirs`.
fn auto_pays_against(lands: Vec<&'static str>, theirs: Vec<&'static str>, spell: &'static str) -> bool {
    let src = r#"
(card "Test Gruul" (cost {2}{R}) (types artifact))
(card "Test Three" (cost {3}) (types artifact))
(card "Test Mercy" (cost {W}{W}) (types artifact))
(card "Test Blue" (cost {U}) (types artifact))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let d = scenario_with(
        cards,
        Spec { battlefield: lands, hand: vec![spell], ..Spec::default() },
        Spec { battlefield: theirs, ..Spec::default() },
    );
    let o = d.find(tcg_harness::P0, spell, false);
    let g = &d.game;
    let mut legal = Vec::new();
    g.legal(&mut legal);
    assert!(legal.contains(&Response::Cast(o)), "{spell} is offered");
    matches!(try_cast(g, &Response::Cast(o)), End::Cast)
}

/// Paying greedily, one step ahead, auto-pay abandoned payable spells: it spent on a filter's {1}
/// the {R} the spell needed with a {G} at hand (Heated Debate, Viridescent Bog), tapped Crystal Vein
/// for {C} when only sacrificing it for {C}{C} paid, spent on Talon Gates' {1} the {W} the spell
/// needed. It now checks its pick, and searches when the pick doesn't finish.
/// CR: 601.2g, 601.2h, 605.3a
#[test]
fn auto_pay_finds_the_way_that_pays() {
    assert!(auto_pays(vec!["Mountain", "Forest", "Viridescent Bog"], "Test Gruul"));
    assert!(auto_pays(vec!["Crystal Vein", "Swamp"], "Test Three"));
    assert!(auto_pays(vec!["Plains", "Talon Gates of Madara", "Swamp"], "Test Mercy"));
}

/// Exotic Orchard makes a color the opponent's lands could make, and auto-pay takes the one the cost
/// needs (an Island and a Forest: {U}, not the first offered).
/// CR: 106.7
#[test]
fn auto_pay_taps_exotic_orchard_for_the_color_needed() {
    assert!(auto_pays_against(vec!["Exotic Orchard"], vec!["Island"], "Test Blue"));
    assert!(auto_pays_against(vec!["Exotic Orchard"], vec!["Forest", "Island"], "Test Blue"));
}

/// Restricted mana the spell can spend is mana at hand: with a land whose {G} only pays for creature
/// spells and two Mountains, a {1}{G} creature taps the land and one Mountain. Auto-pay read the pool
/// without restricted mana, found {G} still missing after the land, and its search tapped both
/// Mountains (Cavern of Souls, XMage's testBouncedCreatureNotCountered: the Bear couldn't be cast again).
/// CR: 106.6, 601.2g
#[test]
fn auto_pay_counts_restricted_mana_the_spell_can_spend() {
    let src = r#"
(card "Test Creature Land" (types land)
  (activated (cost (tap)) (add-mana you {G} :only (and spell creature))))
(card "Test Bear" (cost {1}{G}) (types creature) (pt 2 2))"#;
    let root = tcg_harness::repo_root();
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap();
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let d = scenario_with(
        cards,
        Spec {
            battlefield: vec!["Mountain", "Mountain", "Test Creature Land"],
            hand: vec!["Test Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let o = d.find(tcg_harness::P0, "Test Bear", false);
    let mut h = d.game.clone();
    let id = h.pending().unwrap().id;
    h.respond(id, Response::Cast(o)).unwrap();
    let mut search = true;
    for _ in 0..50 {
        if at_priority(&h) {
            break;
        }
        let p = h.pending().unwrap().clone();
        let mut legal = Vec::new();
        h.legal(&mut legal);
        let j = auto::pay_pick_searching(&h, true, &mut search).expect("auto-pay knows what to do");
        h.respond(p.id, legal[j].clone()).unwrap();
    }
    assert_eq!(h.stack_len(), 1, "Test Bear is cast");
    let v = h.view(tcg_kernel::Audience::Omniscient);
    let untapped: Vec<String> =
        v.battlefield.iter().filter(|x| !x.tapped).filter_map(|x| h.chars(x.id).map(|c| c.name.clone())).collect();
    assert_eq!(untapped, vec!["Mountain".to_string()], "one Mountain is left untapped");
}

#[derive(Debug)]
enum End {
    Cast,
    /// Auto-pay stopped; the search found a way to pay.
    PayableButStuck(String),
    /// Auto-pay stopped; no way to pay exists.
    Unpayable(String),
    /// Auto-pay stopped; the search ran out of budget.
    Unknown(String),
    /// Rolled back by the engine before paying (no target, …).
    RolledBack,
}

fn kind(g: &Game) -> String {
    g.pending().map(|p| format!("{:?}", p.kind).chars().take(90).collect()).unwrap_or_default()
}

/// Back at priority: the cast finished (the stack grew) or was undone.
fn at_priority(g: &Game) -> bool {
    g.paying().is_none() && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority) | None)
}

/// Any sequence of answers (never Cancel) that finishes the payment, within `budget` positions.
fn payable(g: &Game, stack: usize, budget: &mut u32) -> Option<bool> {
    if at_priority(g) {
        return Some(g.stack_len() > stack);
    }
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    let p = g.pending()?;
    let mut legal = Vec::new();
    g.legal(&mut legal);
    let mut unknown = false;
    for r in legal.into_iter().filter(|r| *r != Response::Cancel) {
        let mut h = g.clone();
        if h.respond(p.id, r).is_err() {
            continue;
        }
        match payable(&h, stack, budget) {
            Some(true) => return Some(true),
            Some(false) => {}
            None => unknown = true,
        }
    }
    if unknown { None } else { Some(false) }
}

fn try_cast(g: &Game, r: &Response) -> End {
    let mut h = g.clone();
    let stack = h.stack_len();
    let id = h.pending().unwrap().id;
    let mut trace: Vec<String> = Vec::new();
    let show = std::env::var("AUDIT_SHOW").is_ok_and(
        |n| matches!(r, Response::Cast(o) if g.chars(*o).is_some_and(|c| n.split(',').any(|x| x == c.name))),
    );
    if h.respond(id, r.clone()).is_err() {
        return End::RolledBack;
    }
    // Where the payment began: the search starts there, not where auto-pay stopped (by then it may
    // have spent what was needed).
    let mut began: Option<Game> = None;
    // As `Session::auto_pay`: a search that found nothing isn't run again for this payment.
    let mut search = true;
    for _ in 0..400 {
        if at_priority(&h) {
            return if h.stack_len() > stack { End::Cast } else { End::RolledBack };
        }
        let p = h.pending().unwrap().clone();
        let mut legal = Vec::new();
        h.legal(&mut legal);
        trace.push(format!(
            "  {:?} paying {:?} pool {:?}\n    legal {:?}",
            p.kind,
            h.paying(),
            h.pool(p.decider),
            legal
        ));
        let pick = if h.paying().is_some() {
            if began.is_none() {
                began = Some(h.clone());
            }
            match auto::pay_pick_searching(&h, true, &mut search) {
                Some(j) => j,
                None => {
                    let k = kind(&h);
                    let mut budget = 20000;
                    return match payable(began.as_ref().unwrap_or(&h), stack, &mut budget) {
                        Some(true) => {
                            if show {
                                println!("{}", trace.join("\n"));
                            }
                            End::PayableButStuck(k)
                        }
                        Some(false) => {
                            if show {
                                println!("{}", trace.join("\n"));
                            }
                            End::Unpayable(k)
                        }
                        None => End::Unknown(k),
                    };
                }
            }
        } else {
            // Targets, modes, X: the first real answer.
            match legal.iter().position(|r| *r != Response::Cancel && *r != Response::Pass) {
                Some(j) => j,
                None => return End::RolledBack,
            }
        };
        if h.respond(p.id, legal[pick].clone()).is_err() {
            return End::RolledBack;
        }
    }
    End::Unknown("loop".into())
}

#[test]
#[ignore]
fn auto_audit() {
    let mut s = Session::new(Pool::from_bundle(&bundle(&tcg_harness::repo_root())).expect("pool"));
    let seeds: u64 = std::env::var("AUDIT_SEEDS").ok().and_then(|x| x.parse().ok()).unwrap_or(40);
    let (mut cast, mut stuck, mut unpay, mut unknown, mut rolled) = (0, 0, 0, 0, 0);
    let mut examples: Vec<String> = Vec::new();
    for seed in 0..seeds {
        let deck = |s: &mut Session, k: u64| {
            let r = s.command(&format!("random-deck {k}"));
            let start = r.find("\"deck\":\"").unwrap() + 8;
            r[start..r.len() - 2].replace("\\n", "\n")
        };
        let (d0, d1) = (deck(&mut s, seed * 2 + 1), deck(&mut s, seed * 2 + 2));
        s.command(&format!("new {seed}\n{d0}\n---\n{d1}"));
        for _ in 0..600 {
            let Ok(g) = s.game() else { break };
            let Some(p) = g.pending() else { break };
            if matches!(p.kind, DecisionKind::Priority) {
                let mut legal = Vec::new();
                g.legal(&mut legal);
                for r in legal.iter().filter(|r| matches!(r, Response::Cast(_))) {
                    let Response::Cast(o) = r else { continue };
                    let name = g.chars(*o).map(|c| c.name.clone()).unwrap_or_default();
                    let pool = g.pool(p.decider);
                    let end = try_cast(g, r);
                    let note = |what: &str, k: &str| {
                        let mine: Vec<String> = g
                            .battlefield()
                            .iter()
                            .filter(|o| {
                                g.view(Audience::Omniscient)
                                    .battlefield
                                    .iter()
                                    .any(|v| v.id == **o && v.controller == p.decider)
                            })
                            .map(|o| {
                                let t = if g
                                    .view(Audience::Omniscient)
                                    .battlefield
                                    .iter()
                                    .any(|v| v.id == *o && v.tapped)
                                {
                                    "*"
                                } else {
                                    ""
                                };
                                format!("{}{t}", g.chars(*o).map(|c| c.name.clone()).unwrap_or_default())
                            })
                            .collect();
                        format!(
                            "seed {seed} turn {} {what}: {name} (pool {pool:?}) at {k} | {}",
                            g.turn_number(),
                            mine.join(", ")
                        )
                    };
                    match &end {
                        End::Cast => cast += 1,
                        End::RolledBack => rolled += 1,
                        End::PayableButStuck(k) => {
                            stuck += 1;
                            examples.push(note("AUTO-PAY STUCK, payable", k));
                        }
                        End::Unpayable(k) => {
                            unpay += 1;
                            examples.push(note("OFFERED, UNPAYABLE", k));
                        }
                        End::Unknown(k) => {
                            unknown += 1;
                            examples.push(note("stuck, search gave up", k));
                        }
                    }
                }
            }
            let r = s.command("agent 1");
            if r.contains("\"error\"") {
                break;
            }
        }
    }
    examples.sort_by(|a, b| a.split(": ").nth(1).cmp(&b.split(": ").nth(1)));
    for e in &examples {
        println!("{e}");
    }
    println!(
        "offered casts: {cast} cast, {rolled} rolled back, {stuck} auto-pay stuck (payable), {unpay} unpayable, {unknown} unknown"
    );
}
