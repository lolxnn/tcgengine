//! Starting the game (103): the first player, opening hands, mulligans (103.5), and cards revealed
//! from the opening hand (103.6).

use super::*;

impl Game {
    pub(super) fn hand(&self, p: PlayerId) -> Vec<ObjectId> {
        self.state.player(p).hand.clone()
    }

    pub(super) fn opponents(&self, p: PlayerId) -> Vec<PlayerId> {
        self.state.turn_order_from(p).into_iter().filter(|&q| q != p).collect()
    }

    /// 103.1–103.5
    pub(super) fn step_start(&mut self, stage: u8) -> Next {
        let n = self.state.players();
        match stage {
            // 103.1: a random player chooses who takes the first turn.
            0 => Next::Call(
                Frame::Start { stage: 1 },
                propose(Cause::Procedure, vec![Event::ChooserDetermined { player: PlayerId(n) }]),
            ),
            1 => {
                let chooser = self.state.chooser().unwrap_or(PlayerId(0));
                let among = (0..n).map(PlayerId).collect();
                Next::Ask(
                    Frame::Start { stage: 2 },
                    chooser,
                    DecisionKind::ChoosePlayer { reason: Reason::StartingPlayer, among },
                )
            }
            // A scenario: no shuffle, no opening hands, no mulligans (Options::scenario).
            2 if self.setup().options.scenario => Next::Pop,
            // 103.3: shuffle every library.
            2 => Next::Call(
                Frame::Start { stage: 3 },
                propose(Cause::Procedure, (0..n).map(|p| Event::Shuffle { player: PlayerId(p) }).collect()),
            ),
            // 103.5: opening hands, drawn simultaneously.
            3 => {
                let first = self.state.starting_player().unwrap_or(PlayerId(0));
                let mut draws = Vec::new();
                for p in self.state.turn_order_from(first) {
                    draws.extend((0..HAND_SIZE).map(|_| Event::Draw { player: p, card: None }));
                }
                Next::Call(Frame::Start { stage: 4 }, propose(Cause::Procedure, draws))
            }
            4 => {
                let first = self.state.starting_player().unwrap_or(PlayerId(0));
                let open = self.state.turn_order_from(first);
                Next::Call(
                    Frame::Start { stage: 5 },
                    Frame::Mulligan(Mulligan { open, next: 0, taking: Vec::new(), bottom: Vec::new(), stage: 0 }),
                )
            }
            // 103.6: once the mulligans are done, actions from opening hands.
            5 => {
                Next::Call(Frame::Start { stage: 6 }, Frame::OpeningHand { asked: Vec::new(), asking: None, run: None })
            }
            _ => Next::Pop,
        }
    }

    /// 103.6, 103.6b: offer each card with an opening-hand ability once, the starting player's
    /// first, then each other player's in turn order; a revealed card's program runs.
    pub(super) fn step_opening_hand(&mut self, asked: Vec<ObjectId>, run: Option<(ObjectId, u16, PlayerId)>) -> Next {
        if let Some((card, ability, you)) = run {
            let Some(c) = self.state.object(card).map(|o| o.card) else {
                return Next::Keep(Frame::OpeningHand { asked, asking: None, run: None });
            };
            let key = crate::interp::ProgKey { card: c, ability };
            let binds = crate::interp::program_of(self, key).binds.len();
            let pf = crate::interp::ProgFrame::new(
                key,
                crate::interp::Ctx { this: card, you, it: None },
                vec![crate::value::Value::None; binds],
            );
            return Next::Call(Frame::OpeningHand { asked, asking: None, run: None }, Frame::Program(Box::new(pf)));
        }
        let first = self.state.starting_player().unwrap_or(PlayerId(0));
        for p in self.state.turn_order_from(first) {
            for card in self.hand(p) {
                if asked.contains(&card) {
                    continue;
                }
                let Some(o) = self.state.object(card) else { continue };
                let found =
                    self.db.def(o.card).abilities.iter().position(|a| matches!(a, tcg_ir::Ability::OpeningHand(_)));
                if let Some(i) = found {
                    let asking = Some((card, i as u16, p));
                    return Next::Ask(
                        Frame::OpeningHand { asked, asking, run: None },
                        p,
                        DecisionKind::YesNo { reason: Reason::OpeningHand(card) },
                    );
                }
            }
        }
        Next::Pop
    }

