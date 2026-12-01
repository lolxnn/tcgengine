//! IR v2 card definitions (`docs/architectures/ir-v2.md`).
//!
//! Characteristics (ir-v2 §4) and, from K2, programs ([`prog`]): spell and activated abilities.
//! Triggered, static and keyword abilities arrive in K3–K4.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod creature_types;
mod subtypes;
pub use creature_types::CREATURE_TYPES;
pub use subtypes::LAND_TYPES;
pub mod normal;
pub mod prog;
pub use normal::{LAYERS, Layer};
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

/// 107.4e: the ten two-color pairs of hybrid symbols, by index (W U B R G = 0..5).
pub const HYBRID_PAIRS: [(u8, u8); 10] =
    [(0, 1), (0, 2), (0, 3), (0, 4), (1, 2), (1, 3), (1, 4), (2, 3), (2, 4), (3, 4)];

/// A mana cost (107.4, 202.1).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ManaCost {
    pub generic: u32,
    /// W U B R G
    pub colored: [u32; 5],
    /// The number of {X} symbols (107.3).
    pub x: u32,
    /// 107.4f: Phyrexian mana symbols {W/P} … {G/P}, W U B R G: each paid with one mana of its
    /// color or 2 life.
    pub phyrexian: [u32; 5],
    /// 107.4e: hybrid symbols {W/U} …, by color pair (`HYBRID_PAIRS`): each paid with one mana
    /// of either color.
    pub hybrid: [u8; 10],
    /// 107.4e: monocolored hybrid symbols {2/W} …, W U B R G: each paid with one mana of its
    /// color or two generic mana.
    pub twobrid: [u8; 5],
    /// 107.4c: {C} symbols, each paid only with colorless mana.
    pub colorless: u32,
    /// 107.4h: {S} symbols, each paid with one mana of any type produced by a snow source.
    /// Effects that reduce the generic mana to pay don't affect them.
    pub snow: u32,
}

/// The derived text, with `snow` only when there is any: programs are hashed through their `Debug`
/// text (`CardDef::canon`), so cards without {S} hash as before it existed.
impl core::fmt::Debug for ManaCost {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let mut d = f.debug_struct("ManaCost");
        d.field("generic", &self.generic)
            .field("colored", &self.colored)
            .field("x", &self.x)
            .field("phyrexian", &self.phyrexian)
            .field("hybrid", &self.hybrid)
            .field("twobrid", &self.twobrid)
            .field("colorless", &self.colorless);
        if self.snow > 0 {
            d.field("snow", &self.snow);
        }
        d.finish()
    }
}

