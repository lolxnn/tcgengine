//! Characteristics (P5, v0.5 §5.4). Rules code reads an object's characteristics only through
//! [`chars`]. In K1 no continuous effects exist, so the layer loop has nothing to apply and the
//! result is the copiable values plus the object's controller; K3 puts the layer loop here.

use alloc::string::String;
use alloc::vec::Vec;

use tcg_ir::{CardType, Supertype};

use crate::db::{CardDb, CardId};
use crate::ids::{ObjectId, PlayerId};
use crate::state::State;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Chars {
    pub card: CardId,
    pub name: String,
    pub supertypes: Vec<Supertype>,
    pub types: Vec<CardType>,
    pub subtypes: Vec<String>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub mana_value: u32,
    pub controller: PlayerId,
}

impl Chars {
    pub fn is(&self, t: CardType) -> bool {
        self.types.contains(&t)
    }
}

pub(crate) fn chars(state: &State, db: &CardDb, id: ObjectId) -> Option<Chars> {
    let o = state.object(id)?;
    let d = db.def(o.card);
    Some(Chars {
        card: o.card,
        name: d.name.clone(),
        supertypes: d.supertypes.clone(),
        types: d.types.clone(),
        subtypes: d.subtypes.clone(),
        power: d.power,
        toughness: d.toughness,
        mana_value: d.mana_cost.map_or(0, |c| c.mana_value()),
        controller: o.controller,
    })
}

/// Creatures on the battlefield, in battlefield order.
pub(crate) fn creatures(state: &State, db: &CardDb) -> Vec<(ObjectId, Chars)> {
    state
        .battlefield()
        .iter()
        .filter_map(|&id| chars(state, db, id).filter(|c| c.is(CardType::Creature)).map(|c| (id, c)))
        .collect()
}
