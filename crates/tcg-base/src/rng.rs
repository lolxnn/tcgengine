//! PCG64: the PCG XSL-RR 128/64 generator of pcg-c (`pcg_setseq_128_xsl_rr_64`).
//!
//! Specification (arch: engine.foundations.rng):
//! - state and increment are `u128`; the increment is `(stream << 1) | 1`;
//! - seeding (`srandom`): `state = 0; step; state += seed; step`;
//! - `step`: `state = state * MULTIPLIER + increment` (wrapping);
//! - `next_u64`: step, then output `rotr((hi ^ lo) as u64, state >> 122)` of the new state;
//! - `below(n)`: Lemire's method, unbiased in `[0, n)`;
//! - `shuffle`: Durstenfeld's Fisher–Yates, `i` from the last index down to 1, `j = below(i + 1)`.

const MULTIPLIER: u128 = 0x2360_ED05_1FC6_5DA4_4385_DF64_9FCC_F645;

/// The generator's whole state; plain data, so it snapshots with the game (P3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pcg64 {
    state: u128,
    increment: u128,
}

impl Pcg64 {
    pub fn new(seed: u128, stream: u128) -> Pcg64 {
        let mut rng = Pcg64 { state: 0, increment: (stream << 1) | 1 };
        rng.step();
        rng.state = rng.state.wrapping_add(seed);
        rng.step();
        rng
    }

    fn step(&mut self) {
        self.state = self.state.wrapping_mul(MULTIPLIER).wrapping_add(self.increment);
    }

    pub fn next_u64(&mut self) -> u64 {
        self.step();
        let folded = ((self.state >> 64) ^ self.state) as u64;
        folded.rotate_right((self.state >> 122) as u32)
    }

    /// A uniformly distributed integer in `[0, n)`. `n` must be at least 1.
    pub fn below(&mut self, n: u64) -> u64 {
        assert!(n > 0, "below(0)");
        let mut m = u128::from(self.next_u64()) * u128::from(n);
        if (m as u64) < n {
            let threshold = n.wrapping_neg() % n;
            while (m as u64) < threshold {
                m = u128::from(self.next_u64()) * u128::from(n);
            }
        }
        (m >> 64) as u64
    }

    /// Uniform random permutation in place.
    pub fn shuffle<T>(&mut self, items: &mut [T]) {
        for i in (1..items.len()).rev() {
            let j = self.below(i as u64 + 1) as usize;
            items.swap(i, j);
        }
    }

    /// The raw state, for canonical encoding and snapshots.
    pub fn parts(&self) -> (u128, u128) {
        (self.state, self.increment)
    }

    pub fn from_parts(state: u128, increment: u128) -> Pcg64 {
        Pcg64 { state, increment }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec::Vec;

    /// pcg-c `pcg64-demo` reference output, seed 42, stream 54
    /// (docs/archive/architectures/test-vectors.md).
    #[test]
    fn pcg_c_reference_output() {
        let mut r = Pcg64::new(42, 54);
        for expected in [
            0x86b1_da1d_7206_2b68_u64,
            0x1304_aa46_c985_3d39,
            0xa367_0e9e_0dd5_0358,
            0xf909_0e52_9a7d_ae00,
            0xc85b_9fd8_3799_6f2c,
            0x6061_21f8_e391_9196,
        ] {
            assert_eq!(r.next_u64(), expected);
        }
    }

    // The vectors below come from an independent Python implementation of the specification in
    // the module docs (it also reproduces the pcg-c output above).

    #[test]
    fn below_reference_sequence() {
        let mut r = Pcg64::new(1, 1);
        let got: Vec<u64> = (0..10).map(|_| r.below(7)).collect();
        assert_eq!(got, [5, 5, 6, 3, 0, 2, 5, 6, 6, 0]);
    }

    #[test]
    fn shuffle_reference_vectors() {
        let mut ten: Vec<u32> = (0..10).collect();
        Pcg64::new(7, 0).shuffle(&mut ten);
        assert_eq!(ten, [8, 9, 1, 3, 5, 6, 4, 0, 7, 2]);

        let mut deck: Vec<u32> = (0..52).collect();
        Pcg64::new(1, 1).shuffle(&mut deck);
        assert_eq!(
            deck,
            [
                18, 45, 48, 50, 27, 14, 47, 8, 24, 22, 31, 12, 35, 0, 42, 13, 7, 6, 10, 28, 49, 23, 20, 36, 38, 51, 26,
                21, 46, 1, 29, 9, 32, 40, 11, 34, 15, 19, 2, 3, 30, 16, 4, 41, 39, 33, 17, 5, 25, 44, 37, 43
            ]
        );
    }

    #[test]
    fn below_one_is_zero_and_parts_round_trip() {
        let mut r = Pcg64::new(3, 9);
        assert_eq!(r.below(1), 0);
        let (s, i) = r.parts();
        let mut copy = Pcg64::from_parts(s, i);
        assert_eq!(copy.next_u64(), r.next_u64());
    }
}
