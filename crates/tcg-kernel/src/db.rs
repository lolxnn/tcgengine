//! The card database and the capability gate (SPEC §10.6).

use alloc::string::String;
use alloc::vec::Vec;

use tcg_base::{Canon, Hash128, Sink, SipHasher128};
use tcg_ir::{CardDef, CardType};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct CardId(pub u32);

impl Canon for CardId {
    fn canon<S: Sink>(&self, s: &mut S) {
        s.u32(self.0);
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum DbError {
    TooManyCards,
}

#[derive(Debug)]
pub struct CardDb {
    cards: Vec<CardDef>,
    supported: Vec<Result<(), String>>,
    /// Prelude keyword definitions (v0.5 §5.9), by name.
    keywords: Vec<(String, Vec<tcg_ir::Ability>)>,
    hash: Hash128,
}

impl CardDb {
    pub fn new(cards: Vec<CardDef>) -> Result<CardDb, DbError> {
        CardDb::with_keywords(cards, Vec::new())
    }

    /// A database with the prelude's keyword definitions (`tcg_lang::Prelude::keywords`).
    pub fn with_keywords(
        mut cards: Vec<CardDef>,
        keywords: Vec<(String, Vec<tcg_ir::Ability>)>,
    ) -> Result<CardDb, DbError> {
        if u32::try_from(cards.len()).is_err() {
            return Err(DbError::TooManyCards);
        }
        for c in &mut cards {
            c.normalize();
        }
        let supported = cards.iter().map(|c| gate(c, &keywords)).collect();
        let mut h = SipHasher128::default();
        cards.canon(&mut h);
        alloc::format!("{keywords:?}").canon(&mut h);
        Ok(CardDb { hash: h.finish(), cards, supported, keywords })
    }

    /// A keyword's prelude definition; empty for intrinsic keywords (read by procedures).
    pub(crate) fn keyword(&self, name: &str) -> &[tcg_ir::Ability] {
        self.keywords.iter().find(|(n, _)| n == name).map_or(&[], |(_, a)| a.as_slice())
    }

    pub fn len(&self) -> u32 {
        self.cards.len() as u32
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn get(&self, id: CardId) -> Option<&CardDef> {
        self.cards.get(id.0 as usize)
    }

    pub(crate) fn def(&self, id: CardId) -> &CardDef {
        &self.cards[id.0 as usize]
    }

    pub fn find(&self, name: &str) -> Option<CardId> {
        self.cards.iter().position(|c| c.name == name).map(|i| CardId(i as u32))
    }

    /// `Err(why)` if the card uses rules this engine doesn't implement.
    pub fn support(&self, id: CardId) -> Option<&Result<(), String>> {
        self.supported.get(id.0 as usize)
    }

    pub fn hash(&self) -> Hash128 {
        self.hash
    }
}

/// Keywords kernel procedures read (v0.5 §5.9, D1) that K3 implements.
pub(crate) const INTRINSIC: [&str; 4] = ["first-strike", "double-strike", "lifelink", "haste"];

/// K3: lands, creatures, artifacts, enchantments, instants and sorceries; spell, activated and
/// static abilities and keywords in the IR v2 K3 subset. A basic land's mana ability comes from its
/// subtype (305.6).
fn gate(c: &CardDef, keywords: &[(String, Vec<tcg_ir::Ability>)]) -> Result<(), String> {
    use tcg_ir::{Ability, CostPart, Mod, Rule};
    for t in &c.types {
        if matches!(t, CardType::Kindred | CardType::Planeswalker | CardType::Battle) {
            return Err(alloc::format!("card type {} (K5+)", t.name()));
        }
    }
    if c.has_type(CardType::Creature) && (c.power.is_none() || c.toughness.is_none()) {
        return Err("creature without printed power/toughness".into());
    }
    let spell_card = c.has_type(CardType::Instant) || c.has_type(CardType::Sorcery);
    let spells = c.abilities.iter().filter(|a| matches!(a, Ability::Spell(_))).count();
    if spell_card && spells != 1 {
        return Err("an instant or sorcery needs exactly one spell ability".into());
    }
    if !spell_card && spells > 0 {
        return Err("a permanent card with a spell ability".into());
    }
    let known = |k: &str| INTRINSIC.contains(&k) || keywords.iter().any(|(n, _)| n == k);
    let rules_ok = |rules: &[Rule]| -> Result<(), String> {
        for r in rules {
            if let Rule::Affect { mods, .. } = r {
                for m in mods {
                    if let Mod::AddAbility(a) = m
                        && !matches!(a.as_ref(), Ability::Keyword(k) if known(k))
                    {
                        return Err("granting abilities other than keywords (K4)".into());
                    }
                }
            }
        }
        Ok(())
    };
    for a in &c.abilities {
        match a {
            Ability::Activated { cost, program, .. } => {
                if crate::cast::is_mana_ability(program) && (cost.mana.is_some() || cost.parts != [CostPart::Tap]) {
                    return Err("mana abilities with costs other than {T} (K4+)".into());
                }
            }
            Ability::Keyword(k) if !known(k) => return Err(alloc::format!("keyword {k} (not implemented yet)")),
            Ability::Static { rules, .. } => rules_ok(rules)?,
            _ => {}
        }
    }
    Ok(())
}
