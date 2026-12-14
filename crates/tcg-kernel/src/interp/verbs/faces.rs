//! Verbs (arch: engine.interp.verbs), faces and status: transforming, turning face up or down, phasing, tapping, preparing, doors.

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_faces(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            // 701.3
            // 406.3, 708: the players who know the card now keep knowing it face down.
            // 701.27
            Verb::Transform(x) => {
                // 701.27g: an ability of the permanent transforms it only if it hasn't transformed
                // since the ability was put on the stack; a delayed trigger, since it was created. A
                // transform after that point has a timestamp at least `since`. (Before, delayed and
                // reflexive triggers were exempted: Aang, at the Crossroads flipped back when two
                // creatures left in one turn.)
                let since = f
                    .stack
                    .and_then(|s| self.state.object(s).map(|o| (s, o)))
                    .filter(|(_, o)| o.instance == crate::state::NO_INSTANCE)
                    .map(|(s, o)| match self.state.stack_data(s).map(|d| d.created) {
                        Some(created) if created > 0 => created,
                        // (The stack object's own timestamp was taken as it went on the stack.)
                        _ => o.timestamp + 1,
                    });
                let e = live(self, x)
                    .into_iter()
                    .filter(|&o| {
                        let Some(obj) = self.state.object(o) else { return false };
                        let Some(back) = self.db.back_of(obj.card) else { return false }; // 701.27d
                        let other = if obj.transformed { obj.card } else { back };
                        let d = self.db.def(other);
                        obj.zone == Zone::Battlefield
                            && !obj.face_down // 712.12a
                            && !d.has_type(tcg_ir::CardType::Instant) // 701.27e
                            && !d.has_type(tcg_ir::CardType::Sorcery)
                            && (o != ctx.this || since.is_none_or(|t| obj.transformed_at < t))
                            // 702.145b, 702.145e
                            && !self.transform_barred(o)
                    })
                    .map(|object| Event::Transform { object })
                    .collect();
                (Cause::Effect, e, Capture::Moved)
            }
            // 701.40a, 701.58a: turned face down (known to you, 708.5), then put onto the
            // battlefield under your control. Recorded bound (701.40e): several are put in one
            // event, not one at a time.
            Verb::PutFaceDown { objs, cloak } => {
                let how = if *cloak { crate::state::FaceDown::Cloaked } else { crate::state::FaceDown::Manifested };
                let known = crate::ids::PlayerSet::only(ctx.you);
                let mut e = Vec::new();
                for object in live(self, objs) {
                    if on(self, object, Zone::Battlefield) {
                        continue;
                    }
                    let enter = Event::Move {
                        object,
                        card: None,
                        from: Zone::Library,
                        to: Zone::Battlefield,
                        position: crate::events::Position::Top,
                        tapped: false,
                        controller: Some(ctx.you),
                        new: None,
                    };
                    if self.turn_down_to_enter(&enter, object, known, how) {
                        e.push(enter);
                    }
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 708.2b: a face-down permanent isn't turned face down again, nor a double-faced one at all
            // (712.13); 708.8: only a face-down object is turned face up, and not a permanent that is
            // an instant or sorcery card: it's revealed and stays face down (701.40g).
            Verb::TurnFace { objs, down } => {
                let mut e = Vec::new();
                let mut shown = Vec::new();
                for object in live(self, objs) {
                    let Some(x) = self.state.object(object) else { continue };
                    let d = self.db.def(x.card);
                    let field = x.zone == Zone::Battlefield;
                    if x.face_down == *down || (*down && field && d.back.is_some()) {
                        continue;
                    }
                    if !*down
                        && field
                        && (d.has_type(tcg_ir::CardType::Instant) || d.has_type(tcg_ir::CardType::Sorcery))
                    {
                        shown.push(object);
                        continue;
                    }
                    let (known, how) = (x.known_to, crate::state::FaceDown::Plain);
                    e.push(Event::TurnFace { object, down: *down, known, how });
                }
                if !shown.is_empty() {
                    e.push(Event::Reveal { objects: shown, to: crate::ids::PlayerSet::all(self.state.players()) });
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 702.99a-b: exiled encoded on a creature on the battlefield; only a card (not a copy of a spell, nor
            // an ability).
            Verb::Encode { card, on: to } => {
                let c = live(self, card).into_iter().next().filter(|&o| {
                    self.state
                        .object(o)
                        .is_some_and(|x| !x.token && !x.emblem && x.instance != crate::state::NO_INSTANCE)
                });
                let t = ev(self, to).objects().first().copied().filter(|&o| {
                    on(self, o, Zone::Battlefield) && self.chars(o).is_some_and(|x| x.is(tcg_ir::CardType::Creature))
                });
                let mut e = Vec::new();
                if let (Some(c), Some(t)) = (c, t) {
                    if !on(self, c, Zone::Exile) {
                        e.push(mv(c, Zone::Exile, Place::Top, false, None));
                    }
                    e.push(Event::Encode { card: c, on: t });
                }
                (Cause::Exile, e, Capture::Moved)
            }
            // 701.26a: only an untapped permanent can be tapped (audit S3: tapping a tapped one
            // made it "become tapped" again).
            Verb::Tap(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| self.state.object(o).is_some_and(|x| !x.tapped))
                    .map(|object| Event::Tap { object })
                    .collect(),
                Capture::Moved,
            ),
            // 723.3a: only a permanent with a prepare spell (its copiable values', 723.2b) that
            // isn't prepared already.
            Verb::Prepare(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| !self.state.prepared(o))
                    .filter_map(|object| {
                        let face = self.chars(object).and_then(|c| self.db.prepare_of(c.card))?;
                        Some(Event::Prepare { object, face, copy: None })
                    })
                    .collect(),
                Capture::Moved,
            ),
            // 709.5e-f: a locked half gets its unlocked designation.
            Verb::UnlockDoor(x, half) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Battlefield) && self.state.unlocked(o) & (1 << half) == 0)
                    .filter_map(|object| {
                        // 709.5b: a permanent copying a Room has its halves too.
                        let card = self.chars(object).map_or(self.state.object(object)?.card, |c| c.card);
                        let (l, r) = self.db.halves_of(card)?;
                        let unlock = Event::Unlock { object, half: *half, door: if *half == 0 { l } else { r } };
                        // 709.5i: it gets its other unlocked designation: its controller fully unlocks it.
                        let full = (self.state.unlocked(object) | (1 << half) == 0b11).then(|| Event::KeywordAction {
                            player: self.controller(object),
                            action: "fully-unlock".into(),
                            object: Some(object),
                            with: None,
                        });
                        Some(core::iter::once(unlock).chain(full))
                    })
                    .flatten()
                    .collect(),
                Capture::Moved,
            ),
            // 723.3b
            Verb::Unprepare(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| self.state.prepared(o))
                    .map(|object| Event::Unprepare { object })
                    .collect(),
                Capture::Moved,
            ),
            Verb::PhaseOut(x) => {
                // 702.26b: a permanent already phased out can't be affected.
                let mut out: Vec<ObjectId> = live(self, x);
                out.retain(|o| self.state.battlefield().contains(o));
                // 702.26g: what is attached to it phases out too, indirectly.
                let mut i = 0;
                while i < out.len() {
                    let host = out[i];
                    for &a in self.state.battlefield() {
                        if !out.contains(&a) && self.state.object(a).is_some_and(|o| o.attached == Some(host)) {
                            out.push(a);
                        }
                    }
                    i += 1;
                }
                let events = out
                    .iter()
                    .map(|&object| Event::PhaseOut {
                        object,
                        // 702.26h: directly and indirectly at once is indirectly.
                        with: self.state.object(object).and_then(|o| o.attached).filter(|h| out.contains(h)),
                    })
                    .collect();
                (Cause::Effect, events, Capture::Moved)
            }
            // 701.26b: only a tapped permanent can be untapped.
            Verb::Untap(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| self.state.object(o).is_some_and(|x| x.tapped))
                    .map(|object| Event::Untap { object })
                    .collect(),
                Capture::Moved,
            ),
            _ => unreachable!("not a verb of faces"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
