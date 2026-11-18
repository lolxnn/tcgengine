//! IR v2 card definitions (`docs/architectures/ir-v2.md`).
//!
//! Characteristics (ir-v2 §4) and, from K2, programs ([`prog`]): spell and activated abilities.
//! Triggered, static and keyword abilities arrive in K3–K4.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod prog;
pub use prog::*;

use alloc::string::String;
use alloc::vec::Vec;

use tcg_base::{Canon, Sink};

/// Card types (205.2a), in a fixed order that is also their canonical encoding.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum CardType {
    Artifact,
    Battle,
    Creature,
    Enchantment,
    Instant,
    Kindred,
    Land,
    Planeswalker,
    Sorcery,
}

/// Supertypes (205.4a).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Supertype {
    Basic,
    Legendary,
    Ongoing,
    Snow,
    World,
}

impl CardType {
    pub const ALL: [CardType; 9] = [
        CardType::Artifact,
        CardType::Battle,
        CardType::Creature,
        CardType::Enchantment,
        CardType::Instant,
        CardType::Kindred,
        CardType::Land,
        CardType::Planeswalker,
        CardType::Sorcery,
    ];

    pub fn parse(s: &str) -> Option<CardType> {
        CardType::ALL.into_iter().find(|t| t.name().eq_ignore_ascii_case(s))
    }

    pub fn name(self) -> &'static str {
        match self {
            CardType::Artifact => "Artifact",
            CardType::Battle => "Battle",
            CardType::Creature => "Creature",
            CardType::Enchantment => "Enchantment",
            CardType::Instant => "Instant",
            CardType::Kindred => "Kindred",
            CardType::Land => "Land",
            CardType::Planeswalker => "Planeswalker",
            CardType::Sorcery => "Sorcery",
        }
    }

    /// 110.4: the permanent types.
    pub fn is_permanent(self) -> bool {
        !matches!(self, CardType::Instant | CardType::Sorcery | CardType::Kindred)
    }
}

impl Supertype {
    pub const ALL: [Supertype; 5] =
        [Supertype::Basic, Supertype::Legendary, Supertype::Ongoing, Supertype::Snow, Supertype::World];

    pub fn parse(s: &str) -> Option<Supertype> {
        Supertype::ALL.into_iter().find(|t| t.name().eq_ignore_ascii_case(s))
    }

    pub fn name(self) -> &'static str {
        match self {
            Supertype::Basic => "Basic",
            Supertype::Legendary => "Legendary",
            Supertype::Ongoing => "Ongoing",
            Supertype::Snow => "Snow",
            Supertype::World => "World",
        }
    }
}

/// A mana cost (107.4, 202.1). K1: generic and the five colored pips only.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct ManaCost {
    pub generic: u32,
    /// W U B R G
    pub colored: [u32; 5],
    /// The number of {X} symbols (107.3).
    pub x: u32,
    /// 107.4f: Phyrexian mana symbols {W/P} … {G/P}, W U B R G: each paid with one mana of its
    /// color or 2 life.
    pub phyrexian: [u32; 5],
}

impl ManaCost {
    /// Parses `{2}{G}{G}`, `{X}` and Phyrexian `{G/P}`; anything else (hybrid, {C}) is rejected.
    pub fn parse(s: &str) -> Option<ManaCost> {
        let mut cost = ManaCost::default();
        let mut rest = s.trim();
        while !rest.is_empty() {
            let inner = rest.strip_prefix('{')?;
            let end = inner.find('}')?;
            let sym = &inner[..end];
            match sym {
                "W" => cost.colored[0] += 1,
                "U" => cost.colored[1] += 1,
                "B" => cost.colored[2] += 1,
                "R" => cost.colored[3] += 1,
                "G" => cost.colored[4] += 1,
                "X" => cost.x += 1,
                "W/P" => cost.phyrexian[0] += 1,
                "U/P" => cost.phyrexian[1] += 1,
                "B/P" => cost.phyrexian[2] += 1,
                "R/P" => cost.phyrexian[3] += 1,
                "G/P" => cost.phyrexian[4] += 1,
                n => cost.generic += n.parse::<u32>().ok()?,
            }
            rest = &inner[end + 1..];
        }
        Some(cost)
    }

