//! Deterministic foundations of the engine (arch: principles.determinism, engine.foundations).
//!
//! - [`Pcg64`]: PCG XSL-RR 128/64 (pcg-c `setseq`), with Lemire's unbiased bounded sampling and a
//!   Fisher–Yates shuffle. Pinned by the pcg-c reference output and by vectors from an
//!   independent reference implementation.
//! - [`SipHasher128`]: SipHash-2-4 with 128-bit output (arch: engine.foundations.siphash), pinned by the reference
//!   implementation's vectors.
//! - [`Sink`] / [`Canon`]: canonical encoding (fixed little-endian widths, no `usize`), the input
//!   of every hash.
//! - [`Arena`]: generational arena; an [`Id`] is never reused.
//!
//! No floating point, no `usize` in any encoded form, no hashing-order dependence.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod arena;
mod canon;
mod rng;
mod siphash;

pub use arena::{Arena, Id};
pub use canon::{Canon, Sink};
pub use rng::Pcg64;
pub use siphash::{Hash128, SipHasher128};
