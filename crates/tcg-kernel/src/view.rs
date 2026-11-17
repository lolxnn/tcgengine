//! Per-audience views (P8, v0.5 §6): what an audience may know, and nothing more.

use alloc::vec::Vec;

use crate::db::CardId;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::protocol::{Audience, Outcome};
use crate::state::Step;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ObjectView {
    pub id: ObjectId,
    /// `None` when the audience doesn't know which card it is.
    pub card: Option<CardId>,
    pub controller: PlayerId,
    pub tapped: bool,
    pub damage: u32,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlayerView {
    pub life: i64,
    pub library: u32,
    /// The hand, with cards the audience doesn't know as `card: None`.
    pub hand: Vec<ObjectView>,
    pub graveyard: Vec<ObjectView>,
    pub lost: bool,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct View {
    pub turn: u32,
    pub active: PlayerId,
    pub step: Option<Step>,
    pub players: Vec<PlayerView>,
    pub battlefield: Vec<ObjectView>,
    pub outcome: Option<Outcome>,
}

impl Game {
    pub fn view(&self, a: Audience) -> View {
        let viewer = self.viewer(a);
        let object = |id: ObjectId| {
            let o = self.state.object(id).expect("listed object");
            let known = viewer.is_none_or(|v| o.known_to.0 & v.0 != 0 || o.zone.is_public());
            let c = self.chars(id);
            ObjectView {
                id,
                card: known.then_some(o.card),
                // P5: the projected controller (613.1b).
                controller: c.as_ref().map_or(o.controller, |c| c.controller),
                tapped: o.tapped,
                damage: o.damage,
                power: if known { c.as_ref().and_then(|c| c.power) } else { None },
                toughness: if known { c.as_ref().and_then(|c| c.toughness) } else { None },
            }
        };
        View {
            turn: self.state.turn_number(),
            active: self.state.active(),
            step: self.state.step(),
            players: (0..self.state.players())
                .map(|p| {
                    let pl = self.state.player(PlayerId(p));
                    PlayerView {
                        life: pl.life,
                        library: pl.library.len() as u32,
                        hand: pl.hand.iter().map(|&id| object(id)).collect(),
                        graveyard: pl.graveyard.iter().map(|&id| object(id)).collect(),
                        lost: pl.lost.is_some(),
                    }
                })
                .collect(),
            battlefield: self.state.battlefield().iter().map(|&id| object(id)).collect(),
            outcome: self.state.outcome(),
        }
    }
}
