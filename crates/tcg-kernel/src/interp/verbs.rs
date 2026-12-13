//! The verbs (701 keyword actions and the rest): what each does, as events proposed to the
//! replacement and prevention rules (614, 615) before they happen.

use super::*;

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
        let (ctx, env) = (f.ctx, f.env.clone());
        let ev = |g: &Self, e: &Expr| g.eval(ctx, &env, e);
        let live = |g: &Self, e: &Expr| -> Vec<ObjectId> {
            // Each object once; 702.26b: not a phased-out permanent.
            let mut out: Vec<ObjectId> = Vec::new();
            for o in ev(g, e).objects() {
                if g.state.object(o).is_some() && !g.state.phased_out(o) && !out.contains(&o) {
                    out.push(o);
                }
            }
            out
        };
        let player = |g: &Self, e: &Expr| ev(g, e).players().first().copied();
        let mv = |o: ObjectId, to: Zone, place: Place, tapped: bool, controller: Option<PlayerId>| Event::Move {
            object: o,
            card: None,
            from: to,
            to,
            position: Position::of(place),
            tapped,
            controller,
            new: None,
        };
        let on =
            |g: &Self, o: ObjectId, z: Zone| g.state.object(o).is_some_and(|x| x.zone == z) && !g.state.phased_out(o);
        // 301.5, 303.4: the card (its face up as it enters) is an Aura.
        let aura = |g: &Self, o: ObjectId, transformed: bool| {
            g.state.object(o).is_some_and(|x| {
                let face = if transformed { g.db.back_of(x.card).unwrap_or(x.card) } else { g.face_card(o) };
                g.db.def(face).subtypes.iter().any(|s| s == "aura")
            })
        };
        // 702.167a, c: a craft ability's return is a move onto the battlefield transformed under its owner's
        // control, marked first with the materials still in exile (the permanent it becomes has them).
        let craft;
        let v = match v {
            Verb::CraftReturn(card, materials) => {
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
                (create.as_ref(), Some((kind.clone(), ev(self, amount).int().max(0) as u32)))
            }
            v => (v, None),
        };
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            // (Unwrapped above.)
            Verb::CreateTokensWithCounters { .. } | Verb::CraftReturn(..) => return None,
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
            // 701.6a: a countered spell goes to its owner's graveyard.
            // 701.6a; an ability is removed from the stack (701.6b); 101.2: "can't be countered".
            Verb::Counter(x, to) => (
                Cause::Counter,
                live(self, x)
                    .into_iter()
                    .filter(|&o| {
                        on(self, o, Zone::Stack)
                            && !self.legal_mods_env(crate::chars::Subject::Object(o)).iter().any(|(m, mctx, menv)| {
                                match m {
                                    tcg_ir::Mod::CantBeCountered => true,
                                    tcg_ir::Mod::CantBeCounteredBy(p) => self.matches(*mctx, menv, ctx.this, p),
                                    _ => false,
                                }
                            })
                    })
                    .flat_map(|o| {
                        let gone = match self.state.stack_data(o).and_then(|d| d.ability) {
                            Some(_) => Event::AbilityRemoved { object: o },
                            None => mv(o, to.map_or(Zone::Graveyard, zone_of), Place::Top, false, None),
                        };
                        // 701.6a: "whenever a spell or ability you control counters a spell": the
                        // countered one, read as it last existed, and the controller of the one that
                        // countered it (`performs … :action counter`).
                        let action = Event::KeywordAction {
                            player: ctx.you,
                            action: "counter".into(),
                            object: Some(o),
                            with: None,
                        };
                        [gone, action]
                    })
                    .collect(),
                Capture::Moved,
            ),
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
            // 500.7: an extra turn, after this one (taken before the turn order resumes).
            Verb::ExtraTurn(p) => (
                Cause::Effect,
                player(self, p)
                    .filter(|p| self.state.player(*p).lost.is_none())
                    .map(|player| Event::ExtraTurn { player })
                    .into_iter()
                    .collect(),
                Capture::Moved,
            ),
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
            // 122.8: as many as there are, up to N.
            Verb::RemoveCounters { objs, kind, n } => {
                let n = ev(self, n).int().max(0) as u32;
                let mut e: Vec<Event> = live(self, objs)
                    .into_iter()
                    .filter_map(|o| {
                        let have = self.counters_on(o, kind);
                        (have > 0 && n > 0).then(|| Event::RemoveCounters {
                            object: o,
                            kind: kind.clone(),
                            amount: n.min(have),
                        })
                    })
                    .collect();
                // 122.1: from players ("removes one rad counter from themselves").
                e.extend(ev(self, objs).players().into_iter().filter_map(|player| {
                    let have = self.state.player(player).counters.iter().find(|(k, _)| k == kind).map_or(0, |c| c.1);
                    (have > 0 && n > 0).then(|| Event::RemovePlayerCounters {
                        player,
                        kind: kind.clone(),
                        amount: n.min(have),
                    })
                }));
                (Cause::Effect, e, Capture::Moved)
            }
            // 122.5: moving counters removes them and puts them onto the other object; if either
            // isn't possible (the same object, gone, nothing of that kind), nothing moves.
            Verb::MoveCounters { from, to, n, kind, kind_index } => {
                let src = ev(self, from).objects().first().copied();
                let dst = ev(self, to).objects().first().copied();
                let mut e = Vec::new();
                if let (Some(s), Some(t)) = (src, dst)
                    && s != t
                    && on(self, s, Zone::Battlefield)
                    && on(self, t, Zone::Battlefield)
                {
                    let mut kinds: Vec<(alloc::string::String, u32)> = self
                        .state
                        .object(s)
                        .map(|o| o.counters.iter().filter(|(_, n)| *n > 0).cloned().collect())
                        .unwrap_or_default();
                    kinds.sort();
                    let moves: Vec<(alloc::string::String, u32)> = match (n, kind, kind_index) {
                        (None, _, _) => kinds,
                        (Some(n), Some(k), _) => {
                            let have = self.counters_on(s, k);
                            alloc::vec![(k.clone(), (ev(self, n).int().max(0) as u32).min(have))]
                        }
                        (Some(n), None, Some(i)) => {
                            let i = ev(self, i).int().max(0) as usize;
                            kinds
                                .get(i)
                                .map(|(k, have)| (k.clone(), (ev(self, n).int().max(0) as u32).min(*have)))
                                .into_iter()
                                .collect()
                        }
                        _ => Vec::new(),
                    };
                    // 122.5: each counter that can be removed here and put there.
                    let mods = self.legal_mods(crate::chars::Subject::Object(t));
                    for (k, amount) in moves.into_iter().filter(|m| m.1 > 0) {
                        let put = Event::PutCounters { object: t, kind: k.clone(), amount, by: Some(f.ctx.you) };
                        if mods.iter().any(|(m, _)| {
                            matches!(m, tcg_ir::Mod::CantHaveCounters(x) if x.as_ref().is_none_or(|x| *x == k))
                        }) || self.forbidden(&put, Cause::Effect)
                        {
                            continue;
                        }
                        e.push(Event::RemoveCounters { object: s, kind: k, amount });
                        e.push(put);
                    }
                }
                (Cause::Effect, e, Capture::Moved)
            }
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
            // 701.3d
            Verb::Unattach(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter_map(|o| self.state.object(o).and_then(|ob| ob.attached).map(|from| (o, from)))
                    .map(|(object, from)| Event::Unattach { object, from })
                    .collect(),
                Capture::Moved,
            ),
            // 303.4: an Aura that enchants players becomes attached to a player it can enchant.
            Verb::Attach { what, to } if matches!(ev(self, to), Value::Player(_)) => {
                let w = ev(self, what).objects().first().copied().filter(|&o| on(self, o, Zone::Battlefield));
                let p = ev(self, to).players().first().copied();
                let e = match (w, p) {
                    (Some(object), Some(to)) => {
                        let set = self.enchant_players(self.copied_card(object));
                        let ctx2 = Ctx { this: object, you: self.controller(object), it: None };
                        let same = self.state.object(object).and_then(|o| o.attached_player) == Some(to);
                        match set {
                            // 701.3b: not to the player it's already attached to.
                            _ if same => Vec::new(),
                            Some(set) if self.eval(ctx2, &[], &set).players().contains(&to) => {
                                vec![Event::AttachPlayer { object, to }]
                            }
                            _ => Vec::new(),
                        }
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            Verb::Attach { what, to } => {
                let w = ev(self, what).objects().first().copied().filter(|&o| on(self, o, Zone::Battlefield));
                let t = ev(self, to).objects().first().copied().filter(|&o| on(self, o, Zone::Battlefield));
                // 701.3b: an attachment that wouldn't be legal doesn't happen, nor one to what it's
                // already attached to, nor of what isn't an Aura, Equipment or Fortification.
                let attaches = |o: ObjectId| {
                    self.chars(o).is_some_and(|c| {
                        c.subtypes.iter().any(|s| matches!(s.as_str(), "aura" | "equipment" | "fortification"))
                    })
                };
                let from = w.and_then(|o| self.state.object(o)).and_then(|o| o.attached);
                let e = match (w, t) {
                    (Some(object), Some(to))
                        if from != Some(to) && attaches(object) && self.attachment_legal(object, to) =>
                    {
                        vec![Event::Attach { object, to, from }]
                    }
                    _ => Vec::new(),
                };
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
            Verb::Shuffle(p) => (
                Cause::Effect,
                ev(self, p).players().into_iter().map(|player| Event::Shuffle { player }).collect(),
                Capture::Moved,
            ),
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
            // 702.95c: only if both are still creatures on the battlefield under the ability's
            // controller's control and both are unpaired (702.95d).
            Verb::Pair(a, b) => {
                let ok = |o: ObjectId| {
                    on(self, o, Zone::Battlefield)
                        && self.chars(o).is_some_and(|c| c.is(tcg_ir::CardType::Creature) && c.controller == ctx.you)
                        && self.paired_with(o).is_none()
                };
                let a = ev(self, a).objects().first().copied();
                let b = ev(self, b).objects().first().copied();
                let e = match (a, b) {
                    (Some(a), Some(b)) if a != b && ok(a) && ok(b) => {
                        vec![Event::Pair { a, b, controller: ctx.you }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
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
            Verb::Foretell(x) => (
                Cause::Effect,
                live(self, x)
                    .into_iter()
                    .filter(|&o| on(self, o, Zone::Exile))
                    .map(|object| Event::Foretell { object })
                    .collect(),
                Capture::Moved,
            ),
            Verb::BecomeSaddled(x, by) => {
                let by: Vec<ObjectId> = by.as_ref().map(|c| live(self, c)).unwrap_or_default();
                (
                    Cause::Effect,
                    live(self, x)
                        .into_iter()
                        .filter(|&o| on(self, o, Zone::Battlefield))
                        .map(|object| Event::Saddle { object, by: by.clone() })
                        .collect(),
                    Capture::Moved,
                )
            }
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
            // 701.19a
            Verb::RemoveDamage(x) => (
                Cause::Effect,
                live(self, x).into_iter().map(|object| Event::DamageRemoved { object }).collect(),
                Capture::Moved,
            ),
            // 610.3: exile until this leaves; if it already has, the exile doesn't happen.
            // 111.1
            Verb::CreateTokens { def, count, under, tapped, attacking, attacks, pt } => {
                let n = ev(self, count).int().max(0) as u32;
                let pt = pt.as_ref().map(|(p, t)| (ev(self, p).int() as i32, ev(self, t).int() as i32));
                let card = self.db.token_id(def);
                // 800.4b, 800.4d: no token is created under the control of a player who left.
                let under = player(self, under).filter(|p| self.state.player(*p).lost.is_none());
                let fixed = attacks.as_ref().map(|a| ev(self, a));
                let attacks = match self.token_attacks(f, under, *attacking, n, fixed.as_ref()) {
                    Ok(a) => a,
                    Err(next) => return Some(*next),
                };
                let e = match (card, under, n) {
                    (Some(card), Some(controller), 1..) => vec![Event::CreateTokens {
                        card,
                        controller,
                        count: n,
                        tapped: *tapped,
                        attacking: attacks,
                        pt,
                        counters: enter_counters.clone().filter(|(_, n)| *n > 0),
                        created: Vec::new(),
                        copy: None,
                        plus: Vec::new(),
                    }],
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 114.1
            Verb::CreateEmblem { def, under } => {
                let e = match (self.db.token_id(def), player(self, under)) {
                    // 800.4d: not for a player who left.
                    (Some(card), Some(controller)) if self.state.player(controller).lost.is_none() => {
                        vec![Event::CreateEmblem { card, controller, created: Vec::new() }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 707.2, 111.10: tokens that are copies of an object: created from its copiable values.
            Verb::CreateTokenCopy { of, count, under, except, tapped, attacking, attacks } => {
                let n = ev(self, count).int().max(0) as u32;
                let source = ev(self, of).objects().first().copied().and_then(|o| self.copy_source(o));
                // 800.4b, 800.4d: not under the control of a player who left.
                let under = player(self, under).filter(|p| self.state.player(*p).lost.is_none());
                // 508.4, 110.5b: "tapped and attacking", as for other tokens.
                let fixed = attacks.as_ref().map(|a| ev(self, a));
                let attacks = match self.token_attacks(f, under, *attacking, n, fixed.as_ref()) {
                    Ok(a) => a,
                    Err(next) => return Some(*next),
                };
                let e = match (source, under, n) {
                    (Some(s), Some(controller), 1..) => {
                        let mut excepts = s.except;
                        if !except.is_empty() {
                            // 707.2: the amounts of its exceptions are fixed as it's created.
                            let fix = |e: &Expr| Expr::Int(ev(self, e).int());
                            let mods = except
                                .iter()
                                .map(|m| match m {
                                    tcg_ir::Mod::SetBasePt(p, t) => tcg_ir::Mod::SetBasePt(fix(p), fix(t)),
                                    _ => m.clone(),
                                })
                                .collect();
                            let card = self
                                .state
                                .object(ctx.this)
                                .map(|o| o.card)
                                .or_else(|| self.state.lki(ctx.this).map(|l| l.card));
                            excepts.push((mods, ctx.this, ctx.you, env.to_vec(), card));
                        }
                        let copy = (s.transformed || s.values.is_some() || !excepts.is_empty()).then(|| {
                            alloc::boxed::Box::new(crate::events::CopyOrigin {
                                transformed: s.transformed,
                                values: s.values,
                                except: excepts,
                            })
                        });
                        vec![Event::CreateTokens {
                            card: s.card,
                            controller,
                            count: n,
                            tapped: *tapped,
                            attacking: attacks,
                            pt: s.pt,
                            counters: None,
                            created: Vec::new(),
                            copy,
                            plus: Vec::new(),
                        }]
                    }
                    _ => Vec::new(),
                };
                (Cause::Effect, e, Capture::Moved)
            }
            // 122.1
            Verb::PutCounters { objs, kind, n, by } => {
                let by = by.as_ref().and_then(|p| ev(self, p).players().first().copied()).or(Some(f.ctx.you));
                let n = ev(self, n).int().max(0) as u32;
                let mut e: Vec<Event> = live(self, objs)
                    .into_iter()
                    .filter(|_| n > 0)
                    .map(|object| Event::PutCounters { object, kind: kind.clone(), amount: n, by })
                    .collect();
                if n > 0 {
                    e.extend(ev(self, objs).players().into_iter().map(|player| Event::PutPlayerCounters {
                        player,
                        kind: kind.clone(),
                        amount: n,
                        by,
                    }));
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 701.34a: one more of each kind already there, on each permanent and player.
            Verb::AddCounterOfEachKind(targets, by) => {
                let by = by.as_ref().and_then(|p| ev(self, p).players().first().copied()).or(Some(f.ctx.you));
                let mut e: Vec<Event> = Vec::new();
                for object in live(self, targets) {
                    let kinds: Vec<alloc::string::String> = self
                        .state
                        .object(object)
                        .map(|o| o.counters.iter().filter(|c| c.1 > 0).map(|c| c.0.clone()).collect())
                        .unwrap_or_default();
                    e.extend(kinds.into_iter().map(|kind| Event::PutCounters { object, kind, amount: 1, by }));
                }
                for player in ev(self, targets).players() {
                    let kinds: Vec<alloc::string::String> =
                        self.state.player(player).counters.iter().filter(|c| c.1 > 0).map(|c| c.0.clone()).collect();
                    e.extend(kinds.into_iter().map(|kind| Event::PutPlayerCounters { player, kind, amount: 1, by }));
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 122.8, 608.2h
            Verb::PutCountersOf { of, onto } => {
                let had = ev(self, of).objects().first().map(|&o| match self.state.object(o) {
                    Some(x) => x.counters.clone(),
                    None => self.state.lki(o).map(|l| l.counters.clone()).unwrap_or_default(),
                });
                let mut e = Vec::new();
                for object in live(self, onto) {
                    for (kind, amount) in had.iter().flatten().filter(|c| c.1 > 0).cloned() {
                        e.push(Event::PutCounters { object, kind, amount, by: Some(f.ctx.you) });
                    }
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 701.10e: put as many more as it has.
            Verb::DoubleCounters { objs, kind } => {
                let mut e = Vec::new();
                for object in live(self, objs) {
                    for (k, amount) in self.state.object(object).map(|o| o.counters.clone()).unwrap_or_default() {
                        if amount > 0 && (kind == "any" || *kind == k) {
                            e.push(Event::PutCounters { object, kind: k, amount, by: Some(f.ctx.you) });
                        }
                    }
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 725.1: exile every object on the stack, remove creatures from combat, then skip to
            // the cleanup step.
            Verb::EndTurn => {
                let mut e: Vec<Event> = self
                    .state
                    .stack()
                    .iter()
                    .rev()
                    .map(|&o| match self.state.stack_data(o).and_then(|d| d.ability) {
                        Some(_) => Event::AbilityRemoved { object: o },
                        None => mv(o, Zone::Exile, Place::Top, false, None),
                    })
                    .collect();
                if self.state.combat().is_some() {
                    e.push(Event::CombatEnded);
                }
                e.push(Event::EndTurn);
                (Cause::Effect, e, Capture::Moved)
            }
            Verb::ControlNextTurn(who) => (
                Cause::Effect,
                player(self, who)
                    .map(|p| Event::ControlPlayer { player: p, controller: ctx.you })
                    .into_iter()
                    .collect(),
                Capture::Moved,
            ),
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
            // 707.12: a copy of the card (as the object is now, or became, or last was), in exile
            // under your control.
            Verb::CopyCard(x) => {
                let card = ev(self, x).objects().first().and_then(|&o| self.state.card_of(o));
                (
                    Cause::Effect,
                    card.map(|card| Event::CopyCard { card, controller: ctx.you, copy: None }).into_iter().collect(),
                    Capture::Copied,
                )
            }
            Verb::CopySpell { spell, by } => {
                // 113.7a: or as it last existed on the stack (storm copies of a countered spell).
                let spell = ev(self, spell).objects().into_iter().find(|&o| {
                    on(self, o, Zone::Stack)
                        || (self.state.object(o).is_none() && self.state.lki(o).is_some_and(|l| l.spell.is_some()))
                });
                let controller = match by {
                    Some(p) => player(self, p).unwrap_or(ctx.you),
                    None => ctx.you,
                };
                (
                    Cause::Effect,
                    spell.map(|original| Event::CopySpell { original, controller, object: None }).into_iter().collect(),
                    Capture::Copied,
                )
            }
            // 115.7b: one target of the spell becomes this object (its changer chooses which), or,
            // with `all`, every target that can.
            Verb::Retarget { spell, to, all } => {
                let spell = ev(self, spell).objects().into_iter().find(|&o| on(self, o, Zone::Stack));
                let to = ev(self, to).objects().first().copied();
                let mut e = Vec::new();
                if let (Some(s), Some(to)) = (spell, to) {
                    let data = self.state.stack_data(s).cloned().unwrap_or_default();
                    let targets = data.targets.clone();
                    let slots = self.spell_targets(s);
                    let you = self.state.object(s).map_or(ctx.you, |o| o.controller);
                    let sctx = Ctx { this: data.ability.map_or(s, |(src, _)| src), you, it: None };
                    // 115.7: only to a legal target; a slot it can't be stays as it is.
                    let legal = |i: usize| {
                        slots.get(i).is_none_or(|t| {
                            crate::interp::target_candidates(self, sctx, &data.env, &t.from)
                                .contains(&crate::protocol::TargetChoice::Object(to))
                        })
                    };
                    // 115.7: any target, a player's included (found by XMage's Spellskite test: a
                    // Lightning Bolt aimed at a player wasn't redirected); 115.7a: to another target.
                    let new = crate::protocol::TargetChoice::Object(to);
                    let can: Vec<u16> = (0..targets.len())
                        .filter(|&i| targets[i].is_some_and(|t| t != new) && legal(i))
                        .map(|i| i as u16)
                        .collect();
                    if !*all && can.len() > 1 {
                        let targets = can.iter().filter_map(|&i| targets[i as usize]).collect();
                        let max = can.len() as u32 - 1;
                        f.wait = Some(Wait::Retarget { spell: s, to, slots: can });
                        let kind = DecisionKind::ChooseNumber { reason: Reason::ChangeTarget { targets }, min: 0, max };
                        return Some(Next::Ask(Frame::Program(f.clone()), ctx.you, kind));
                    }
                    e = self.retarget_events(s, to, &can);
                }
                (Cause::Effect, e, Capture::Moved)
            }
            // 500.8
            Verb::AddPhases(phases) => {
                (Cause::Effect, vec![Event::AddPhases { phases: phases.clone(), first: None }], Capture::Phase)
            }
            // 500.11
            Verb::SkipNextCombat(who) => (
                Cause::Effect,
                player(self, who).map(|p| Event::SkipCombat { player: p }).into_iter().collect(),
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
            // Play it without paying its mana cost: a land is played (305.1, 305.2: only with a land
            // play left on your turn), anything else is cast now (601.2b).
            Verb::PlayFree(x, spell) => {
                let card = ev(self, x).objects().first().copied().filter(|&o| self.state.object(o).is_some())?;
                // "Play" a card: any of its faces, the lands as lands (712.9). "Cast": never a land.
                let lands = if spell.is_none() { self.land_faces(ctx.you, card) } else { Vec::new() };
                let faces = self.castable_faces(ctx, &env, card, spell.as_ref());
                if let ([land], []) = (lands.as_slice(), faces.as_slice()) {
                    (Cause::PlayLand, vec![self.play_land(ctx.you, card, *land)], Capture::Moved)
                } else if !lands.is_empty() {
                    let labels = lands.iter().chain(&faces).map(|&x| self.face_name(card, x)).collect::<Vec<_>>();
                    let max = labels.len() as u32 - 1;
                    f.wait = Some(Wait::PlayFace { card, lands, casts: faces, capture });
                    let kind = DecisionKind::ChooseNumber { reason: Reason::Options { labels }, min: 0, max };
                    return Some(Next::Ask(Frame::Program(f.clone()), ctx.you, kind));
                } else if faces.is_empty() {
                    if let Some(b) = capture {
                        f.env[b as usize] = Value::Objects(Vec::new());
                    }
                    return None;
                } else {
                    return Some(self.cast_free(f, card, faces, capture));
                }
            }
            // 608.2g: cast it now for the given cost (not a land; "can't cast" applies, 101.2).
            Verb::CastPaying(x, cost, spell) => {
                let card = ev(self, x).objects().first().copied().filter(|&o| self.state.object(o).is_some())?;
                let faces = self.castable_faces(ctx, &env, card, spell.as_ref());
                if faces.is_empty() {
                    if let Some(b) = capture {
                        f.env[b as usize] = Value::Objects(Vec::new());
                    }
                    return None;
                }
                // A mana part given by an expression (a keyword's cost parameter) is fixed now,
                // into the cost's mana (601.2f).
                let mut cost = cost.clone();
                // A whole cost given by a keyword's cost parameter (702.35a madness—[cost]): its
                // mana and parts (its bindings are its own definition's, not this program's).
                if let [tcg_ir::CostPart::Given(e)] = cost.parts.as_slice() {
                    cost = match ev(self, e) {
                        Value::Cost(c) => tcg_ir::Cost { mana: c.mana, parts: tcg_ir::unbound(&c.parts) },
                        _ => tcg_ir::Cost::default(),
                    };
                }
                let mut mana = cost.mana.unwrap_or_default();
                cost.parts.retain(|part| match part {
                    tcg_ir::CostPart::Mana(e) => match ev(self, e) {
                        Value::Mana(m) => {
                            mana.add(&m);
                            false
                        }
                        _ => true,
                    },
                    _ => true,
                });
                cost.mana = Some(mana);
                let cast = self.begin_cast_paying(ctx.you, card, cost, faces);
                if let Some(b) = capture {
                    f.wait = Some(Wait::Child {
                        bind: b,
                        kind: Capture::Cast,
                        log_from: self.state.log().len(),
                        of: Acted::default(),
                    });
                }
                return Some(Next::Call(Frame::Program(f.clone()), cast));
            }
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
            Verb::ExileUntil(x) => {
                let here = self.state.object(ctx.this).is_some_and(|o| o.zone == Zone::Battlefield);
                let objs = if here { live(self, x) } else { Vec::new() };
                (
                    Cause::Exile,
                    objs.into_iter().map(|o| mv(o, Zone::Exile, Place::Top, false, None)).collect(),
                    Capture::Link(ctx.this),
                )
            }
            Verb::RemoveFromCombat(x) => (
                Cause::Effect,
                live(self, x).into_iter().map(|object| Event::RemovedFromCombat { object }).collect(),
                Capture::Moved,
            ),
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
            Verb::AddMana { who, mana, times, only, rider, until, when_spent } => {
                let until = *until;
                let p = player(self, who)?;
                let k = times.as_ref().map_or(1, |t| ev(self, t).int().max(0) as u32);
                // (A rider or a when-spent ability alone is a restriction to anything, carrying it.)
                let only = match (only, rider.is_some() || when_spent.is_some()) {
                    (None, true) => Some(tcg_ir::Pred::Any),
                    (o, _) => o.clone(),
                };
                let restriction = only.as_ref().map(|o| crate::state::Restriction {
                    only: o.clone(),
                    this: ctx.this,
                    you: ctx.you,
                    rider: rider.clone(),
                    when_spent: when_spent.clone().map(|w| (w, env.clone())),
                });
                match mana {
                    ManaSpec::Exactly(c) => {
                        // 106.3: tagged with what produced it; 106.6: restricted when the ability says.
                        let source = self.mana_source(ctx.this);
                        let only = restriction.clone();
                        let add = |color: u8, amount: u32| Event::AddMana {
                            player: p,
                            color,
                            amount,
                            source: source.clone(),
                            only: only.clone(),
                            until,
                        };
                        let mut e: Vec<Event> = c
                            .colored
                            .iter()
                            .enumerate()
                            .filter(|(_, n)| **n * k > 0)
                            .map(|(i, n)| add(i as u8, *n * k))
                            .collect();
                        if c.generic > 0 && k > 0 {
                            e.push(add(5, c.generic * k));
                        }
                        (f.mana_cause.unwrap_or(Cause::Effect), e, Capture::Moved)
                    }
                    // "Add N mana of any one color": one color chosen, all N of it (none for 0).
                    ManaSpec::OneOf(_) if k == 0 => (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved),
                    ManaSpec::OneOf(colors) => {
                        f.wait =
                            Some(Wait::Color { who: p, colors: colors.clone(), amount: k, only: restriction, until });
                        return Some(self.ask_wait(f));
                    }
                    // 106.7: a type that one of them could produce; none if there is none (106.5).
                    ManaSpec::CouldProduce { of, colors } => {
                        let mask = self.could_produce(&ev(self, of).objects(), *colors);
                        let colors: Vec<u8> = (0..6u8).filter(|c| mask & (1 << c) != 0).collect();
                        if colors.is_empty() || k == 0 {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                    // "Of any color among [objects]": a color they have; none if they have none.
                    ManaSpec::ColorsOf(of) => {
                        let mask = self.colors_of_mask(ctx, &env, of);
                        let colors: Vec<u8> = (0..5u8).filter(|c| mask & (1 << c) != 0).collect();
                        if colors.is_empty() || k == 0 {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                    // One mana of a color among these (a symbol's, or an index computed).
                    ManaSpec::Colors(args) => {
                        let mut colors: Vec<u8> = args
                            .iter()
                            .filter_map(|a| match ev(self, a) {
                                Value::Int(i) if (0..6).contains(&i) => Some(i as u8),
                                Value::Mana(m) => (0..5u8)
                                    .find(|&c| m.colored[c as usize] > 0)
                                    .or_else(|| (m.generic > 0 || m.colorless > 0).then_some(5)),
                                _ => None,
                            })
                            .collect();
                        colors.sort();
                        colors.dedup();
                        if colors.is_empty() || k == 0 {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else if let [c] = colors[..] {
                            let source = self.mana_source(ctx.this);
                            let e = alloc::vec![Event::AddMana {
                                player: p,
                                color: c,
                                amount: k,
                                source,
                                only: restriction,
                                until,
                            }];
                            (f.mana_cause.unwrap_or(Cause::Effect), e, Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                    // "Any type that land produced": what its latest tap for mana added (the mana
                    // ability's own mana, not triggered mana; 106.1b: colorless is a type).
                    ManaSpec::TappedFor(of) => {
                        let colors = ev(self, of).objects().first().map_or(Vec::new(), |&o| self.tapped_for(o));
                        if colors.is_empty() || k == 0 {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                    // 903.4, 903.4f: a color of the commanders' identity; none without one.
                    ManaSpec::Identity(_) if k == 0 => {
                        (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                    }
                    ManaSpec::Identity(who) => {
                        let bits = self.commander_identity(&ev(self, who).players());
                        let colors: Vec<u8> = (0..5u8).filter(|c| bits & (1 << c) != 0).collect();
                        if colors.is_empty() {
                            (f.mana_cause.unwrap_or(Cause::Effect), Vec::new(), Capture::Moved)
                        } else {
                            f.wait = Some(Wait::Color { who: p, colors, amount: k, only: restriction, until });
                            return Some(self.ask_wait(f));
                        }
                    }
                }
            }
        };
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
