//! The verbs (701 keyword actions and the rest): what each does, as events proposed to the
//! replacement and prevention rules (614, 615) before they happen.

use super::*;

/// The helpers the arms of every verb subfamily read: the frame's context and bindings, an expression's
/// value, its live objects, its player, a move event, whether an object is in a zone, whether a card is an
/// Aura. `verb` and each subfamily function open with it, so the arms read them as they did in one `match`.
macro_rules! verb_kit {
    ($f:ident => $ctx:ident, $env:ident, $ev:ident, $live:ident, $player:ident, $mv:ident, $on:ident, $aura:ident) => {
        #[allow(unused_variables)]
        let ($ctx, $env) = ($f.ctx, $f.env.clone());
        #[allow(unused_variables)]
        let $ev = |g: &Self, e: &Expr| g.eval($ctx, &$env, e);
        #[allow(unused_variables)]
        let $live = |g: &Self, e: &Expr| -> Vec<ObjectId> {
            // Each object once; 702.26b: not a phased-out permanent.
            let mut out: Vec<ObjectId> = Vec::new();
            for o in $ev(g, e).objects() {
                if g.state.object(o).is_some() && !g.state.phased_out(o) && !out.contains(&o) {
                    out.push(o);
                }
            }
            out
        };
        #[allow(unused_variables)]
        let $player = |g: &Self, e: &Expr| $ev(g, e).players().first().copied();
        #[allow(unused_variables)]
        let $mv = |o: ObjectId, to: Zone, place: Place, tapped: bool, controller: Option<PlayerId>| Event::Move {
            object: o,
            card: None,
            from: to,
            to,
            position: Position::of(place),
            tapped,
            controller,
            new: None,
        };
        #[allow(unused_variables)]
        let $on =
            |g: &Self, o: ObjectId, z: Zone| g.state.object(o).is_some_and(|x| x.zone == z) && !g.state.phased_out(o);
        // 301.5, 303.4: the card (its face up as it enters) is an Aura.
        #[allow(unused_variables)]
        let $aura = |g: &Self, o: ObjectId, transformed: bool| {
            g.state.object(o).is_some_and(|x| {
                let face = if transformed { g.db.back_of(x.card).unwrap_or(x.card) } else { g.face_card(o) };
                g.db.def(face).subtypes.iter().any(|s| s == "aura")
            })
        };
    };
}

mod control;
mod counters;
mod damage;
mod designations;
mod faces;
mod mana;
mod stack;
mod tokens;
mod turn;
mod zones;

impl Game {
    /// 614.12, 708.3: an object to be put onto the battlefield face down is turned face down before its
    /// move (`enter`) is proposed, so the replacements of how it enters see what will enter, not the
    /// card (audit S2). 701.40f, 701.58: if the face-down object can't enter (a 2/2 creature card in a
    /// library: Grafdigger's Cage's ruling), it stays where it was, face up as it was: false.
    fn turn_down_to_enter(
        &mut self,
        enter: &Event,
        object: ObjectId,
        known: crate::ids::PlayerSet,
        how: crate::state::FaceDown,
    ) -> bool {
        let Some((before, down, was)) = self.state.object(object).map(|o| (o.known_to, o.face_down, o.down_as)) else {
            return false;
        };
        let batch = self.state.new_batch();
        let env = self.state.envelope(batch, Cause::Effect, Event::TurnFace { object, down: true, known, how });
        let _ = self.state.apply(&self.db, env);
        if !self.forbidden(enter, Cause::Effect) {
            return true;
        }
        let back = Event::TurnFace { object, down, known: before, how: was };
        let env = self.state.envelope(batch, Cause::Effect, back);
        let _ = self.state.apply(&self.db, env);
        false
    }