    /// 202.3
    pub fn mana_value(&self) -> u32 {
        // 202.3: a Phyrexian symbol counts 1, like its colored symbol.
        self.generic + self.colored.iter().sum::<u32>() + self.phyrexian.iter().sum::<u32>()
    }
}

/// One card (ir-v2 §4); a double-faced card's back face is `back` (712).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct CardDef {
    pub name: String,
    pub oracle_id: Option<String>,
    /// `None` is "no mana cost", which is not `{0}` (202.1b).
    pub mana_cost: Option<ManaCost>,
    /// Sorted, deduplicated.
    pub supertypes: Vec<Supertype>,
    /// Sorted, deduplicated.
    pub types: Vec<CardType>,
    /// Lowercase, sorted, deduplicated (205.3).
    pub subtypes: Vec<String>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// A color indicator or a token's stated colors (202.2e, 111.4), W U B R G = 0..5.
    pub colors: Vec<u8>,
    /// 306.5b: printed loyalty.
    pub loyalty: Option<i32>,
    pub abilities: Vec<Ability>,
    /// 712.1: the back face of a (nonmodal) double-faced card.
    pub back: Option<alloc::boxed::Box<CardDef>>,
}

impl CardDef {
    pub fn has_type(&self, t: CardType) -> bool {
        self.types.contains(&t)
    }

    /// Put the set-valued fields in canonical order (R6).
    pub fn normalize(&mut self) {
        self.supertypes.sort();
        self.supertypes.dedup();
        self.types.sort();
        self.types.dedup();
        for s in &mut self.subtypes {
            *s = s.to_lowercase();
        }
        self.subtypes.sort();
        self.subtypes.dedup();
    }
}

impl Canon for CardDef {
    fn canon<S: Sink>(&self, s: &mut S) {
        self.name.canon(s);
        self.oracle_id.canon(s);
        match &self.mana_cost {
            None => s.u8(0),
            Some(c) => {
                s.u8(1);
                s.u32(c.generic);
                for n in c.colored {
                    s.u32(n);
                }
                if c.x > 0 {
                    s.u32(c.x);
                }
            }
        }
        s.len(self.supertypes.len());
        for t in &self.supertypes {
            s.u8(*t as u8);
        }
        s.len(self.types.len());
        for t in &self.types {
            s.u8(*t as u8);
        }
        self.subtypes.canon(s);
        self.power.canon(s);
        self.toughness.canon(s);
        if let Some(l) = self.loyalty {
            s.u8(0x4c);
            l.canon(s);
        }
        if !self.colors.is_empty() {
            s.len(self.colors.len());
            for c in &self.colors {
                s.u8(*c);
            }
        }
        // Programs are encoded through their derived `Debug` text: deterministic, identical on
        // every platform, and it changes exactly when the IR does. A hand-written encoding can
        // replace it if a format needs stability across IR versions.
        s.len(self.abilities.len());
        for a in &self.abilities {
            alloc::format!("{a:?}").canon(s);
        }
        if let Some(b) = &self.back {
            s.u8(0x42);
            b.canon(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mana_costs() {
        let c = ManaCost::parse("{2}{G}{G}").unwrap();
        assert_eq!((c.generic, c.colored, c.mana_value()), (2, [0, 0, 0, 0, 2], 4));
        assert_eq!(ManaCost::parse(""), Some(ManaCost::default()));
        // 107.3, 202.3e: X counts as 0 for mana value.
        let x = ManaCost::parse("{X}{R}").unwrap();
        assert_eq!((x.x, x.mana_value()), (1, 1));
        assert_eq!(ManaCost::parse("{W/U}"), None);
    }

    #[test]
    fn type_names() {
        assert_eq!(CardType::parse("creature"), Some(CardType::Creature));
        assert_eq!(Supertype::parse("Basic"), Some(Supertype::Basic));
        assert!(!CardType::Instant.is_permanent());
    }
}
