//! In-tree PRNG, shuffle and bitset (§3 dependency rules, §9). Fixed by test vectors.

use alloc::vec::Vec;
use tcg_ir::Sink;

/// PCG64: 128-bit LCG state, XSL-RR output (pcg_setseq_128_xsl_rr_64).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Pcg64 {
    state: u128,
    inc: u128,
}

const PCG_MUL: u128 = 0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645;

impl Pcg64 {
    /// Seeding procedure of the reference implementation (`pcg64_srandom_r`).
    pub fn new(initstate: u128, initseq: u128) -> Pcg64 {
        let mut r = Pcg64 { state: 0, inc: (initseq << 1) | 1 };
        r.step();
        r.state = r.state.wrapping_add(initstate);
        r.step();
        r
    }

    fn step(&mut self) {
        self.state = self.state.wrapping_mul(PCG_MUL).wrapping_add(self.inc);
    }

    pub fn next_u64(&mut self) -> u64 {
        self.step();
        let s = self.state;
        let rot = (s >> 122) as u32;
        (((s >> 64) as u64) ^ (s as u64)).rotate_right(rot)
    }

    /// Unbiased integer in `0..bound` (Lemire's nearly-divisionless method). `bound > 0`.
    pub fn below(&mut self, bound: u64) -> u64 {
        debug_assert!(bound > 0);
        let mut m = (self.next_u64() as u128) * (bound as u128);
        if (m as u64) < bound {
            let t = bound.wrapping_neg() % bound;
            while (m as u64) < t {
                m = (self.next_u64() as u128) * (bound as u128);
            }
        }
        (m >> 64) as u64
    }

    /// Fisher–Yates shuffle, from the top index down.
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        let n = v.len();
        for i in (1..n).rev() {
            let j = self.below(i as u64 + 1) as usize;
            v.swap(i, j);
        }
    }

    pub(crate) fn canon<S: Sink>(&self, s: &mut S) {
        s.u128(self.state);
        s.u128(self.inc);
    }
}

/// Growable bitset over `u32` indices.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Bitset {
    words: Vec<u64>,
}

impl Bitset {
    pub fn set(&mut self, i: u32, v: bool) {
        let w = (i / 64) as usize;
        if w >= self.words.len() {
            if !v {
                return;
            }
            self.words.resize(w + 1, 0);
        }
        if v {
            self.words[w] |= 1 << (i % 64);
        } else {
            self.words[w] &= !(1 << (i % 64));
        }
    }
    pub fn get(&self, i: u32) -> bool {
        self.words.get((i / 64) as usize).is_some_and(|w| w & (1 << (i % 64)) != 0)
    }
    pub fn count(&self) -> u32 {
        self.words.iter().map(|w| w.count_ones()).sum()
    }
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        self.words.iter().enumerate().flat_map(|(wi, &w)| {
            let mut w = w;
            core::iter::from_fn(move || {
                if w == 0 {
                    return None;
                }
                let b = w.trailing_zeros();
                w &= w - 1;
                Some(wi as u32 * 64 + b)
            })
        })
    }
    /// Equality ignoring trailing zero words.
    pub fn same(&self, o: &Bitset) -> bool {
        let n = self.words.len().max(o.words.len());
        (0..n).all(|i| self.words.get(i).copied().unwrap_or(0) == o.words.get(i).copied().unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reference output of pcg-c's `pcg64-demo` (check-pcg64.out), seeded with (42, 54).
    #[test]
    fn pcg64_reference_vectors() {
        let mut r = Pcg64::new(42, 54);
        let expect = [
            0x86b1da1d72062b68u64,
            0x1304aa46c9853d39,
            0xa3670e9e0dd50358,
            0xf9090e529a7dae00,
            0xc85b9fd837996f2c,
            0x606121f8e3919196,
        ];
        for e in expect {
            assert_eq!(r.next_u64(), e);
        }
    }

    #[test]
    fn shuffle_vector() {
        let mut r = Pcg64::new(7, 0);
        let mut v: Vec<u32> = (0..10).collect();
        r.shuffle(&mut v);
        assert_eq!(v, SHUFFLE_VEC);
        let mut sorted = v.clone();
        sorted.sort();
        assert_eq!(sorted, (0..10).collect::<Vec<_>>());
    }

    const SHUFFLE_VEC: [u32; 10] = [8, 9, 1, 3, 5, 6, 4, 0, 7, 2];

    #[test]
    fn below_is_in_range_and_covers() {
        let mut r = Pcg64::new(1, 1);
        let mut seen = [false; 7];
        for _ in 0..1000 {
            let x = r.below(7);
            seen[x as usize] = true;
        }
        assert!(seen.iter().all(|&s| s));
    }

    #[test]
    fn bitset_basics() {
        let mut b = Bitset::default();
        b.set(3, true);
        b.set(130, true);
        assert!(b.get(3) && b.get(130) && !b.get(4));
        assert_eq!(b.iter().collect::<Vec<_>>(), [3, 130]);
        b.set(130, false);
        assert_eq!(b.count(), 1);
    }
}
