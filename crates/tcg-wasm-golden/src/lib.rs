//! Cross-platform determinism probe (§9, §12): plays the golden game and exposes its hashes,
//! so the same computation can be run natively and as wasm32 (see `scripts/wasm-golden.mjs`).

use tcg_harness::{mvp_db, play_random, setup};

const MIXED: &[(&str, u32)] = &[
    ("Mountain", 7),
    ("Forest", 6),
    ("Island", 7),
    ("Ember Bolt", 4),
    ("Bramble Bear", 4),
    ("Ashen Pup", 3),
    ("Hard No", 3),
    ("Snuff the Spark", 2),
    ("Hill Ogre", 2),
    ("Brinewatch Sentry", 2),
];
const OTHER: &[(&str, u32)] = &[
    ("Plains", 8),
    ("Swamp", 7),
    ("Forest", 5),
    ("Cliffside Roc", 4),
    ("Grave Verdict", 3),
    ("Soul Siphon", 3),
    ("Dawn Mending", 3),
    ("Bramble Bear", 4),
    ("Mossback Wurm", 1),
    ("Tidal Insight", 2),
];

/// (card db hash, final state hash) of the golden game (seed 42).
pub fn golden() -> (u128, u128) {
    let db = mvp_db();
    let g = play_random(db.clone(), setup(&db, MIXED, OTHER, 42), 42, 20_000, |_| {});
    (db.hash().0, g.state_hash().0)
}

fn part(i: u32) -> u64 {
    let (a, b) = golden();
    let v = if i < 2 { a } else { b };
    (if i.is_multiple_of(2) { v >> 64 } else { v }) as u64
}

/// Hash words for the host: 0/1 = card db hash hi/lo, 2/3 = game hash hi/lo.
#[unsafe(no_mangle)]
pub extern "C" fn golden_part(i: u32) -> u64 {
    part(i)
}

#[cfg(test)]
mod tests {
    #[test]
    fn native_golden_matches_pinned_values() {
        let (db, game) = super::golden();
        assert_eq!(format!("{db:032x}"), "9e02cd620aafbf7ffcf85a7ae714e81e");
        assert_eq!(format!("{game:032x}"), "1f4a25cdacd40903521ef61e119e20d0");
    }
}
