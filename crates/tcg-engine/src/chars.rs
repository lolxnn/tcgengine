//! Characteristics (P5) and the layer system (CR 613, §4.4).
//!
//! In the MVP the continuous-effects registry is always empty (capability gating keeps every
//! effect-creating card out), so `Chars` equals the copiable values. The path below is the real
//! one: base values, then each layer in order, applying registered effects by timestamp.

use alloc::vec::Vec;
use tcg_ir::{Canon, ColorSet, Keyword, Modification, Sink, TypeBits};

use crate::ids::ObjectId;

/// Keyword and combat-restriction bits: a derived cache for O(1) checks (ADR-004), not the model.
pub mod kw {
    pub const FLYING: u32 = 1 << 0;
    pub const REACH: u32 = 1 << 1;
    pub const HASTE: u32 = 1 << 2;
    pub const VIGILANCE: u32 = 1 << 3;
    pub const DEFENDER: u32 = 1 << 4;
    pub const FIRST_STRIKE: u32 = 1 << 5;
    pub const DOUBLE_STRIKE: u32 = 1 << 6;
    pub const TRAMPLE: u32 = 1 << 7;
    pub const DEATHTOUCH: u32 = 1 << 8;
    pub const LIFELINK: u32 = 1 << 9;
    pub const MENACE: u32 = 1 << 10;
    pub const INTIMIDATE: u32 = 1 << 11;
    pub const HEXPROOF: u32 = 1 << 12;
    pub const INDESTRUCTIBLE: u32 = 1 << 13;
    /// "can't block"
    pub const CANT_BLOCK: u32 = 1 << 14;
    /// "can't be blocked"
    pub const CANT_BE_BLOCKED: u32 = 1 << 15;
    /// "can block only creatures with flying"
    pub const BLOCKS_ONLY_FLYING: u32 = 1 << 16;
    pub const COUNT: usize = 17;
}

/// Protection quality bits (702.16): the five colors, then creatures.
pub mod prot {
    pub const CREATURES: u8 = 1 << 5;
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
    pub keywords: u32,
    /// Mana types produced by intrinsic basic-land-type abilities (305.6), as a bitmask.
    pub land_mana: u8,
    /// Basic land types (Plains, Island, Swamp, Mountain, Forest = bits 0..5), for landwalk.
    pub basic_types: u8,
    /// Landwalk abilities, by basic land type bit (702.14).
    pub landwalk: u8,
    /// Protection qualities (`prot`): color bits 0..5 (W U B R G), creatures.
    pub protection: u8,
}

impl Chars {
    pub fn has(&self, kw: u32) -> bool {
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
        s.u32(self.keywords);
        s.u8(self.land_mana);
        s.u8(self.basic_types);
        s.u8(self.landwalk);
        s.u8(self.protection);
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

/// Bit index of a basic land type subtype.
pub(crate) fn basic_type_bit(t: &tcg_ir::Subtype) -> u8 {
    match t {
        tcg_ir::Subtype::Plains => 1,
        tcg_ir::Subtype::Island => 1 << 1,
        tcg_ir::Subtype::Swamp => 1 << 2,
        tcg_ir::Subtype::Mountain => 1 << 3,
        tcg_ir::Subtype::Forest => 1 << 4,
        tcg_ir::Subtype::Other(_) => 0,
    }
}

/// Add or remove a keyword's effect on the cached characteristics. Returns false for keywords
/// with no cached representation (the capability gate rejects those).
pub(crate) fn apply_keyword(c: &mut Chars, k: &Keyword, add: bool) -> bool {
    let (bits, landwalk, protection): (u32, u8, u8) = match k {
        Keyword::Flying => (kw::FLYING, 0, 0),
        Keyword::Reach => (kw::REACH, 0, 0),
        Keyword::Haste => (kw::HASTE, 0, 0),
        Keyword::Vigilance => (kw::VIGILANCE, 0, 0),
        Keyword::Defender => (kw::DEFENDER, 0, 0),
        Keyword::FirstStrike => (kw::FIRST_STRIKE, 0, 0),
        Keyword::DoubleStrike => (kw::DOUBLE_STRIKE, 0, 0),
        Keyword::Trample => (kw::TRAMPLE, 0, 0),
        Keyword::Deathtouch => (kw::DEATHTOUCH, 0, 0),
        Keyword::Lifelink => (kw::LIFELINK, 0, 0),
        Keyword::Menace => (kw::MENACE, 0, 0),
        Keyword::Intimidate => (kw::INTIMIDATE, 0, 0),
        Keyword::Hexproof => (kw::HEXPROOF, 0, 0),
        Keyword::Indestructible => (kw::INDESTRUCTIBLE, 0, 0),
        Keyword::Landwalk(t) => (0, basic_type_bit(t), 0),
        Keyword::Protection(tcg_ir::ProtectionFrom::Color(col)) => (0, 0, 1 << *col as u8),
        Keyword::Protection(tcg_ir::ProtectionFrom::Creatures) => (0, 0, prot::CREATURES),
        Keyword::Ward(_) | Keyword::Prowess => return false,
    };
    if add {
        c.keywords |= bits;
        c.landwalk |= landwalk;
        c.protection |= protection;
    } else {
        c.keywords &= !bits;
        c.landwalk &= !landwalk;
        c.protection &= !protection;
    }
    true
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
                Modification::AddKeyword(k) => {
                    apply_keyword(&mut c, k, true);
                }
                Modification::RemoveKeyword(k) => {
                    apply_keyword(&mut c, k, false);
                }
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
