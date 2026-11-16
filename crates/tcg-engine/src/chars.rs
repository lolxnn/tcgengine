//! Characteristics (P5) and the layer system (CR 613, §4.4).
//!
//! In the MVP the continuous-effects registry is always empty (capability gating keeps every
//! effect-creating card out), so `Chars` equals the copiable values. The path below is the real
//! one: base values, then each layer in order, applying registered effects by timestamp.

use alloc::vec::Vec;
use tcg_ir::{Canon, ColorSet, Keyword, Modification, Sink, TypeBits};

use crate::ids::ObjectId;

/// Intrinsic keyword bits: a derived cache for O(1) checks (ADR-004), not the model.
pub mod kw {
    pub const FLYING: u16 = 1 << 0;
    pub const REACH: u16 = 1 << 1;
    pub const HASTE: u16 = 1 << 2;
    pub const VIGILANCE: u16 = 1 << 3;
    pub const DEFENDER: u16 = 1 << 4;
    pub const COUNT: usize = 5;
}

/// Compact derived characteristics of an object.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Chars {
    pub types: TypeBits,
    pub supertypes: TypeBits,
    pub colors: ColorSet,
    pub power: i32,
    pub toughness: i32,
    pub keywords: u16,
    /// Mana types produced by intrinsic basic-land-type abilities (305.6), as a bitmask.
    pub land_mana: u8,
}

impl Chars {
    pub fn has(&self, kw: u16) -> bool {
        self.keywords & kw != 0
    }
    pub fn is(&self, t: tcg_ir::CardType) -> bool {
        self.types.has(t)
    }
}

impl Canon for Chars {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.types.canon(s);
        self.supertypes.canon(s);
        self.colors.canon(s);
        s.i32(self.power);
        s.i32(self.toughness);
        s.u16(self.keywords);
        s.u8(self.land_mana);
    }
}

/// CR 613.1 layers and 613.4 sublayers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Layer {
    Copy,
    Control,
    Text,
    Type,
    Color,
    Ability,
    PtCda,
    PtSet,
    PtModify,
    PtSwitch,
}

/// A continuous effect in the registry. Its layer is derived from what it modifies (§4.4).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ContinuousEffect {
    pub timestamp: u32,
    pub source: ObjectId,
    pub affected: Vec<ObjectId>,
    pub modification: Modification,
    /// Ends in the cleanup step (514.2).
    pub until_end_of_turn: bool,
}

impl ContinuousEffect {
    pub fn layer(&self) -> Layer {
        match self.modification {
            Modification::PtDelta { .. } => Layer::PtModify,
            Modification::AddKeyword(_) | Modification::RemoveKeyword(_) => Layer::Ability,
        }
    }
}

fn keyword_bit(k: &Keyword) -> u16 {
    match k {
        Keyword::Flying => kw::FLYING,
        Keyword::Reach => kw::REACH,
        Keyword::Haste => kw::HASTE,
        Keyword::Vigilance => kw::VIGILANCE,
        Keyword::Defender => kw::DEFENDER,
        _ => 0,
    }
}

const LAYERS: [Layer; 10] = [
    Layer::Copy,
    Layer::Control,
    Layer::Text,
    Layer::Type,
    Layer::Color,
    Layer::Ability,
    Layer::PtCda,
    Layer::PtSet,
    Layer::PtModify,
    Layer::PtSwitch,
];

/// From-scratch characteristics: base values, then each layer in order. `effects` must be sorted
/// by timestamp (613.7); dependency ordering (613.8) is not needed until a dependency-capable
/// effect kind exists, which the capability gate prevents.
pub(crate) fn compute(id: ObjectId, base: &Chars, effects: &[ContinuousEffect]) -> Chars {
    let mut c = *base;
    if effects.is_empty() {
        return c;
    }
    for layer in LAYERS {
        for e in effects.iter().filter(|e| e.layer() == layer && e.affected.contains(&id)) {
            match &e.modification {
                Modification::PtDelta { power, toughness } => {
                    c.power = c.power.saturating_add(*power);
                    c.toughness = c.toughness.saturating_add(*toughness);
                }
                Modification::AddKeyword(k) => c.keywords |= keyword_bit(k),
                Modification::RemoveKeyword(k) => c.keywords &= !keyword_bit(k),
            }
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_registry_is_identity() {
        let base = Chars { power: 2, toughness: 2, keywords: kw::FLYING, ..Chars::default() };
        let id = ObjectId { slot: 0, generation: 0 };
        assert_eq!(compute(id, &base, &[]), base);
    }

    #[test]
    fn layers_apply_in_order() {
        let base = Chars { power: 2, toughness: 2, ..Chars::default() };
        let id = ObjectId { slot: 0, generation: 0 };
        let e = |m| ContinuousEffect {
            timestamp: 1,
            source: id,
            affected: alloc::vec![id],
            modification: m,
            until_end_of_turn: true,
        };
        let effs = [e(Modification::PtDelta { power: 1, toughness: 1 }), e(Modification::AddKeyword(Keyword::Flying))];
        let c = compute(id, &base, &effs);
        assert_eq!((c.power, c.toughness), (3, 3));
        assert!(c.has(kw::FLYING));
    }
}
