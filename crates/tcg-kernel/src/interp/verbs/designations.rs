//! Verbs (arch: engine.interp.verbs), designations and chance: the monarch, the city's blessing, day and night, keyword actions, coins and dice.

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_designations(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            Verb::GetCityBlessing(p) => (
                Cause::Effect,
                player(self, p)
                    .filter(|p| !self.state.blessed(*p))
                    .map(|player| Event::CityBlessing { player })
                    .into_iter()
                    .collect(),
                Capture::Moved,
            ),
            // 726.3: one monarch at a time (the event replaces the current one).
            Verb::BecomeMonarch(p) => (
                Cause::Effect,
                player(self, p).map(|player| Event::BecameMonarch { player }).into_iter().collect(),
                Capture::Moved,
            ),
            // 732.1: it becomes day or night (702.145b, 702.145e: the bound permanents transform with it).
            Verb::BecomeDayNight(night) => (
                Cause::Effect,
                self.day_night_events(if *night { crate::state::DayNight::Night } else { crate::state::DayNight::Day }),
                Capture::Moved,
            ),
            Verb::KeywordAction(p, action, o, w) => {
                let object = o.as_ref().and_then(|o| ev(self, o).objects().first().copied());
                let with = w.as_ref().and_then(|w| ev(self, w).objects().first().copied());
                (
                    Cause::Effect,
                    player(self, p)
                        .map(|player| {
                            alloc::vec![Event::KeywordAction { player, action: action.clone(), object, with }]
                        })
                        .unwrap_or_default(),
                    Capture::Moved,
                )
            }
            Verb::Designate(x, name, value) => {
                let value = value.as_ref().map(|v| ev(self, v).int());
                (
                    Cause::Effect,
                    live(self, x)
                        .into_iter()
                        .filter(|&o| on(self, o, Zone::Battlefield) || on(self, o, Zone::Command))
                        .map(|object| Event::Designate { object, name: name.clone(), value })
                        .collect(),
                    Capture::Moved,
                )
            }
            // 705
            Verb::RollDie(who, sides) => {
                let n = ev(self, sides).int().clamp(0, 1000) as u32;
                (
                    Cause::Effect,
                    player(self, who)
                        .filter(|_| n > 0)
                        .map(|p| Event::DieRoll { player: p, sides: n, result: None })
                        .into_iter()
                        .collect(),
                    Capture::Roll,
                )
            }
            Verb::FlipCoin(who) => (
                Cause::Effect,
                player(self, who).map(|p| Event::CoinFlip { player: p, won: None }).into_iter().collect(),
                Capture::Flip,
            ),
            _ => unreachable!("not a verb of designations"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
