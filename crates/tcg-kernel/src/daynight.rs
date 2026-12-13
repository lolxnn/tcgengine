//! Day and night (732), and the daybound and nightbound keywords that change it (702.145).

use alloc::vec::Vec;

use crate::events::Event;
use crate::game::Game;
use crate::ids::ObjectId;
use crate::state::{DayNight, Zone};
use crate::value::Value;

impl Game {
    /// 732.1: the events by which it becomes `to`: none if it already is. 702.145b, 702.145e: "as it
    /// becomes night (day)", the daybound permanents front face up (the nightbound ones back face up)
    /// transform with it, in the same batch.
    pub(crate) fn day_night_events(&self, to: DayNight) -> Vec<Event> {
        let from = self.state.day_night();
        if from == Some(to) {
            return Vec::new();
        }
        let mut out = alloc::vec![Event::DayNight { to, from }];
        out.extend(self.day_night_bound(to).into_iter().map(|object| Event::Transform { object }));
        out
    }

    /// 702.145c, 702.145f: the permanents that transform when it is `now`: front face up with daybound at
    /// night, back face up with nightbound at day. Only a permanent represented by a double-faced card
    /// (701.27c), and not face down (712.12a: it has no abilities then anyway).
    fn day_night_bound(&self, now: DayNight) -> Vec<ObjectId> {
        let (keyword, transformed) = match now {
            DayNight::Night => ("daybound", false),
            DayNight::Day => ("nightbound", true),
        };
        self.state
            .battlefield()
            .iter()
            .copied()
            .filter(|&o| {
                self.state
                    .object(o)
                    .is_some_and(|x| x.transformed == transformed && !x.face_down && self.db.back_of(x.card).is_some())
                    && self.chars(o).is_some_and(|c| c.has(keyword))
            })
            .collect()
    }

    /// 702.145c-d, 702.145f-g: what happens immediately (not a state-based action) after a batch: with
    /// neither day nor night, a daybound permanent makes it day, else a nightbound one makes it night;
    /// at night a daybound permanent front face up transforms, at day a nightbound one back face up.
    pub(crate) fn day_night_now(&self) -> Vec<Event> {
        // Only in a game with a card that has or gives either keyword (the card pool may have one
        // while this game doesn't: the profile found every batch scanning the battlefield).
        if !self.day_night_game {
            return Vec::new();
        }
        match self.state.day_night() {
            None => {
                let any = |k: &str| self.state.battlefield().iter().any(|&o| self.chars(o).is_some_and(|c| c.has(k)));
                if any("daybound") {
                    self.day_night_events(DayNight::Day)
                } else if any("nightbound") {
                    self.day_night_events(DayNight::Night)
                } else {
                    Vec::new()
                }
            }
            Some(now) => self.day_night_bound(now).into_iter().map(|object| Event::Transform { object }).collect(),
        }
    }

    /// 702.145b, 702.145e: "this permanent can't transform except due to its daybound (nightbound)
    /// ability": a transform by any other effect leaves it as it is.
    pub(crate) fn transform_barred(&self, o: ObjectId) -> bool {
        self.state.object(o).is_some_and(|x| x.zone == Zone::Battlefield)
            && self.chars(o).is_some_and(|c| c.has("daybound") || c.has("nightbound"))
    }

    /// 702.145b: a permanent represented by a double-faced card whose front face has daybound enters
    /// transformed if it is night.
    pub(crate) fn enters_at_night(&self, o: ObjectId) -> bool {
        self.state.day_night() == Some(DayNight::Night)
            && self.state.object(o).is_some_and(|x| {
                !x.face_down
                    && !x.transformed
                    && self.db.back_of(x.card).is_some()
                    && self
                        .db
                        .def(x.card)
                        .abilities
                        .iter()
                        .any(|a| matches!(a, tcg_ir::Ability::Keyword(k, _) if k == "daybound"))
            })
            && !self.state.enters_transformed(o)
    }

    /// 732.2, 502.2: as the second part of the untap step, the change the previous turn calls for: day
    /// becomes night if that turn's active player cast no spells during it, night becomes day if they
    /// cast two or more (732.2a-b); with neither, no check (732.2c). The previous turn is the one
    /// between the last two turn beginnings, its active player whoever began it (an extra turn
    /// included): never "the opponent", whatever the number of players. Recorded bound: the shared team
    /// turns option (502.2a, 805) isn't a setup option of this engine.
    pub(crate) fn day_night_check(&self) -> Option<DayNight> {
        let now = self.state.day_night()?;
        let log = self.state.log();
        let began = |before: usize| {
            log[..before].iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. }) && !e.undone)
        };
        let this = began(log.len())?;
        let prev = began(this)?;
        let Event::TurnBegan { player, .. } = log[prev].env.event else { return None };
        let mut pat = tcg_ir::EventPattern::new(tcg_ir::EventKind::Cast);
        pat.player = Some(tcg_ir::Bind(0));
        let ctx = crate::interp::Ctx { this: crate::triggers::NO_SOURCE, you: player, it: None };
        let casts = self
            .turn_matches(&pat, ctx, &[Value::None], prev + 1, this)
            .iter()
            .filter(|(e, _)| e.first() == Some(&Value::Player(player)))
            .count();
        match now {
            DayNight::Day if casts == 0 => Some(DayNight::Night),
            DayNight::Night if casts >= 2 => Some(DayNight::Day),
            _ => None,
        }
    }
}
