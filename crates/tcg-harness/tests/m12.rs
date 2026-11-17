//! K6 integration gate (v0.5 §9.5): every M12 card is playable, or rejected with a named
//! vocabulary gap. The playable count only goes up.

use tcg_harness::{repo_root, set_status};

/// Raise this as cards become playable; never lower it.
const PLAYABLE_FLOOR: usize = 155;

#[test]
fn every_m12_card_is_playable_or_has_a_named_gap() {
    let cards = set_status(&repo_root(), "m12");
    assert_eq!(cards.len(), 234);
    let unaccounted: Vec<String> = cards
        .iter()
        .filter_map(|c| match &c.status {
            Err(why) if !why.starts_with("gap: ") => Some(format!("{}: {why}", c.name)),
            _ => None,
        })
        .collect();
    assert!(unaccounted.is_empty(), "cards neither playable nor with a named gap: {unaccounted:#?}");
    let playable = cards.iter().filter(|c| c.status.is_ok()).count();
    assert!(playable >= PLAYABLE_FLOOR, "{playable} playable, floor {PLAYABLE_FLOOR}");
    // A card listed as a gap that has become playable must leave the gap list.
    let gaps = std::fs::read_to_string(repo_root().join("cards/sets/m12-gaps.tsv")).unwrap();
    for c in cards.iter().filter(|c| c.status.is_ok()) {
        assert!(!gaps.contains(&c.oracle_id), "{} is playable but still listed as a gap", c.name);
    }
}