    /// Build a verb's events; collect them inside `together`, else propose them now.
    pub(super) fn verb(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        // 702.167a, c: a craft ability's return is a move onto the battlefield transformed under its owner's
        // control, marked first with the materials still in exile (the permanent it becomes has them).
        let craft;
        let v = match v {
            Verb::CraftReturn(card, materials) => {
                verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
                let mut used: Vec<ObjectId> = Vec::new();
                for m in materials.iter().flat_map(|m| ev(self, m).objects()) {
                    if on(self, m, Zone::Exile) && !used.contains(&m) {
                        used.push(m);
                    }
                }
                for object in live(self, card) {
                    let batch = self.state.new_batch();
                    let mark = Event::WillBeCrafted { object, materials: used.clone() };
                    let env = self.state.envelope(batch, Cause::Effect, mark);
                    let _ = self.state.apply(&self.db, env);
                }
                craft = Verb::Move {
                    objs: card.clone(),
                    to: tcg_ir::ZoneName::Battlefield,
                    place: Place::Top,
                    tapped: false,
                    under: None,
                    cause: tcg_ir::MoveCause::Effect,
                    attacking: false,
                    attacks: None,
                    transformed: true,
                    attached_to: None,
                    with_counters: None,
                    face_down: false,
                    order: false,
                    is: Vec::new(),
                    down_as: None,
                };
                &craft
            }
            v => v,
        };
        // 122.6: tokens that enter with counters: the token verb, with the counters fixed now.
        let (v, enter_counters) = match v {
            Verb::CreateTokensWithCounters { create, kind, amount } => {
                verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
                (create.as_ref(), Some((kind.clone(), ev(self, amount).int().max(0) as u32)))
            }
            v => (v, None),
        };
        match v {
            // (Unwrapped above.)
            Verb::CreateTokensWithCounters { .. } | Verb::CraftReturn(..) => None,
            Verb::Move { .. }
            | Verb::Destroy { .. }
            | Verb::Sacrifice { .. }
            | Verb::Discard { .. }
            | Verb::Draw { .. }
            | Verb::ExileLinked { .. }
            | Verb::ExileUntil { .. }
            | Verb::Shuffle { .. }
            | Verb::Reveal { .. }
            | Verb::LookAt { .. }
            | Verb::Foretell { .. }
            | Verb::Plot { .. }
            | Verb::Warp { .. }
            | Verb::EnterTapped
            | Verb::EnterWithCounters { .. } => self.verb_zones(f, v, capture),
            Verb::AddMana { .. } => self.verb_mana(f, v, capture),
            Verb::Transform { .. }
            | Verb::TurnFace { .. }
            | Verb::PutFaceDown { .. }
            | Verb::PhaseOut { .. }
            | Verb::Tap { .. }
            | Verb::Untap { .. }
            | Verb::Prepare { .. }
            | Verb::Unprepare { .. }
            | Verb::UnlockDoor { .. }
            | Verb::Encode { .. } => self.verb_faces(f, v, capture),
            Verb::PutCounters { .. }
            | Verb::RemoveCounters { .. }
            | Verb::MoveCounters { .. }
            | Verb::DoubleCounters { .. }
            | Verb::PutCountersOf { .. }
            | Verb::AddCounterOfEachKind { .. } => self.verb_counters(f, v, capture),
            Verb::Counter { .. } | Verb::Retarget { .. } | Verb::CastPaying { .. } | Verb::PlayFree { .. } => {
                self.verb_stack(f, v, capture)
            }
            Verb::CreateTokens { .. }
            | Verb::CreateTokenCopy { .. }
            | Verb::CreateEmblem { .. }
            | Verb::CopyCard { .. }
            | Verb::CopySpell { .. } => self.verb_tokens(f, v, capture, enter_counters),
            Verb::Damage { .. }
            | Verb::GainLife { .. }
            | Verb::LoseLife { .. }
            | Verb::RemoveDamage { .. }
            | Verb::LoseGame { .. }
            | Verb::WinGame { .. } => self.verb_damage(f, v, capture),
            Verb::Attach { .. } | Verb::Unattach { .. } | Verb::Pair { .. } | Verb::ControlNextTurn { .. } => {
                self.verb_control(f, v, capture)
            }
            Verb::Designate { .. }
            | Verb::BecomeMonarch { .. }
            | Verb::GetCityBlessing { .. }
            | Verb::BecomeDayNight { .. }
            | Verb::KeywordAction { .. }
            | Verb::FlipCoin { .. }
            | Verb::RollDie { .. } => self.verb_designations(f, v, capture),
            Verb::ExtraTurn { .. }
            | Verb::EndTurn
            | Verb::AddPhases { .. }
            | Verb::SkipNextCombat { .. }
            | Verb::RemoveFromCombat { .. }
            | Verb::BecomeSaddled { .. } => self.verb_turn(f, v, capture),
        }
    }

    /// The end of every verb: its events go into the `together` being collected, or are proposed now; the
    /// result (`as`) is bound when they have been applied.
    pub(super) fn verb_events(
        &mut self,
        f: &mut Box<ProgFrame>,
        capture: Option<u16>,
        cause: Cause,
        events: Vec<Event>,
        kind: Capture,
    ) -> Option<Next> {
        if let Some(buf) = f.together.last_mut() {
            buf.extend(events.into_iter().map(|e| (cause, e)));
            return None;
        }
        if events.is_empty() {
            if let Some(b) = capture {
                f.env[b as usize] = if matches!(kind, Capture::Damage | Capture::Life) {
                    Value::Int(0)
                } else {
                    Value::Objects(Vec::new())
                };
            }
            return None;
        }
        // A link is recorded after the move even when nothing binds the result.
        let bind = capture.or(matches!(kind, Capture::Link(_) | Capture::LinkedOnly(_)).then_some(u16::MAX));
        if let Some(b) = bind {
            let of = Acted::of(&events);
            f.wait = Some(Wait::Child { bind: b, kind, log_from: self.state.log().len(), of });
        }
        Some(Next::Call(Frame::Program(f.clone()), f.propose(cause, events)))
    }
}

