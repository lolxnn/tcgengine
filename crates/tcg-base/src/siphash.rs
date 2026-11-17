//! SipHash-2-4 with 128-bit output (Aumasson & Bernstein; reference implementation
//! github.com/veorq/SipHash), streaming.
//!
//! The 128-bit variant differs from the 64-bit one in three places: `v1 ^= 0xee` at
//! initialization, `v2 ^= 0xee` (not `0xff`) before the first finalization, and a second
//! finalization after `v1 ^= 0xdd`. Output bytes: the first 64-bit word little-endian, then the
//! second.

use core::fmt;

use crate::canon::Sink;

/// A 128-bit digest, in output byte order.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct Hash128(pub [u8; 16]);

impl fmt::Display for Hash128 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for b in self.0 {
            write!(f, "{b:02x}")?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct SipHasher128 {
    v: [u64; 4],
    tail: u64,
    tail_len: u32,
    length: u64,
}

/// The engine's fixed key: hashing here detects desyncs, it doesn't authenticate.
const ENGINE_KEY: [u8; 16] = *b"tcg-engine-v0.5\0";

impl Default for SipHasher128 {
    fn default() -> Self {
        SipHasher128::with_key(ENGINE_KEY)
    }
}

impl SipHasher128 {
    pub fn with_key(key: [u8; 16]) -> SipHasher128 {
        let k0 = u64::from_le_bytes([key[0], key[1], key[2], key[3], key[4], key[5], key[6], key[7]]);
        let k1 = u64::from_le_bytes([key[8], key[9], key[10], key[11], key[12], key[13], key[14], key[15]]);
        SipHasher128 {
            v: [
                k0 ^ 0x736f_6d65_7073_6575,
                k1 ^ 0x646f_7261_6e64_6f6d ^ 0xee,
                k0 ^ 0x6c79_6765_6e65_7261,
                k1 ^ 0x7465_6462_7974_6573,
            ],
            tail: 0,
            tail_len: 0,
            length: 0,
        }
    }

    fn round(&mut self) {
        let v = &mut self.v;
        v[0] = v[0].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(13) ^ v[0];
        v[0] = v[0].rotate_left(32);
        v[2] = v[2].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(16) ^ v[2];
        v[0] = v[0].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(21) ^ v[0];
        v[2] = v[2].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(17) ^ v[2];
        v[2] = v[2].rotate_left(32);
    }

    fn compress(&mut self, m: u64) {
        self.v[3] ^= m;
        self.round();
        self.round();
        self.v[0] ^= m;
    }

    pub fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.tail |= u64::from(b) << (8 * self.tail_len);
            self.tail_len += 1;
            if self.tail_len == 8 {
                let m = self.tail;
                self.compress(m);
                self.tail = 0;
                self.tail_len = 0;
            }
        }
        self.length = self.length.wrapping_add(bytes.len() as u64);
    }

    pub fn finish(mut self) -> Hash128 {
        let last = self.tail | (self.length << 56);
        self.compress(last);
        self.v[2] ^= 0xee;
        for _ in 0..4 {
            self.round();
        }
        let first = self.v[0] ^ self.v[1] ^ self.v[2] ^ self.v[3];
        self.v[1] ^= 0xdd;
        for _ in 0..4 {
            self.round();
        }
        let second = self.v[0] ^ self.v[1] ^ self.v[2] ^ self.v[3];
        let mut out = [0u8; 16];
        out[..8].copy_from_slice(&first.to_le_bytes());
        out[8..].copy_from_slice(&second.to_le_bytes());
        Hash128(out)
    }
}

impl Sink for SipHasher128 {
    fn bytes(&mut self, b: &[u8]) {
        self.write(b);
    }
}