impl ManaCost {
    /// Parses `{2}{G}{G}`, `{X}`, `{C}`, snow `{S}`, Phyrexian `{G/P}`, hybrid `{G/W}` (either order)
    /// and `{2/W}`; anything else (Phyrexian hybrid) is rejected.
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
                "C" => cost.colorless += 1,
                "S" => cost.snow += 1,
                "W/P" => cost.phyrexian[0] += 1,
                "U/P" => cost.phyrexian[1] += 1,
                "B/P" => cost.phyrexian[2] += 1,
                "R/P" => cost.phyrexian[3] += 1,
                "G/P" => cost.phyrexian[4] += 1,
                h if h.len() == 3 && h.as_bytes()[1] == b'/' => {
                    let color = |b: u8| b"WUBRG".iter().position(|&x| x == b).map(|i| i as u8);
                    let (a, b) = (h.as_bytes()[0], h.as_bytes()[2]);
                    match (a, color(a), color(b)) {
                        (b'2', None, Some(c)) => cost.twobrid[c as usize] += 1,
                        (_, Some(x), Some(y)) if x != y => {
                            let pair = (x.min(y), x.max(y));
                            cost.hybrid[HYBRID_PAIRS.iter().position(|&p| p == pair)?] += 1;
                        }
                        _ => return None,
                    }
                }
                n => cost.generic += n.parse::<u32>().ok()?,
            }
            rest = &inner[end + 1..];
        }
        Some(cost)
    }

    /// 118.7b–g: this cost reduced by an amount of mana written as mana symbols (702.193b, power-up:
    /// "reduced by this permanent's mana cost"). Generic reduces generic; a colored symbol (and a
    /// Phyrexian one, 118.7f) one mana of its color, else generic (118.7b, 118.7c); {C} colorless,
    /// else generic (118.7d); {S} generic (118.7g); a hybrid symbol the half that reduces mana of
    /// its color, else one generic (118.7e); {X} nothing (it is 0 on a permanent, 107.3).
    /// A hybrid, Phyrexian or {2/c} symbol of the cost is of its colors too (107.4e). Which symbol a
    /// colored reduction takes is the player's choice (601.2f): a plain one first, which leaves a
    /// cost no harder to pay; between the others (a {G/U} or a {G/P} left), the order here
    /// (Phyrexian, {2/c}, hybrid) is a choice not asked (no card yet has both kinds of one color).
    #[must_use]
    pub fn reduced_by(&self, by: &ManaCost) -> ManaCost {
        let mut m = *self;
        let mut generic = by.generic + by.snow;
        fn color(m: &mut ManaCost, c: usize) -> bool {
            if m.colored[c] > 0 {
                m.colored[c] -= 1;
            } else if m.phyrexian[c] > 0 {
                m.phyrexian[c] -= 1;
            } else if m.twobrid[c] > 0 {
                m.twobrid[c] -= 1;
            } else if let Some(k) = (0..10)
                .find(|&k| m.hybrid[k] > 0 && (HYBRID_PAIRS[k].0 as usize == c || HYBRID_PAIRS[k].1 as usize == c))
            {
                m.hybrid[k] -= 1;
            } else {
                return false;
            }
            true
        }
        for c in 0..5 {
            for _ in 0..by.colored[c] + by.phyrexian[c] {
                if !color(&mut m, c) {
                    generic += 1;
                }
            }
        }
        for _ in 0..by.colorless {
            if m.colorless > 0 {
                m.colorless -= 1;
            } else {
                generic += 1;
            }
        }
        for (k, &(a, b)) in HYBRID_PAIRS.iter().enumerate() {
            for _ in 0..by.hybrid[k] {
                if !color(&mut m, a as usize) && !color(&mut m, b as usize) {
                    generic += 1;
                }
            }
        }
        // {2/c}: its color's half if that reduces a symbol of the color, else its two generic.
        for (c, &n) in by.twobrid.iter().enumerate() {
            for _ in 0..n {
                if !color(&mut m, c) {
                    generic += 2;
                }
            }
        }
        m.generic = m.generic.saturating_sub(generic);
        m
    }

    /// The sum of two costs, symbol by symbol (an additional cost added to a total, 601.2f).
    pub fn add(&mut self, o: &ManaCost) {
        self.generic += o.generic;
        self.x += o.x;
        self.colorless += o.colorless;
        self.snow += o.snow;
        for k in 0..5 {
            self.colored[k] += o.colored[k];
            self.phyrexian[k] += o.phyrexian[k];
            self.twobrid[k] += o.twobrid[k];
        }
        for k in 0..10 {
            self.hybrid[k] += o.hybrid[k];
        }
    }

    /// 105.2, 202.2: the colors its symbols give (hybrid: both of its colors), W U B R G as bits.
    pub fn color_bits(&self) -> u8 {
        let mut bits = 0u8;
        for k in 0..5 {
            if self.colored[k] > 0 || self.phyrexian[k] > 0 || self.twobrid[k] > 0 {
                bits |= 1 << k;
            }
        }
        for (k, &(a, b)) in HYBRID_PAIRS.iter().enumerate() {
            if self.hybrid[k] > 0 {
                bits |= (1 << a) | (1 << b);
            }
        }
        bits
    }

    /// 202.3
    pub fn mana_value(&self) -> u32 {
        // 202.3: a Phyrexian symbol counts 1, like its colored symbol.
        // 202.3f: a hybrid symbol counts 1, a {2/W} symbol 2. ({S} counts 1, as each mana symbol.)
        self.generic
            + self.colorless
            + self.snow
            + self.colored.iter().sum::<u32>()
            + self.phyrexian.iter().sum::<u32>()
            + self.hybrid.iter().map(|&n| u32::from(n)).sum::<u32>()
            + 2 * self.twobrid.iter().map(|&n| u32::from(n)).sum::<u32>()
    }
}

