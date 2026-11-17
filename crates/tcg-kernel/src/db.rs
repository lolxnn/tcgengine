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
    hash: Hash128,
}

impl CardDb {
    pub fn new(mut cards: Vec<CardDef>) -> Result<CardDb, DbError> {
        if u32::try_from(cards.len()).is_err() {
            return Err(DbError::TooManyCards);
        }
        for c in &mut cards {
            c.normalize();
        }
        let supported = cards.iter().map(gate).collect();
        let mut h = SipHasher128::default();
        cards.canon(&mut h);
        Ok(CardDb { hash: h.finish(), cards, supported })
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

/// K1: a card is playable if it has no abilities and is a land or a creature (a basic land's
/// mana ability comes from its subtype, 305.6, and needs no ability in the definition).
fn gate(c: &CardDef) -> Result<(), String> {
    if !c.abilities.is_empty() {
        return Err("abilities (K2+)".into());
    }
    if c.types.iter().any(|t| !matches!(t, CardType::Land | CardType::Creature | CardType::Artifact)) {
        return Err("card types other than land, creature, artifact creature (K2+)".into());
    }
    if c.has_type(CardType::Artifact) && !c.has_type(CardType::Creature) {
        return Err("noncreature artifacts (K2+)".into());
    }
    if c.has_type(CardType::Creature) && (c.power.is_none() || c.toughness.is_none()) {
        return Err("creature without printed power/toughness".into());
    }
    Ok(())
}
