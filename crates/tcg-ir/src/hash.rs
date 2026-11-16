//! In-tree 128-bit non-cryptographic hash and canonical encoding (§9).
//!
//! The hash is wyhash-derived: two 64-bit lanes absorbed one little-endian word at a time with a
//! 64×64→128 "multiply-fold" mixer. It is fixed by test vectors and identical on every target,
//! because it uses only fixed-width integer arithmetic.

/// A 128-bit hash value.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Hash128(pub u128);

impl core::fmt::Display for Hash128 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{:032x}", self.0)
    }
}

const P0: u64 = 0xa076_1d64_78bd_642f;
const P1: u64 = 0xe703_7ed1_a0b4_28db;
const P2: u64 = 0x8ebc_6af0_9c88_c6e3;
const P3: u64 = 0x5899_65cc_7537_4cc3;

#[inline]
fn mum(x: u64, y: u64) -> u64 {
    let r = (x as u128) * (y as u128);
    (r as u64) ^ ((r >> 64) as u64)
}

/// Destination of a canonical encoding: either a hasher or a byte buffer.
pub trait Sink {
    fn bytes(&mut self, b: &[u8]);
    fn u8(&mut self, v: u8) {
        self.bytes(&[v]);
    }
    fn u16(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    fn u128(&mut self, v: u128) {
        self.bytes(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.bytes(&v.to_le_bytes());
    }
    fn bool(&mut self, v: bool) {
        self.u8(v as u8);
    }
    /// Length prefix. Lengths are always encoded as `u32`, never `usize` (P4).
    fn len(&mut self, n: usize) {
        self.u32(u32::try_from(n).unwrap_or(u32::MAX));
    }
    fn str(&mut self, s: &str) {
        self.len(s.len());
        self.bytes(s.as_bytes());
    }
}

/// Streaming 128-bit hasher.
#[derive(Clone, Debug)]
pub struct Hasher128 {
    a: u64,
    b: u64,
    buf: u64,
    nbuf: u32,
    len: u64,
}

impl Default for Hasher128 {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Hasher128 {
    pub fn new(seed: u64) -> Self {
        Hasher128 { a: seed ^ P0, b: seed.rotate_left(32) ^ P1, buf: 0, nbuf: 0, len: 0 }
    }

    #[inline]
    fn absorb(&mut self, w: u64) {
        self.a = mum(self.a ^ w ^ P1, P0 ^ self.b.rotate_left(17));
        self.b = mum(self.b ^ w.rotate_left(29) ^ P2, P3 ^ self.a);
    }

    pub fn finish(mut self) -> Hash128 {
        if self.nbuf > 0 {
            let w = self.buf;
            self.absorb(w);
        }
        let len = self.len;
        let a2 = mum(self.a ^ len ^ P0, self.b ^ P1);
        let b2 = mum(self.b ^ a2, P2 ^ len.rotate_left(7));
        let a3 = mum(a2 ^ P3, b2 ^ P0);
        let b3 = mum(b2 ^ P1, a3 ^ P2);
        Hash128(((a3 as u128) << 64) | b3 as u128)
    }
}

impl Sink for Hasher128 {
    fn bytes(&mut self, b: &[u8]) {
        for &byte in b {
            self.buf |= (byte as u64) << (8 * self.nbuf);
            self.nbuf += 1;
            if self.nbuf == 8 {
                let w = self.buf;
                self.absorb(w);
                self.buf = 0;
                self.nbuf = 0;
            }
        }
        self.len = self.len.wrapping_add(b.len() as u64);
    }
}

impl Sink for alloc::vec::Vec<u8> {
    fn bytes(&mut self, b: &[u8]) {
        self.extend_from_slice(b);
    }
}

/// Canonical encoding: fixed little-endian widths, explicit variant tags, `u32` lengths.
pub trait Canon {
    fn canon<S: Sink>(&self, s: &mut S);

    fn hash128(&self) -> Hash128 {
        let mut h = Hasher128::new(0);
        self.canon(&mut h);
        h.finish()
    }
}

impl<T: Canon> Canon for alloc::vec::Vec<T> {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.len(self.len());
        for x in self {
            x.canon(s);
        }
    }
}

impl<T: Canon> Canon for Option<T> {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            None => s.u8(0),
            Some(x) => {
                s.u8(1);
                x.canon(s);
            }
        }
    }
}

impl<T: Canon> Canon for alloc::boxed::Box<T> {
    fn canon<S: Sink>(&self, s: &mut S) {
        (**self).canon(s)
    }
}

impl Canon for alloc::string::String {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.str(self)
    }
}

impl Canon for u32 {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u32(*self)
    }
}

impl Canon for i32 {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.i32(*self)
    }
}

impl Canon for u8 {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u8(*self)
    }
}

impl Canon for bool {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.bool(*self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::string::ToString;

    fn h(b: &[u8]) -> Hash128 {
        let mut x = Hasher128::new(0);
        x.bytes(b);
        x.finish()
    }

    #[test]
    fn distinguishes_lengths_and_content() {
        assert_ne!(h(b""), h(b"\0"));
        assert_ne!(h(b"\0"), h(b"\0\0"));
        assert_ne!(h(b"abc"), h(b"abd"));
        assert_ne!(h(b"12345678"), h(b"123456789"));
    }

    #[test]
    fn chunking_does_not_matter() {
        let mut a = Hasher128::new(0);
        a.bytes(b"hello world, this is a test");
        let mut b = Hasher128::new(0);
        for c in b"hello world, this is a test".chunks(3) {
            b.bytes(c);
        }
        assert_eq!(a.finish(), b.finish());
    }

    /// Test vectors pin the function: any change to the algorithm breaks every replay.
    #[test]
    fn vectors() {
        assert_eq!(h(b"").to_string(), VEC_EMPTY);
        assert_eq!(h(b"tcg-engine").to_string(), VEC_NAME);
    }

    const VEC_EMPTY: &str = "8a5b56eb48300ea8c3a862b9d5d1e542";
    const VEC_NAME: &str = "f0c7b30040de8b82a6bc3f53a26efe8a";
}
