//! The derived encoding, byte for byte: these bytes are what card hashes are computed over, so a
//! change here moves every hash on record (`cards/verify/`).

use tcg_base::{Canon, Hash128, SipHasher128};
use tcg_derive::Canon;

fn enc<T: Canon>(x: &T) -> Vec<u8> {
    let mut v = Vec::new();
    x.canon(&mut v);
    v
}

fn hash<T: Canon>(x: &T) -> Hash128 {
    let mut h = SipHasher128::default();
    x.canon(&mut h);
    h.finish()
}

#[derive(Canon)]
struct Pair(u16, bool);

#[derive(Canon)]
struct Unit;

#[derive(Canon)]
enum Shape {
    Dot,
    Line(u8),
    Box { w: u8, h: u8 },
}

#[test]
fn golden_bytes() {
    assert_eq!(enc(&Pair(0x0102, true)), [2, 1, 1, 0]);
    assert_eq!(enc(&Unit), [0]);
    // A variant: its name (u32 length, bytes), its fields, the end of the variant.
    assert_eq!(enc(&Shape::Dot), [3, 0, 0, 0, b'D', b'o', b't', 0]);
    assert_eq!(enc(&Shape::Line(7)), [4, 0, 0, 0, b'L', b'i', b'n', b'e', 7, 0]);
    assert_eq!(enc(&Shape::Box { w: 2, h: 3 }), [3, 0, 0, 0, b'B', b'o', b'x', 2, 3, 0]);
    assert_eq!(enc(&vec![Shape::Dot]), [1, 0, 0, 0, 3, 0, 0, 0, b'D', b'o', b't', 0]);
}

/// The tag is the variant's name, not its position: the same value in a reordered enum encodes
/// the same; a renamed variant encodes differently, unless `name` keeps the old tag.
#[test]
fn tags_are_names() {
    #[derive(Canon)]
    enum Reordered {
        Box { w: u8, h: u8 },
        Line(u8),
        Extra,
        Dot,
    }
    #[derive(Canon)]
    enum Renamed {
        Point,
    }
    #[derive(Canon)]
    enum RenamedKept {
        #[canon(name = "Dot")]
        Point,
    }
    let _ = (Reordered::Extra, Reordered::Line(0), Reordered::Box { w: 0, h: 0 });
    assert_eq!(enc(&Reordered::Dot), enc(&Shape::Dot));
    assert_eq!(enc(&Reordered::Box { w: 2, h: 3 }), enc(&Shape::Box { w: 2, h: 3 }));
    assert_ne!(enc(&Renamed::Point), enc(&Shape::Dot));
    assert_ne!(hash(&Renamed::Point), hash(&Shape::Dot));
    assert_eq!(enc(&RenamedKept::Point), enc(&Shape::Dot));
}

/// A field added later (`#[canon(added)]`) changes nothing while it is its default, and is
/// written with its name when it isn't.
#[test]
fn added_fields() {
    #[derive(Canon)]
    struct Before {
        a: u8,
        b: Option<u8>,
    }
    #[derive(Canon)]
    struct After {
        a: u8,
        b: Option<u8>,
        #[canon(added)]
        c: bool,
        #[canon(added)]
        d: Vec<u8>,
    }
    #[derive(Canon)]
    enum V {
        S {
            x: u8,
            #[canon(added)]
            y: u32,
        },
    }
    let before = Before { a: 1, b: Some(2) };
    assert_eq!(enc(&before), [1, 1, 2, 0]);
    assert_eq!(enc(&After { a: 1, b: Some(2), c: false, d: vec![] }), enc(&before));
    assert_eq!(hash(&After { a: 1, b: Some(2), c: false, d: vec![] }), hash(&before));
    assert_eq!(enc(&After { a: 1, b: Some(2), c: true, d: vec![] }), [1, 1, 2, 1, 1, 0, 0, 0, b'c', 1, 0]);
    assert_eq!(enc(&After { a: 1, b: None, c: false, d: vec![9] }), [1, 0, 1, 1, 0, 0, 0, b'd', 1, 0, 0, 0, 9, 0]);
    assert_eq!(enc(&V::S { x: 4, y: 0 }), [1, 0, 0, 0, b'S', 4, 0]);
    assert_eq!(enc(&V::S { x: 4, y: 5 }), [1, 0, 0, 0, b'S', 4, 1, 1, 0, 0, 0, b'y', 5, 0, 0, 0, 0]);
}

/// Generic types bound their parameters by `Canon`.
#[test]
fn generics() {
    #[derive(Canon)]
    struct Wrap<T> {
        inner: T,
    }
    assert_eq!(enc(&Wrap { inner: Pair(1, false) }), [1, 0, 0, 0, 0]);
}
