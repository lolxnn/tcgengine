//! Mana affordability (§5.6): exact b-matching feasibility via Hall's condition over subsets of
//! the six mana types. No search over tapping combinations.

use tcg_ir::ManaCost;

use crate::state::{ManaProfile, ManaUnit};

/// Can `cost` be paid from `pool` plus one mana from each source in `profile`?
///
/// Each source (or pool unit) supplies exactly one mana of one type in its mask. Colored/colorless
/// pips must be matched to sources able to produce that type; generic pips take anything. A
/// matching exists iff (Hall) for every non-empty set T of types, the pips of types in T do not
/// exceed the sources able to produce some type in T, and the total supply covers the total cost.
/// O(2^6 · 64).
pub fn affordable(cost: &ManaCost, profile: &ManaProfile, pool: &[ManaUnit]) -> bool {
    let mut supply_by_mask = [0u32; 64];
    supply_by_mask.copy_from_slice(&profile.by_mask[..64]);
    for u in pool {
        supply_by_mask[1 << u.kind as u8] += 1;
    }
    let total_supply: u64 = supply_by_mask.iter().map(|&n| n as u64).sum();
    let total_cost: u64 = cost.generic as u64 + cost.pips.iter().map(|&n| n as u64).sum::<u64>();
    if total_supply < total_cost {
        return false;
    }
    for t in 1u32..64 {
        let demand: u64 = (0..6).filter(|i| t & (1 << i) != 0).map(|i| cost.pips[i] as u64).sum();
        if demand == 0 {
            continue;
        }
        let supply: u64 = (1..64).filter(|m| m & t != 0).map(|m| supply_by_mask[m as usize] as u64).sum();
        if supply < demand {
            return false;
        }
    }
    true
}

pub fn is_zero(c: &ManaCost) -> bool {
    c.generic == 0 && c.pips.iter().all(|&p| p == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::ObjectId;
    use tcg_ir::ManaType;
    use tcg_ir::build::mana;

    fn prof(sources: &[u8]) -> ManaProfile {
        let mut p = ManaProfile::default();
        for &m in sources {
            p.by_mask[m as usize] += 1;
        }
        p
    }
    const W: u8 = 1;
    const U: u8 = 2;
    const R: u8 = 8;
    const G: u8 = 16;

    #[test]
    fn basic_cases() {
        assert!(affordable(&mana("{1}{G}").unwrap(), &prof(&[G, R]), &[]));
        assert!(!affordable(&mana("{1}{G}").unwrap(), &prof(&[R, R]), &[]));
        assert!(!affordable(&mana("{1}{G}").unwrap(), &prof(&[G]), &[]));
        assert!(affordable(&mana("{U}{U}").unwrap(), &prof(&[U, U]), &[]));
        assert!(affordable(&mana("{U}{U}").unwrap(), &prof(&[U, U | W]), &[]));
        assert!(affordable(&mana("").unwrap(), &prof(&[]), &[]));
    }

    #[test]
    fn dual_sources_need_hall_not_greedy() {
        // {W}{U} from a W/U dual and a plain U: a greedy "use the dual for U" fails; Hall doesn't.
        assert!(affordable(&mana("{W}{U}").unwrap(), &prof(&[W | U, U]), &[]));
        assert!(!affordable(&mana("{W}{W}").unwrap(), &prof(&[W | U, U]), &[]));
    }

    #[test]
    fn pool_counts() {
        let id = ObjectId { slot: 0, generation: 0 };
        let pool = [ManaUnit { kind: ManaType::R, source: id }];
        assert!(affordable(&mana("{R}").unwrap(), &prof(&[]), &pool));
        assert!(!affordable(&mana("{G}").unwrap(), &prof(&[]), &pool));
    }

    /// Exhaustive cross-check against brute force on small instances.
    #[test]
    fn matches_brute_force() {
        fn brute(cost: &[usize; 6], generic: u32, sources: &[u8]) -> bool {
            fn go(i: usize, need: &mut [u32; 6], generic: &mut u32, sources: &[u8]) -> bool {
                if need.iter().all(|&n| n == 0) && *generic == 0 {
                    return true;
                }
                if i == sources.len() {
                    return false;
                }
                if go(i + 1, need, generic, sources) {
                    return true;
                }
                for t in 0..6 {
                    if sources[i] & (1 << t) != 0 {
                        if need[t] > 0 {
                            need[t] -= 1;
                            let ok = go(i + 1, need, generic, sources);
                            need[t] += 1;
                            if ok {
                                return true;
                            }
                        } else if *generic > 0 {
                            *generic -= 1;
                            let ok = go(i + 1, need, generic, sources);
                            *generic += 1;
                            if ok {
                                return true;
                            }
                        }
                    }
                }
                false
            }
            let mut need = [0u32; 6];
            for i in 0..6 {
                need[i] = cost[i] as u32;
            }
            let mut g = generic;
            go(0, &mut need, &mut g, sources)
        }
        let masks = [W, U, R, G, W | U, U | R, R | G | W, 32];
        let mut rng = crate::util::Pcg64::new(3, 3);
        for _ in 0..3000 {
            let ns = rng.below(5) as usize;
            let sources: alloc::vec::Vec<u8> = (0..ns).map(|_| masks[rng.below(masks.len() as u64) as usize]).collect();
            let mut cost = [0usize; 6];
            for _ in 0..rng.below(4) {
                cost[rng.below(6) as usize] += 1;
            }
            let generic = rng.below(3) as u32;
            let mc = ManaCost { generic, pips: cost.map(|c| c as u32) };
            assert_eq!(affordable(&mc, &prof(&sources), &[]), brute(&cost, generic, &sources), "{mc:?} {sources:?}");
        }
    }
}
