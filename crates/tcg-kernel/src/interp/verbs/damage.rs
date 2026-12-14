//! Verbs (arch: engine.interp.verbs), damage and life (120, 119, 104).

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_damage(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            // 104.2b, 104.1: the player wins and the game ends, also when an opponent can't lose (the
            // others don't "lose" by the effect, so nothing that replaces or forbids losing applies); a
            // player who can't win the game doesn't (audit S7: "can't win" was computed but never read).
            Verb::WinGame(p) => {
                let e = player(self, p)
                    .filter(|w| !self.cant_win(*w) && self.state.player(*w).lost.is_none())
                    .map(|w| Event::GameOver { outcome: crate::protocol::Outcome::Win(w) })
                    .into_iter()
                    .collect();
                (Cause::Effect, e, Capture::Moved)
            }
            // 104.3e: the player loses (several at once through `together`, one batch: 104.4a);
            // 101.2: not a player who can't lose. Leaving follows the batch (800.4a).
            Verb::LoseGame(p) => {
                let e = player(self, p)
                    .filter(|q| !self.cant_lose(*q) && self.state.player(*q).lost.is_none())
                    .map(|q| Event::LoseGame { player: q, reason: crate::LossReason::Effect })
                    .into_iter()
                    .collect();
                (Cause::Effect, e, Capture::Moved)
            }
            Verb::Damage { source, amount, to, unpreventable } => {
                let amount = ev(self, amount).int().max(0) as u32;
                let src = ev(self, source).objects().first().copied();
                let to = match ev(self, to) {
                    // 120.1a: only to a creature, planeswalker or battle (on the battlefield).
                    Value::Object(o)
                        if on(self, o, Zone::Battlefield)
                            && self.chars(o).is_some_and(|c| {
                                use tcg_ir::CardType::{Battle, Creature, Planeswalker};
                                c.is(Creature) || c.is(Planeswalker) || c.is(Battle)
                            }) =>
                    {
                        Some(DamageTarget::Object(o))
                    }
                    Value::Player(p) if self.state.player(p).lost.is_none() => Some(DamageTarget::Player(p)),
                    _ => None,
                };
                let e = match (src, to, amount) {
                    (Some(source), Some(to), 1..) => vec![Event::Damage {
                        source,
                        to,
                        amount,
                        combat: false,
                        // 608.2h: a source that left is read as it last existed (audit S6).
                        deathtouch: self.chars_or_lki(source).is_some_and(|c| c.has("deathtouch")),
                        wither: self.chars_or_lki(source).is_some_and(|c| c.has("wither")),
                        infect: self.chars_or_lki(source).is_some_and(|c| c.has("infect")),
                        unpreventable: *unpreventable,
                    }],
                    _ => Vec::new(), // 120.8: 0 damage isn't dealt
                };
                (Cause::Effect, e, Capture::Damage)
            }
            Verb::GainLife { who, n } => {
                let n = ev(self, n).int().max(0) as u32;
                (
                    Cause::Effect,
                    ev(self, who)
                        .players()
                        .into_iter()
                        .filter(|_| n > 0)
                        .map(|p| Event::LifeGain { player: p, amount: n })
                        .collect(),
                    Capture::Life,
                )
            }
            Verb::LoseLife { who, n } => {
                let n = ev(self, n).int().max(0) as u32;
                (
                    Cause::Effect,
                    ev(self, who)
                        .players()
                        .into_iter()
                        .filter(|_| n > 0)
                        .map(|p| Event::LifeLoss { player: p, amount: n })
                        .collect(),
                    Capture::Life,
                )
            }
            // 701.19a
            Verb::RemoveDamage(x) => (
                Cause::Effect,
                live(self, x).into_iter().map(|object| Event::DamageRemoved { object }).collect(),
                Capture::Moved,
            ),
            _ => unreachable!("not a verb of damage"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