/// Playing a card while a spell or ability resolves (`play-free`).
impl Game {
    /// The faces `p` may play `card` as a land now: 305.2, 305.3 only on their turn, with a land play
    /// left (extra ones count); 712.9 either face of a modal double-faced card that is a land.
    fn land_faces(&self, p: PlayerId, card: ObjectId) -> Vec<crate::cast::CastFace> {
        use crate::cast::CastFace;
        let Some(o) = self.state.object(card) else { return Vec::new() };
        if self.state.active() != p || !self.land_play_left(p) {
            return Vec::new();
        }
        // 406.3a: a card exiled face down (hideaway) has no characteristics there; it is turned
        // face up as it's played, so whether it's a land is its card's (as for casting, 601.3e).
        let front = if o.face_down && o.zone != Zone::Battlefield {
            self.db.def(o.card).has_type(tcg_ir::CardType::Land)
        } else {
            self.chars(card).is_some_and(|c| c.is(tcg_ir::CardType::Land))
        };
        let back = self.land_back(o.card);
        let is_land = [(CastFace::Front, front), (CastFace::Back, back)];
        is_land.into_iter().filter(|&(f, land)| land && !self.land_forbidden(p, card, f)).map(|(f, _)| f).collect()
    }

    /// 712.9, 305.1: `card` put onto the battlefield as a land played by `p`, `face` up (turned up
    /// before its move is proposed: replacement effects see the face that will enter, 614.12).
    pub(super) fn play_land(&mut self, p: PlayerId, card: ObjectId, face: crate::cast::CastFace) -> Event {
        if face == crate::cast::CastFace::Back {
            let batch = self.state.new_batch();
            let env = self.state.envelope(batch, Cause::PlayLand, Event::Transform { object: card });
            let _ = self.state.apply(&self.db, env);
        }
        Event::Move {
            object: card,
            card: None,
            from: Zone::Battlefield,
            to: Zone::Battlefield,
            position: Position::Top,
            tapped: false,
            controller: Some(p),
            new: None,
        }
    }

    /// Cast `card` now without paying its mana cost, as one of `faces`; `capture` binds the spell.
    pub(super) fn cast_free(
        &self,
        f: &mut Box<ProgFrame>,
        card: ObjectId,
        faces: Vec<crate::cast::CastFace>,
        capture: Option<u16>,
    ) -> Next {
        let cast = self.begin_cast_free(f.ctx.you, card, faces);
        if let Some(b) = capture {
            f.wait = Some(Wait::Child {
                bind: b,
                kind: Capture::Cast,
                log_from: self.state.log().len(),
                of: Acted::default(),
            });
        }
        Next::Call(Frame::Program(f.clone()), cast)
    }

    /// The name of one face of a card (712.8, 716.2, 709.3).
    fn face_name(&self, card: ObjectId, face: crate::cast::CastFace) -> alloc::string::String {
        use crate::cast::CastFace;
        let Some(c) = self.state.object(card).map(|o| o.card) else { return Default::default() };
        let part = match face {
            CastFace::Back => self.db.back_of(c),
            CastFace::Adventure => self.db.adventure_of(c),
            CastFace::Half(h) => self.db.halves_of(c).map(|(l, r)| if h == 0 { l } else { r }),
            _ => None,
        };
        let name = self.db.def(part.unwrap_or(c)).name.clone();
        if face == CastFace::Prototype { alloc::format!("{name}, prototyped") } else { name }
    }
}

impl Game {
    /// The types of mana (W U B R G C as 0..5) the latest tap of `o` for mana produced: the
    /// mana its sources' events added since it became tapped (not triggered mana, 106.12b).
    pub(crate) fn tapped_for(&self, o: ObjectId) -> Vec<u8> {
        let log = self.state.log();
        let Some(at) = log.iter().rposition(|e| matches!(e.env.event, Event::Tap { object } if object == o)) else {
            return Vec::new();
        };
        let mut out: Vec<u8> = log[at..]
            .iter()
            .filter(|e| !e.undone && e.env.cause != Cause::TriggeredMana)
            .filter_map(|e| match &e.env.event {
                Event::AddMana { color, amount, source: Some(s), .. } if s.object == o && *amount > 0 => Some(*color),
                _ => None,
            })
            .collect();
        out.sort();
        out.dedup();
        out
    }
}
