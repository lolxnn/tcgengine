//! Per-audience redacted projections of the state (§8, P8).

use alloc::vec::Vec;
use tcg_ir::{CardId, ManaType};

use crate::db::CardDb;
use crate::event::{Audience, LossReason, Step};
use crate::ids::{ObjectId, PlayerId};
use crate::protocol::Pending;
use crate::state::State;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ObjView {
    /// An object whose identity this audience doesn't know.
    Hidden,
    Known(KnownObj),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownObj {
    pub id: ObjectId,
    pub card: CardId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub tapped: bool,
    pub damage: u32,
    pub power: i32,
    pub toughness: i32,
    /// A triggered ability on the stack (`card` is its source's card).
    pub ability: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerView {
    pub id: PlayerId,
    pub life: i32,
    pub library: u32,
    pub hand: Vec<ObjView>,
    pub graveyard: Vec<ObjView>,
    pub pool: Vec<ManaType>,
    pub lost: Option<LossReason>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub audience: Audience,
    pub turn: u32,
    pub active: PlayerId,
    pub step: Step,
    pub players: Vec<PlayerView>,
    pub battlefield: Vec<ObjView>,
    pub stack: Vec<ObjView>,
    pub exile: Vec<ObjView>,
    /// Who must decide next (the decision's details are only shown to that player).
    pub deciding: Option<PlayerId>,
}

fn obj(st: &State, a: Audience, id: ObjectId) -> ObjView {
    let Some(o) = st.get(id) else { return ObjView::Hidden };
    let known = match a {
        Audience::Omniscient => true,
        Audience::Player(p) => o.known_to.contains(p),
        Audience::Spectator => o.known_to == crate::ids::PlayerSet::ALL,
    };
    if !known {
        return ObjView::Hidden;
    }
    let c = st.chars(id).copied().unwrap_or_default();
    ObjView::Known(KnownObj {
        id,
        card: o.def,
        owner: o.owner,
        controller: o.controller,
        tapped: st.is_tapped(id),
        damage: o.damage,
        power: c.power,
        toughness: c.toughness,
        ability: st.is_ability(id),
    })
}

pub(crate) fn build(st: &State, _db: &CardDb, a: Audience, pending: Option<&Pending>) -> View {
    let players = st
        .players()
        .map(|p| {
            let ps = st.player(p);
            PlayerView {
                id: p,
                life: ps.s.life,
                library: ps.library.len() as u32,
                hand: ps.hand.iter().map(|&c| obj(st, a, c)).collect(),
                graveyard: ps.graveyard.iter().map(|&c| obj(st, a, c)).collect(),
                pool: ps.pool.iter().map(|u| u.kind).collect(),
                lost: ps.s.lost,
            }
        })
        .collect();
    View {
        audience: a,
        turn: st.turn().number,
        active: st.turn().active,
        step: st.turn().step,
        players,
        battlefield: st.battlefield().iter().map(|&o| obj(st, a, o)).collect(),
        stack: st.stack().iter().map(|&o| obj(st, a, o)).collect(),
        exile: st.exile().iter().map(|&o| obj(st, a, o)).collect(),
        deciding: pending.map(|p| p.player),
    }
}