    /// 103.5, 103.5c: the mulligans that count toward the cards put on the bottom and toward the
    /// limit: all of them, but the first in a multiplayer game (more than two players, 102.1).
    /// (103.5c also frees it in any Brawl game: Brawl isn't a variant here yet, arch: variants.commander.)
    fn counted_mulligans(&self, p: PlayerId) -> u32 {
        let free = u32::from(self.state.players() > 2);
        self.state.player(p).mulligans.saturating_sub(free)
    }

    /// 103.5: declarations in turn order; all mulligans at the same time; then the bottom cards.
    pub(super) fn step_mulligan(&mut self, mut m: Mulligan) -> Next {
        match m.stage {
            0 => {
                // A player may mulligan until their opening hand would be zero cards (103.5c: the
                // first one, in a multiplayer game, isn't counted).
                while m.next < m.open.len() && self.counted_mulligans(m.open[m.next]) >= HAND_SIZE {
                    m.next += 1;
                }
                if m.next < m.open.len() {
                    let p = m.open[m.next];
                    return Next::Ask(Frame::Mulligan(m), p, DecisionKind::YesNo { reason: Reason::Mulligan });
                }
                if m.taking.is_empty() {
                    return Next::Pop;
                }
                // Shuffle hands into libraries (one batch), then shuffle.
                let mut moves = Vec::new();
                for &p in &m.taking {
                    for card in self.hand(p) {
                        moves.push(move_to(card, Zone::Library, Position::Top));
                    }
                }
                m.stage = 1;
                Next::Call(Frame::Mulligan(m), propose(Cause::Mulligan, moves))
            }
            1 => {
                let mut events: Vec<Event> = m.taking.iter().map(|&p| Event::Shuffle { player: p }).collect();
                for &p in &m.taking {
                    let count = self.state.player(p).mulligans + 1;
                    events.push(Event::Mulligan { player: p, count });
                }
                m.stage = 2;
                Next::Call(Frame::Mulligan(m), propose(Cause::Mulligan, events))
            }
            2 => {
                let mut draws = Vec::new();
                for &p in &m.taking {
                    draws.extend((0..HAND_SIZE).map(|_| Event::Draw { player: p, card: None }));
                }
                // 101.4: the bottom choices are made in APNAP order.
                let first = self.state.starting_player().unwrap_or(PlayerId(0));
                m.bottom = self
                    .state
                    .turn_order_from(first)
                    .into_iter()
                    .filter(|p| m.taking.contains(p))
                    .map(|p| (p, self.counted_mulligans(p)))
                    .collect();
                m.stage = 3;
                Next::Call(Frame::Mulligan(m), propose(Cause::Mulligan, draws))
            }
            _ => {
                m.bottom.retain(|&(_, left)| left > 0);
                if let Some(&(p, left)) = m.bottom.first() {
                    let from = self.hand(p);
                    if !from.is_empty() {
                        let kind = DecisionKind::ChooseObject {
                            reason: Reason::MulliganBottom,
                            from,
                            remaining: left,
                            can_stop: false,
                        };
                        return Next::Ask(Frame::Mulligan(m), p, kind);
                    }
                    m.bottom.remove(0);
                    return Next::Keep(Frame::Mulligan(m));
                }
                // Next round: those who took a mulligan declare again.
                let open = m.open.iter().copied().filter(|p| m.taking.contains(p)).collect();
                Next::Keep(Frame::Mulligan(Mulligan {
                    open,
                    next: 0,
                    taking: Vec::new(),
                    bottom: Vec::new(),
                    stage: 0,
                }))
            }
        }
    }
}
