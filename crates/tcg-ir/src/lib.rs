//! `tcg-ir`: the intermediate representation that card front-ends compile to and the engine
//! executes (P7). Versioned, canonically encoded and hashed. Zero non-optional dependencies.
#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod analysis;
pub mod build;
pub mod card;
pub mod fields;
pub mod hash;

pub use card::*;
pub use fields::{EventKind, EventKindSet, FieldSet};
pub use hash::{Canon, Hash128, Hasher128, Sink};
