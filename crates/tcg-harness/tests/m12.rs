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

fn deck_for(pool: &[(String, u8, bool)], colors: [Color; 2]) -> Vec<(String, u32)> {
    let mask = (1u8 << colors[0] as u8) | (1u8 << colors[1] as u8);
    let basic = |c: Color| match c {
        Color::White => "Plains",
        Color::Blue => "Island",
        Color::Black => "Swamp",
        Color::Red => "Mountain",
        Color::Green => "Forest",
    };
    let spells: Vec<&String> =
        pool.iter().filter(|(_, c, land)| !land && *c != 0 && c & !mask == 0).map(|(n, ..)| n).collect();
    let mut deck = vec![(basic(colors[0]).to_string(), 9), (basic(colors[1]).to_string(), 8)];
    let mut n = 0;
    while n < 23 {
        for s in &spells {
            if n == 23 {
                break;
            }
            match deck.iter_mut().find(|x| &x.0 == *s) {
                Some(x) => x.1 += 1,
                None => deck.push(((*s).clone(), 1)),
            }
            n += 1;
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
    for (i, pair) in pairs.iter().enumerate() {
        let a = deck_for(&pool, *pair);
        let b = deck_for(&pool, pairs[(i + 3) % pairs.len()]);
        let a: Vec<(&str, u32)> = a.iter().map(|(n, c)| (n.as_str(), *c)).collect();
        let b: Vec<(&str, u32)> = b.iter().map(|(n, c)| (n.as_str(), *c)).collect();
        for seed in 0..8 {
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
            let r = g.replay();
            assert_eq!(tcg_engine::Game::from_replay(db.clone(), &r).unwrap().state_hash(), g.state_hash());
        }
    }
    let missing: Vec<&String> = pool.iter().map(|(n, ..)| n).filter(|n| !played.contains(*n)).collect();
    assert!(missing.is_empty(), "never played: {missing:?}");
}
