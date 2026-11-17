//! The per-wave gate for real cards: random games built only from the converted M12 cards, with
//! every oracle checked after every response. Per-card tests don't scale; coverage does: every
//! playable M12 card must actually be cast (or played) in these games.

use std::collections::BTreeSet;

use tcg_engine::{Audience, CardDb, ObjView, Status};
use tcg_harness::*;
use tcg_ir::{CardType, Color};

/// Names of the converted cards that are in M12, with their colors.
fn m12_pool(db: &CardDb) -> Vec<(String, u8, bool)> {
    let tsv = include_str!("../../../cards/sets/m12.tsv");
    let mut out = Vec::new();
    for line in tsv.lines().filter(|l| !l.starts_with('#')) {
        let oracle = line.split('\t').nth(1).unwrap_or_default();
        let Some(id) = db.find_oracle(oracle) else { continue };
        let face = &db.set().cards[id.0 as usize].faces[0];
        let colors = face.mana_cost.map_or(0, |m| m.colors().0);
        out.push((db.name(id).to_string(), colors, face.types.has(CardType::Land)));
    }
    out
}

/// A 40-card two-color deck: nonbasic lands plus basics (17 lands), then 23 spells from the cards
/// whose colors fit (colorless included), rotated by `rot` so every card shows up across seeds.
fn deck_for(pool: &[(String, u8, bool)], colors: [Color; 2], rot: usize) -> Vec<(String, u32)> {
    let mask = (1u8 << colors[0] as u8) | (1u8 << colors[1] as u8);
    let basic = |c: Color| match c {
        Color::White => "Plains",
        Color::Blue => "Island",
        Color::Black => "Swamp",
        Color::Red => "Mountain",
        Color::Green => "Forest",
    };
    let basics = ["Plains", "Island", "Swamp", "Mountain", "Forest"];
    let nonbasic: Vec<&String> =
        pool.iter().filter(|(n, _, land)| *land && !basics.contains(&n.as_str())).map(|(n, ..)| n).collect();
    let mut deck: Vec<(String, u32)> = Vec::new();
    let mut lands = 0;
    for n in nonbasic.iter().cycle().skip(rot % nonbasic.len().max(1)).take(nonbasic.len().min(3)) {
        deck.push(((*n).clone(), 2));
        lands += 2;
    }
    let rest = 17 - lands;
    deck.push((basic(colors[0]).to_string(), rest - rest / 2));
    deck.push((basic(colors[1]).to_string(), rest / 2));
    let spells: Vec<&String> = pool.iter().filter(|(_, c, land)| !land && c & !mask == 0).map(|(n, ..)| n).collect();
    for s in spells.iter().cycle().skip((rot * 7) % spells.len().max(1)).take(if spells.is_empty() { 0 } else { 23 }) {
        match deck.iter_mut().find(|x| &x.0 == *s) {
            Some(x) => x.1 += 1,
            None => deck.push(((*s).clone(), 1)),
        }
    }
    deck
}

#[test]
fn m12_random_games_hold_invariants_and_cover_every_card() {
    let db = oracle_db();
    let pool = m12_pool(&db);
    assert!(pool.len() >= 57, "{} M12 cards converted", pool.len());
    use Color::*;
    let pairs = [
        [White, Blue],
        [Black, Red],
        [Green, White],
        [Blue, Black],
        [Red, Green],
        [White, Black],
        [Blue, Red],
        [Black, Green],
        [Red, White],
        [Green, Blue],
    ];
    let mut played: BTreeSet<String> = BTreeSet::new();
    // Abilities that actually happened: activations (incl. mana abilities) and triggers.
    let mut activated: BTreeSet<String> = BTreeSet::new();
    let mut triggered: BTreeSet<String> = BTreeSet::new();
    for (i, pair) in pairs.iter().enumerate() {
        for seed in 0..8u64 {
            let a = deck_for(&pool, *pair, seed as usize);
            let b = deck_for(&pool, pairs[(i + 3) % pairs.len()], seed as usize + 3);
            let a: Vec<(&str, u32)> = a.iter().map(|(n, c)| (n.as_str(), *c)).collect();
            let b: Vec<(&str, u32)> = b.iter().map(|(n, c)| (n.as_str(), *c)).collect();
            let s = setup(&db, &a, &b, seed * 31 + i as u64);
            let g = play_random(db.clone(), s, seed, 40_000, |g| {
                g.check_invariants().unwrap_or_else(|e| panic!("pair {pair:?} seed {seed}: {e}"));
            });
            assert!(matches!(g.status(), Status::Over(_)), "pair {pair:?} seed {seed} unfinished");
            // What got cast or played: names of everything that reached the stack or battlefield.
            let v = g.view(Audience::Omniscient);
            for o in v.battlefield.iter().chain(v.players.iter().flat_map(|p| p.graveyard.iter())) {
                if let ObjView::Known(k) = o {
                    played.insert(g.db().name(k.card).to_string());
                }
            }
            for (_, e) in g.events(Default::default(), Audience::Omniscient) {
                match e {
                    tcg_engine::Event::AbilityActivated { card, .. } | tcg_engine::Event::ManaAdded { card, .. } => {
                        activated.insert(g.db().name(card).to_string());
                    }
                    tcg_engine::Event::AbilityTriggered { card, .. } => {
                        triggered.insert(g.db().name(card).to_string());
                    }
                    _ => {}
                }
            }
            let r = g.replay();
            assert_eq!(tcg_engine::Game::from_replay(db.clone(), &r).unwrap().state_hash(), g.state_hash());
        }
    }
    let missing: Vec<&String> = pool.iter().map(|(n, ..)| n).filter(|n| !played.contains(*n)).collect();
    assert!(missing.is_empty(), "never played: {missing:?}");
    let has = |name: &str, f: fn(&tcg_ir::AbilityDef) -> bool| {
        let id = db.find(name).unwrap();
        db.set().cards[id.0 as usize].faces[0].abilities.iter().any(f)
    };
    let never_activated: Vec<&String> = pool
        .iter()
        .map(|(n, ..)| n)
        .filter(|n| has(n, |a| matches!(a, tcg_ir::AbilityDef::Activated { .. })) && !activated.contains(*n))
        .collect();
    assert!(never_activated.is_empty(), "abilities never activated: {never_activated:?}");
    let never_triggered: Vec<&String> = pool
        .iter()
        .map(|(n, ..)| n)
        .filter(|n| has(n, |a| matches!(a, tcg_ir::AbilityDef::Triggered { .. })) && !triggered.contains(*n))
        .collect();
    assert!(never_triggered.is_empty(), "abilities never triggered: {never_triggered:?}");
}
