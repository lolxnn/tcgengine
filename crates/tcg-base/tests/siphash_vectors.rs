//! SipHash-2-4-128 against the reference implementation's 64 vectors (`siphash128.txt`).

use tcg_base::{Sink, SipHasher128};

fn key() -> [u8; 16] {
    core::array::from_fn(|i| i as u8)
}

fn vectors() -> Vec<String> {
    include_str!("siphash128.txt").lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(String::from).collect()
}

#[test]
fn reference_vectors() {
    let v = vectors();
    assert_eq!(v.len(), 64);
    for (len, expected) in v.iter().enumerate() {
        let message: Vec<u8> = (0..len as u8).collect();
        let mut h = SipHasher128::with_key(key());
        h.write(&message);
        assert_eq!(h.finish().to_string(), *expected, "message length {len}");
    }
}

#[test]
fn streaming_split_points_do_not_matter() {
    let message: Vec<u8> = (0..63u8).collect();
    let mut whole = SipHasher128::with_key(key());
    whole.write(&message);
    let expected = whole.finish();
    for split in 0..message.len() {
        let mut h = SipHasher128::with_key(key());
        h.bytes(&message[..split]);
        h.bytes(&message[split..]);
        assert_eq!(h.finish(), expected, "split at {split}");
    }
}
