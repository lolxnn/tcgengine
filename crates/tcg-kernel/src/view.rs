//! Per-audience views (P8, arch: engine.api.views): what an audience may know, and nothing more.

use alloc::vec::Vec;

use crate::db::CardId;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::protocol::{Audience, Outcome};
use crate::state::Step;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ObjectView {
    pub id: ObjectId,
    /// The card's identity across zones (the object changes, 400.7; the card doesn't): for a
    /// host that animates a card moving. Abilities on the stack have none (0).
    pub key: u32,
    /// `None` when the audience doesn't know which card it is.
    pub card: Option<CardId>,
    pub controller: PlayerId,
    pub tapped: bool,
    pub damage: u32,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    /// 122.1: counters by kind.
    pub counters: Vec<(alloc::string::String, u32)>,
    /// What this Aura or Equipment is attached to.
    pub attached: Option<ObjectId>,
    /// 303.4: the player this Aura enchants.
    pub attached_player: Option<PlayerId>,
    /// 111.1
    pub token: bool,
    /// An ability on the stack (not a card or a copy of one).
    pub ability: bool,
    /// 508.1k: an attacking creature.
    pub attacking: bool,
    /// 508.1b: the player it attacks (or whose planeswalker it attacks), and that planeswalker.
    pub attacks: Option<PlayerId>,
    pub attacks_planeswalker: Option<ObjectId>,
    /// The attackers this creature blocks (509.1).
    pub blocking: Vec<ObjectId>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PlayerView {
    pub life: i64,
    pub library: u32,
    /// 401.5: the top card of the library, while an effect lets the audience see it.
    pub top: Option<ObjectView>,
    /// 702.131c: the player has the city's blessing.
    pub blessed: bool,
    /// The hand, with cards the audience doesn't know as `card: None`.
    pub hand: Vec<ObjectView>,
    pub graveyard: Vec<ObjectView>,
    pub lost: bool,
    /// 122.1: counters on the player (poison).
    pub counters: Vec<(alloc::string::String, u32)>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct View {
    pub turn: u32,
    pub active: PlayerId,
    pub step: Option<Step>,
    pub players: Vec<PlayerView>,
    pub battlefield: Vec<ObjectView>,
    /// The stack, bottom first.
    pub stack: Vec<ObjectView>,
    pub exile: Vec<ObjectView>,
    /// 114: emblems.
    pub command: Vec<ObjectView>,
    pub outcome: Option<Outcome>,
    /// 732.1: day or night (`None`: neither); public.
    pub day_night: Option<crate::state::DayNight>,
}

impl Game {
    pub fn view(&self, a: Audience) -> View {
        let viewer = self.viewer(a);
        let combat = self.state.combat();
        // 508.1 / 509.1: a declaration in progress is public too.
        type Decl = (Vec<(ObjectId, PlayerId)>, Vec<(ObjectId, ObjectId)>, Vec<(ObjectId, ObjectId)>);
        let (decl_attackers, decl_at, decl_blocks): Decl = match self.frames.last() {
            Some(
                crate::frames::Frame::Attackers { declared, at }
                | crate::frames::Frame::AttackOptions { declared, at, .. },
            ) => (declared.clone(), at.clone(), Vec::new()),
            Some(crate::frames::Frame::Blockers { declared, .. }) => (Vec::new(), Vec::new(), declared.clone()),
            _ => (Vec::new(), Vec::new(), Vec::new()),
        };
        // 508.1b: whom each attacker attacks, declared or in combat.
        let attacks = |id: ObjectId| -> (Option<PlayerId>, Option<ObjectId>) {
            let p = combat
                .and_then(|c| c.attackers.iter().find(|a| a.0 == id).map(|a| a.1))
                .or_else(|| decl_attackers.iter().find(|a| a.0 == id).map(|a| a.1));
            let pw = combat
                .and_then(|c| c.at_planeswalker.iter().find(|a| a.0 == id).map(|a| a.1))
                .or_else(|| decl_at.iter().find(|a| a.0 == id).map(|a| a.1));
            (p, pw)
        };
        let object = |id: ObjectId| {
            let o = self.state.object(id).expect("listed object");
            let known = viewer.is_none_or(|v| o.known_to.0 & v.0 != 0 || (o.zone.is_public() && !o.face_down));
            let c = self.chars(id);
            // 708.2a: a face-down spell's or permanent's characteristics (a 2/2) and its counters
            // are public; only which card it is isn't.
            let shown = known || (o.face_down && o.zone.is_public());
            ObjectView {
                id,
                key: o.instance,
                card: known.then_some(o.card),
                // P5: the projected controller (613.1b).
                controller: c.as_ref().map_or(o.controller, |c| c.controller),
                tapped: o.tapped,
                damage: o.damage,
                power: if shown { c.as_ref().and_then(|c| c.power) } else { None },
                toughness: if shown { c.as_ref().and_then(|c| c.toughness) } else { None },
                counters: if shown { o.counters.clone() } else { Vec::new() },
                attached: o.attached,
                attached_player: o.attached_player,
                token: o.token,
                ability: o.instance == crate::state::NO_INSTANCE,
                attacking: attacks(id).0.is_some(),
                attacks: attacks(id).0,
                attacks_planeswalker: attacks(id).1,
                blocking: combat
                    .map_or(&[][..], |c| &c.blocks[..])
                    .iter()
                    .chain(&decl_blocks)
                    .filter(|b| b.0 == id)
                    .map(|b| b.1)
                    .collect(),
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
                        top: pl
                            .library
                            .last()
                            .filter(|_| {
                                self.legal_mods(crate::chars::Subject::Player(PlayerId(p))).iter().any(|(m, _)| {
                                    use tcg_ir::Mod;
                                    matches!(m, Mod::PlayFromTop(_) | Mod::RevealTop | Mod::LookAtTop)
                                })
                            })
                            .map(|&id| object(id))
                            .filter(|o| o.card.is_some()),
                        blessed: self.state.blessed(PlayerId(p)),
                        hand: pl.hand.iter().map(|&id| object(id)).collect(),
                        graveyard: pl.graveyard.iter().map(|&id| object(id)).collect(),
                        lost: pl.lost.is_some(),
                        counters: pl.counters.clone(),
                    }
                })
                .collect(),
            battlefield: self.state.battlefield().iter().map(|&id| object(id)).collect(),
            stack: self.state.stack().iter().map(|&id| object(id)).collect(),
            exile: self.state.exile().iter().map(|&id| object(id)).collect(),
            command: self.state.command().iter().map(|&id| object(id)).collect(),
            outcome: self.state.outcome(),
            day_night: self.state.day_night(),
        }
    }
}
