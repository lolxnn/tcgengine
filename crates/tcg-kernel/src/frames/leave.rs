//! Leaving the game (800.4): unlike a two-player game, a multiplayer game goes on after a player
//! leaves it (104.5: a player who loses leaves the game).

use super::*;
use crate::state::NO_INSTANCE;

impl Game {
    /// Players who lost the game and whose departure (800.4a) hasn't been carried out yet.
    pub(crate) fn departing(&self) -> Vec<PlayerId> {
        (0..self.state.players())
            .map(PlayerId)
            .filter(|&p| {
                let pl = self.state.player(p);
                pl.lost.is_some() && !pl.left
            })
            .collect()
    }

    /// 800.4a: as soon as players leave the game (not a state-based action), every object they
    /// own leaves the game; effects giving them control of objects end (the projection never
    /// gives control to a player who left, 800.4b); spell copies and abilities they control on
    /// the stack cease to exist; then whatever they still control is exiled. Priority passes on
    /// by itself: the priority frame skips a player who left (800.4j).
    ///
    /// Recorded bound: the exile is applied as a procedure, not proposed to replacement effects.
    pub(crate) fn leave_game(&mut self, players: &[PlayerId]) {
        if players.is_empty() || self.state.outcome().is_some() {
            return;
        }
        let gone = |g: &Game, o: ObjectId| {
            g.state.object(o).is_some_and(|x| {
                players.contains(&x.owner)
                    || (x.zone == Zone::Stack
                        && (x.instance == NO_INSTANCE || x.token)
                        && players.contains(&x.controller))
            })
        };
        let mut all: Vec<ObjectId> = Vec::new();
        for pl in 0..self.state.players() {
            let p = self.state.player(PlayerId(pl));
            all.extend(p.library.iter().chain(&p.hand).chain(&p.graveyard).copied());
        }
        all.extend(self.state.battlefield().iter().copied());
        all.extend(self.state.phased().iter().copied());
        all.extend(self.state.stack().iter().copied());
        all.extend(self.state.exile().iter().copied());
        all.extend(self.state.command().iter().copied());
        let mut events: Vec<(Cause, Event, Option<crate::ids::EventId>)> =
            players.iter().map(|&player| (Cause::Procedure, Event::PlayerLeft { player }, None)).collect();
        events.extend(
            all.into_iter()
                .filter(|&o| gone(self, o))
                .map(|object| (Cause::Procedure, Event::LeftGame { object, card: None, from: Zone::Library }, None)),
        );
        // 726.4: as the monarch leaves, the active player becomes the monarch, else the next
        // player in turn order still in the game (none: no monarch, PlayerLeft clears it).
        if let Some(m) = self.state.monarch()
            && players.contains(&m)
            && let Some(next) = self
                .state
                .turn_order_from(self.state.active())
                .into_iter()
                .find(|q| !players.contains(q) && !self.state.player(*q).left)
        {
            events.push((Cause::Procedure, Event::BecameMonarch { player: next }, None));
        }
        self.apply_events(events);
        if self.state.outcome().is_some() {
            return;
        }
        // Then: objects they still control (owned by players still in the game) are exiled.
        let controlled: Vec<ObjectId> = self
            .state
            .battlefield()
            .iter()
            .chain(self.state.stack())
            .copied()
            .filter(|&o| self.chars(o).is_some_and(|c| players.contains(&c.controller)))
            .collect();
        if !controlled.is_empty() {
            let exile =
                controlled.into_iter().map(|o| (Cause::Procedure, move_to(o, Zone::Exile, Position::Top), None));
            self.apply_events(exile.collect());
        }
    }

    /// 800.4m: when the turn of a player who left would have begun, their effects lasting until
    /// that turn (or a point in it) end.
    pub(crate) fn turn_would_have_begun(&mut self, player: PlayerId) {
        use tcg_ir::Duration;
        let ending: Vec<(Cause, Event, Option<crate::ids::EventId>)> = self
            .state
            .effects()
            .to_vec()
            .into_iter()
            .filter(|e| match &e.duration {
                Duration::UntilYourNextTurn | Duration::ThroughYourNextTurn | Duration::UntilYourNextEndStep => {
                    e.ctx.you == player
                }
                Duration::DuringNextTurnOf(p) | Duration::ThroughNextUntapOf(p) => {
                    self.eval(e.ctx, &e.env, p).players().contains(&player)
                }
                _ => false,
            })
            .map(|e| (Cause::Procedure, Event::EndEffect { id: e.id }, None))
            .collect();
        self.apply_events(ending);
    }
}