/// One card (ir-v2 §4); a double-faced card's back face is `back` (712).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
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
    /// A color indicator or a token's stated colors (202.2e, 111.3), W U B R G = 0..5.
    pub colors: Vec<u8>,
    /// 306.5a: printed loyalty.
    pub loyalty: Option<i32>,
    pub abilities: Vec<Ability>,
    /// 712.1: the back face of a (nonmodal) double-faced card.
    pub back: Option<alloc::boxed::Box<CardDef>>,
    /// 716.2: an adventurer card's Adventure: the alternative characteristics it has as a spell
    /// cast as an Adventure (an instant or sorcery with the Adventure subtype).
    pub adventure: Option<alloc::boxed::Box<CardDef>>,
    /// 719.2, 702.160a: a prototype card's alternative characteristics: the card with the
    /// prototype's mana cost, power and toughness (its color follows that mana cost, 719.3b);
    /// everything else the same (719.5).
    pub prototype: Option<alloc::boxed::Box<CardDef>>,
    /// 702.103: a bestow card's bestow cost and its characteristics while bestowed (702.103b: an
    /// Aura enchantment with enchant creature, not a creature; the rest, its abilities included
    /// and in the same places, is the card's own).
    pub bestow: Option<(alloc::boxed::Box<CardDef>, crate::prog::Cost)>,
    /// 723.2: a preparation card's prepare spell: the alternative characteristics a copy cast
    /// from exile has (never the card itself, 723.3, 723.4).
    pub prepare: Option<alloc::boxed::Box<CardDef>>,
    /// 712.3: a modal double-faced card (`back` is its other face, cast or played instead).
    pub modal: bool,
    /// 709.1: a split card's two halves (the card's own characteristics are the combined ones,
    /// 709.4).
    pub halves: Vec<CardDef>,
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
                // 107.4e: written only when present (other cards hash as before).
                if c.hybrid != [0; 10] || c.twobrid != [0; 5] {
                    s.u8(0x48);
                    for n in c.hybrid.iter().chain(c.twobrid.iter()) {
                        s.u8(*n);
                    }
                }
                // 107.4h: likewise.
                if c.snow > 0 {
                    s.u8(0x73);
                    s.u32(c.snow);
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
        if let Some(a) = &self.adventure {
            s.u8(0x41);
            a.canon(s);
        }
        if self.modal {
            s.u8(0x4d);
        }
        if !self.halves.is_empty() {
            s.u8(0x53);
            s.len(self.halves.len());
            for h in &self.halves {
                h.canon(s);
            }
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
        // 107.4e, 202.3f: hybrid symbols in either order; {2/W} counts 2.
        let h = ManaCost::parse("{1}{W/U}{U/W}{2/R}").unwrap();
        assert_eq!((h.hybrid[0], h.twobrid[3], h.mana_value()), (2, 1, 5));
        assert_eq!(h.color_bits(), 0b01011);
        assert_eq!(ManaCost::parse("{W/W}"), None);
        assert_eq!(ManaCost::parse("{B/G/P}"), None);
        // 107.4c: {C}, paid only with colorless mana.
        let c = ManaCost::parse("{5}{C}").unwrap();
        assert_eq!((c.generic, c.colorless, c.mana_value()), (5, 1, 6));
        // 107.4h: {S}, one mana from a snow source; it counts toward mana value.
        let s = ManaCost::parse("{2}{S}{S}").unwrap();
        assert_eq!((s.generic, s.snow, s.mana_value()), (2, 2, 4));
        // Without {S}, the text (which programs are hashed by) is the derived one's.
        assert!(!alloc::format!("{c:?}").contains("snow"));
        assert!(alloc::format!("{s:?}").contains("snow: 2"));
    }

    /// 118.7b–g: a cost reduced by a mana cost (power-up, 702.193b).
    #[test]
    fn reduced_by_mana() {
        let p = |s: &str| ManaCost::parse(s).unwrap();
        // Colored reduces its color; the excess, generic.
        assert_eq!(p("{5}{W}{W}").reduced_by(&p("{2}{W}")), p("{3}{W}"));
        assert_eq!(p("{4}{G}").reduced_by(&p("{1}{G}{G}")), p("{2}"));
        // A color the cost doesn't have reduces generic (118.7b, 118.7c).
        assert_eq!(p("{6}{R}").reduced_by(&p("{2}{U}")), p("{3}{R}"));
        assert_eq!(p("{C}{W}{U}{B}{R}{G}").reduced_by(&p("{R}{W}{B}")), p("{C}{U}{G}"));
        // A hybrid symbol of the cost is of its colors (107.4e); one in the reduction takes the
        // half that reduces something of its color (118.7e).
        assert_eq!(p("{4}{G/U}").reduced_by(&p("{1}{G/U}")), p("{3}"));
        assert_eq!(p("{5}{R/G}{R/G}").reduced_by(&p("{3}{R/G}")), p("{2}{R/G}"));
        assert_eq!(p("{4}{B}").reduced_by(&p("{G/U}")), p("{3}{B}"));
        // A plain symbol first, so what is left is no harder to pay.
        assert_eq!(p("{G}{G/U}").reduced_by(&p("{G}")), p("{G/U}"));
        // {C} (118.7d), {S} (118.7g), {X} (0 on a permanent).
        assert_eq!(p("{2}{C}").reduced_by(&p("{C}{C}")), p("{1}"));
        assert_eq!(p("{3}{S}").reduced_by(&p("{S}")), p("{2}{S}"));
        assert_eq!(p("{X}{U}{U}").reduced_by(&p("{U}")), p("{X}{U}"));
        // Never below {0}.
        assert_eq!(p("{1}{R}").reduced_by(&p("{4}{R}{R}")), p("{0}"));
    }

    #[test]
    fn type_names() {
        assert_eq!(CardType::parse("creature"), Some(CardType::Creature));
        assert_eq!(Supertype::parse("Basic"), Some(Supertype::Basic));
        assert!(!CardType::Instant.is_permanent());
    }
}
