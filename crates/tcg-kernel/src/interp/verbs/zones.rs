//! Verbs (arch: engine.interp.verbs), zones: moving objects, and what an entering permanent is given (400, 614.1c).

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_zones(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            // 614.12a: the event this program runs for is the innermost one being proposed for it.
            Verb::EnterTapped => {
                if let Some(o) = f.entering {
                    for frame in self.frames.iter_mut().rev() {
                        if let crate::frames::Frame::Propose(p) = frame
                            && p.enter_tapped(o)
                        {
                            break;
                        }
                    }
                }
                return None;
            }
            // 614.1c, 614.12a: the same, with counters (122.6). `(as r …)` binds whether the counters will
            // be put: none can be on a permanent that can't have them (122.1; riot's rulings: "If a creature
            // entering with riot can't have a +1/+1 counter put onto it, it gains haste").
            Verb::EnterWithCounters(kind, n) => {
                let n = ev(self, n).int().max(0) as u32;
                let mut put = false;
                if let Some(o) = f.entering
                    && n > 0
                    && let Some(by) = self.enter_with_counters(o, kind, n)
                {
                    put = !self.entering_counters_barred(o, by, kind);
                }
                if let Some(b) = capture {
                    f.env[b as usize] = Value::Bool(put);
                }
                return None;
            }
            Verb::Move {
                objs,
                to,
                place,
                tapped,
                under,
                cause,
                attacking,
                attacks,
                transformed,
                attached_to,
                with_counters,
                face_down,
                order,
                is,
                down_as,
            } => {
                let to = zone_of(*to);
                let under = under.as_ref().and_then(|u| player(self, u));
                let c = match cause {
                    MoveCause::Exile => Cause::Exile,
                    MoveCause::Effect => Cause::Effect,
                };
                // 800.4b: an object that would be put onto the battlefield under the control of a
                // player who left stays where it is.
                let mut objs = if under.is_some_and(|p| self.state.player(p).lost.is_some()) {
                    Vec::new()
                } else {
                    live(self, objs)
                };
                // 712.11a: a card that isn't double-faced, told to enter transformed, stays in its
                // current zone (it used to enter front face up; found checking the citation).
                if *transformed && to == Zone::Battlefield {
                    objs.retain(|&o| self.state.object(o).is_some_and(|x| self.db.def(x.card).back.is_some()));
                }
                // 401.4: the owner arranges two or more cards put on the top or bottom of their library.
                if *order && to == Zone::Library && matches!(place, Place::Top | Place::Bottom) {
                    objs = match self.library_order(f, objs, *place == Place::Bottom) {
                        Ok(o) => o,
                        Err(next) => return Some(*next),
                    };
                }
                // 508.4: "onto the battlefield attacking": each attacks what its controller
                // chooses, joining combat after it moves (JoinCombat finds it by its old id).
                let mut joins = Vec::new();
                if *attacking && to == Zone::Battlefield {
                    // 506.3b: only those entering under the attacking player's control.
                    let active = self.state.active();
                    let theirs: Vec<ObjectId> = objs
                        .iter()
                        .copied()
                        .filter(|&o| under.or_else(|| self.state.object(o).map(|x| x.owner)) == Some(active))
                        .collect();
                    let fixed = attacks.as_ref().map(|a| ev(self, a));
                    let attacks = match self.token_attacks(f, Some(active), true, theirs.len() as u32, fixed.as_ref()) {
                        Ok(a) => a,
                        Err(next) => return Some(*next),
                    };
                    joins = theirs
                        .iter()
                        .zip(attacks)
                        .map(|(&object, (player, walker))| Event::JoinCombat { object, player, walker })
                        .collect();
                }
                let mut e: Vec<Event> = Vec::new();
                // 303.4f: attached as it enters, to what the effect says (a companion in the batch).
                let attach = attached_to.as_ref().filter(|_| to == Zone::Battlefield).map(|a| ev(self, a));
                // 303.4i: an Aura put onto the battlefield attached to something undefined stays in its
                // zone (from the stack it goes to its owner's graveyard); 301.5e: an Equipment enters
                // unattached.
                if attach.as_ref().is_some_and(|v| !matches!(v, Value::Player(_)) && v.objects().is_empty()) {
                    let auras: Vec<ObjectId> = objs.iter().copied().filter(|&o| aura(self, o, *transformed)).collect();
                    objs.retain(|o| !auras.contains(o));
                    e.extend(
                        auras
                            .into_iter()
                            .filter(|&o| on(self, o, Zone::Stack))
                            .map(|o| mv(o, Zone::Graveyard, Place::Top, false, None)),
                    );
                }
                // 708.3: turned face down before they enter. Its controller may look at it (708.5), and
                // who knew the card still does.
                if *face_down && to == Zone::Battlefield {
                    let how = crate::state::FaceDown::Put(down_as.as_deref().and_then(|d| self.db.token_id(d)));
                    objs.retain(|&o| {
                        let Some(x) = self.state.object(o) else { return false };
                        let by = under.unwrap_or(x.owner);
                        let known = crate::ids::PlayerSet(x.known_to.0 | crate::ids::PlayerSet::only(by).0);
                        self.turn_down_to_enter(&mv(o, to, *place, *tapped, under), o, known, how)
                    });
                }
                // 611.2e: what the effect says the permanent is or has begins as it enters. Recorded
                // before the move is proposed, as what replaces how it enters judges the permanent it
                // will be (614.12); it follows the object, and ends if that doesn't enter.
                if !is.is_empty() && to == Zone::Battlefield {
                    for &o in &objs {
                        let begin =
                            self.effect_event(f, &tcg_ir::Duration::Forever, is, vec![vec![o]; is.len()], Some(o));
                        let batch = self.state.new_batch();
                        let begin = self.state.envelope(batch, Cause::Effect, begin);
                        if let Err(limit) = self.state.apply(&self.db, begin) {
                            self.state.end_on_limit(limit);
                            return None;
                        }
                    }
                }
                // 614.12: marked before the move is proposed, so the replacements of how it
                // enters see the back face (audit S2).
                if *transformed && to == Zone::Battlefield {
                    for &object in &objs {
                        let batch = self.state.new_batch();
                        let env = self.state.envelope(batch, Cause::Effect, Event::WillEnterTransformed { object });
                        let _ = self.state.apply(&self.db, env);
                    }
                }
                let attaches: Vec<Event> = match &attach {
                    Some(Value::Player(p)) => {
                        // 301.5: an Equipment can't be attached to a player.
                        objs.iter()
                            .filter(|&&o| aura(self, o, *transformed))
                            .map(|&object| Event::AttachPlayer { object, to: *p })
                            .collect()
                    }
                    Some(v) => match v.objects().first() {
                        Some(&t) => objs.iter().map(|&object| Event::Attach { object, to: t, from: None }).collect(),
                        None => Vec::new(),
                    },
                    None => Vec::new(),
                };
                // 122.6: the counters it enters with (a companion; it follows the moved object); also
                // a card exiled with counters on it (702.62a: "exile it with N time counters").
                let counters: Vec<Event> =
                    match with_counters.as_ref().filter(|_| matches!(to, Zone::Battlefield | Zone::Exile)) {
                        Some((kind, n)) => {
                            let amount = ev(self, n).int().max(0) as u32;
                            objs.iter()
                                .filter(|_| amount > 0)
                                .map(|&object| Event::PutCounters {
                                    object,
                                    kind: kind.clone(),
                                    amount,
                                    by: Some(f.ctx.you),
                                })
                                .collect()
                        }
                        None => Vec::new(),
                    };
                // 406.3: face down in the same batch, known to those who knew it.
                let downs: Vec<Event> = if *face_down && to != Zone::Battlefield {
                    objs.iter()
                        .map(|&o| {
                            let known = self.state.object(o).map_or(crate::ids::PlayerSet::EMPTY, |x| x.known_to);
                            Event::TurnFace { object: o, down: true, known, how: crate::state::FaceDown::Plain }
                        })
                        .collect()
                } else {
                    Vec::new()
                };
                e.extend(objs.into_iter().map(|o| mv(o, to, *place, *tapped, under)));
                e.extend(downs);
                e.extend(joins);
                e.extend(attaches);
                e.extend(counters);
                (c, e, Capture::Moved)
            }
            // 701.8: only permanents can be destroyed.
            // 701.19c: "can't be regenerated" is part of the destruction's cause.
            Verb::Destroy { objs: x, regenerate } => (
                if *regenerate { Cause::Destroy } else { Cause::DestroyNoRegen },
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Battlefield))
                    .map(|o| mv(o, Zone::Graveyard, Place::Top, false, None))
                    .collect(),
                Capture::Moved,
            ),
            // 701.21a: sacrifice moves a permanent its controller controls to its owner's graveyard.
            Verb::Sacrifice(x) => (
                Cause::Sacrifice,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Battlefield))
                    // "Sacrifice this": by the ability's controller, who can't sacrifice what another
                    // player controls.
                    .filter(|&o| !matches!(x, Expr::This) || self.controller(o) == ctx.you)
                    .map(|o| mv(o, Zone::Graveyard, Place::Top, false, None))
                    .collect(),
                Capture::Moved,
            ),
            // 701.9a
            Verb::Discard(x) => (
                Cause::Discard,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Hand))
                    .map(|o| mv(o, Zone::Graveyard, Place::Top, false, None))
                    .collect(),
                Capture::Moved,
            ),
            // 607: exiled and linked to this object's other abilities.
            Verb::ExileLinked { objs, face_down } => {
                let mut e = Vec::new();
                for o in live(self, objs) {
                    e.push(mv(o, Zone::Exile, Place::Top, false, None));
                    // 406.3: face down in the same batch, known to those who knew it.
                    if *face_down {
                        let known = self.state.object(o).map_or(crate::ids::PlayerSet::EMPTY, |x| x.known_to);
                        e.push(Event::TurnFace { object: o, down: true, known, how: crate::state::FaceDown::Plain });
                    }
                }
                (Cause::Exile, e, Capture::LinkedOnly(ctx.this))
            }
            Verb::Draw { who, n } => {
                let n = ev(self, n).int().max(0);
                let who = player(self, who);
                (
                    Cause::Effect,
                    who.map(|p| (0..n).map(|_| Event::Draw { player: p, card: None }).collect()).unwrap_or_default(),
                    Capture::Moved,
                )
            }
            Verb::Shuffle(p) => (
                Cause::Effect,
                ev(self, p).players().into_iter().map(|player| Event::Shuffle { player }).collect(),
                Capture::Moved,
            ),
            // 702.171a
            // 702.170a
            Verb::Plot(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Exile))
                    .map(|object| Event::Plot { object })
                    .collect(),
                Capture::Moved,
            ),
            // 702.185a
            Verb::Warp(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Exile))
                    .map(|object| Event::Warp { object })
                    .collect(),
                Capture::Moved,
            ),
            Verb::Foretell(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Exile))
                    .map(|object| Event::Foretell { object })
                    .collect(),
                Capture::Moved,
            ),
            // 701.20a
            Verb::Reveal(x) => (
                Cause::Effect,
                vec![Event::Reveal { objects: live(self, x), to: crate::ids::PlayerSet::all(self.state.players()) }],
                Capture::Moved,
            ),
            Verb::LookAt { who, objs } => (
                Cause::Effect,
                player(self, who)
                    .map(|p| Event::Reveal { objects: live(self, objs), to: crate::ids::PlayerSet::only(p) })
                    .into_iter()
                    .collect(),
                Capture::Moved,
            ),
            Verb::ExileUntil(x) => {
                let here = self.state.object(ctx.this).is_some_and(|o| o.zone == Zone::Battlefield);
                let objs = if here { live(self, x) } else { Vec::new() };
                (
                    Cause::Exile,
                    objs.into_iter().map(|o| mv(o, Zone::Exile, Place::Top, false, None)).collect(),
                    Capture::Link(ctx.this),
                )
            }
            _ => unreachable!("not a verb of zones"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
