//! Canonical encoding: the byte form every hash and every cross-platform comparison is computed
//! over (arch: engine.foundations.canon). Fixed little-endian widths; lengths as `u32`; no `usize`; collections in their
//! stored order (callers keep them in a canonical order).

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

/// Where canonical bytes go: a hasher, or a buffer in tests.
pub trait Sink {
    fn bytes(&mut self, b: &[u8]);

    fn u8(&mut self, x: u8) {
        self.bytes(&[x]);
    }
    fn u16(&mut self, x: u16) {
        self.bytes(&x.to_le_bytes());
    }
    fn u32(&mut self, x: u32) {
        self.bytes(&x.to_le_bytes());
    }
    fn u64(&mut self, x: u64) {
        self.bytes(&x.to_le_bytes());
    }
    fn u128(&mut self, x: u128) {
        self.bytes(&x.to_le_bytes());
    }
    fn i32(&mut self, x: i32) {
        self.bytes(&x.to_le_bytes());
    }
    fn i64(&mut self, x: i64) {
        self.bytes(&x.to_le_bytes());
    }
    fn bool(&mut self, x: bool) {
        self.u8(u8::from(x));
    }
    /// A collection length. Lengths beyond `u32` are a bug at engine sizes (arch: engine.api.limits).
    fn len(&mut self, n: usize) {
        self.u32(u32::try_from(n).expect("canonical length exceeds u32"));
    }
    /// A string: its length, then its bytes. A sink that reads the strings of a value overrides it
    /// (the derived encoding reaches every field, so it reaches every string).
    fn str(&mut self, x: &str) {
        self.len(x.len());
        self.bytes(x.as_bytes());
    }
    /// An enum variant's tag (`derive(Canon)`): written as its name.
    fn tag(&mut self, name: &str) {
        self.str(name);
    }
    /// A struct's name (`derive(Canon)`), before its fields: nothing is written.
    fn ty(&mut self, _name: &str) {}
}

impl Sink for Vec<u8> {
    fn bytes(&mut self, b: &[u8]) {
        self.extend_from_slice(b);
    }
}

/// A value with a canonical encoding. Enum encodings start with a stable `u8` tag chosen by the
/// implementer, never the Rust discriminant layout.
pub trait Canon {
    fn canon<S: Sink>(&self, s: &mut S);
}

macro_rules! canon_int {
    ($($t:ty => $m:ident),*) => { $(impl Canon for $t { fn canon<S: Sink>(&self, s: &mut S) { s.$m(*self) } })* };
}
canon_int!(u8 => u8, u16 => u16, u32 => u32, u64 => u64, u128 => u128, i32 => i32, i64 => i64, bool => bool);

impl Canon for str {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.str(self);
    }
}

impl Canon for String {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.as_str().canon(s);
    }
}

impl<T: Canon> Canon for [T] {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.len(self.len());
        for x in self {
            x.canon(s);
        }
    }
}

impl<T: Canon> Canon for Vec<T> {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.as_slice().canon(s);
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

impl<T: Canon + ?Sized> Canon for Box<T> {
    fn canon<S: Sink>(&self, s: &mut S) {
        (**self).canon(s);
    }
}

impl<T: Canon + ?Sized> Canon for alloc::sync::Arc<T> {
    fn canon<S: Sink>(&self, s: &mut S) {
        (**self).canon(s);
    }
}

/// A fixed-size array: its items, no length (the type fixes it).
impl<T: Canon, const N: usize> Canon for [T; N] {
    fn canon<S: Sink>(&self, s: &mut S) {
        for x in self {
            x.canon(s);
        }
    }
}

/// A tuple: its items in order, nothing else (the type fixes how many).
macro_rules! canon_tuple {
    ($(($($t:ident $i:tt),+))*) => {$(
        impl<$($t: Canon),+> Canon for ($($t,)+) {
            fn canon<S: Sink>(&self, s: &mut S) {
                $(self.$i.canon(s);)+
            }
        }
    )*};
}
canon_tuple!((A 0, B 1) (A 0, B 1, C 2) (A 0, B 1, C 2, D 3) (A 0, B 1, C 2, D 3, E 4));

impl Canon for crate::Pcg64 {
    fn canon<S: Sink>(&self, s: &mut S) {
        let (state, increment) = self.parts();
        s.u128(state);
        s.u128(increment);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn enc<T: Canon + ?Sized>(x: &T) -> Vec<u8> {
        let mut v = Vec::new();
        x.canon(&mut v);
        v
    }

    #[test]
    fn fixed_little_endian_widths() {
        assert_eq!(enc(&0x0102_0304u32), [4, 3, 2, 1]);
        assert_eq!(enc(&-1i32), [0xff; 4]);
        assert_eq!(enc("ab"), [2, 0, 0, 0, b'a', b'b']);
        assert_eq!(enc(&Some(7u8)), [1, 7]);
        assert_eq!(enc(&None::<u8>), [0]);
        assert_eq!(enc(&vec![1u16, 2]), [2, 0, 0, 0, 1, 0, 2, 0]);
        assert_eq!(enc(&[1u16, 2]), [1, 0, 2, 0]);
        assert_eq!(enc(&alloc::sync::Arc::new(7u8)), [7]);
    }
}
