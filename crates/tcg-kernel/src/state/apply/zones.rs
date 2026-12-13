//! Applying events: Zones: moves, draws, shuffles, phasing, leaving the game.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_zones(&mut self, db: &CardDb, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::Shuffle { player } => {
                let p = &mut self.core.players[player.0 as usize];
                self.core.rng.shuffle(&mut p.library);
                for id in p.library.clone() {
                    if let Some(o) = self.core.objects.get_mut(id.0) {
                        o.known_to = PlayerSet::EMPTY; // library order is never known (P8)
                    }
                }
            }
            Event::Draw { player, card } => {
                let pl = &mut self.core.players[player.0 as usize];
                match pl.library.last().copied() {
                    None => pl.drew_from_empty = true,
                    Some(top) => {
                        let new = self.relocate(top, Zone::Hand, Position::Top, false, None)?;
                        *card = Some(new);
                        self.core.drawn_this_turn.push(new);
                        visibility = Visibility::Private {
                            to: PlayerSet::only(*player),
                            redacted: alloc::boxed::Box::new(Event::Draw { player: *player, card: None }),
                        };
                    }
                }
            }
            Event::Move { object, card, from, to, position, tapped, controller, new } => {
                let o = self.core.objects.get(object.0).expect("proposed move of a live object");
                // 610.3: a linked object that moves is no longer linked; nor is a leaving source's.
                let gone = *object;
                self.core.links.retain(|(_, x, _)| *x != gone);
                // 702.99c: encoded only while the card stays in exile and the creature on the battlefield.
                self.core.encoded.retain(|&(c, on)| c != gone && on != gone);
                *card = Some(o.card);
                *from = o.zone;
                // 716.3d: an Adventure that resolves is exiled, and its controller may cast it.
                let adventure = (*from == Zone::Stack
                    && *to == Zone::Exile
                    && env.cause == Cause::Resolve
                    && self.stack_data(*object).is_some_and(|d| d.adventure))
                .then_some(o.controller);
                let gone_from_exile = *from == Zone::Exile;
                // 406.3: what was face down in exile and goes to a hidden zone was never shown.
                let unseen = (gone_from_exile && o.face_down && !to.is_public()).then_some(o.known_to);
                // 903.8: a commander cast from the command zone: its tax, and one more cast.
                let commander_cast = (*from == Zone::Command && *to == Zone::Stack && env.cause == Cause::Cast)
                    .then_some(o.instance)
                    .filter(|i| self.core.commanders.iter().any(|(x, _)| x == i));
                let moved = self.relocate(*object, *to, *position, *tapped, *controller)?;
                if let Some(p) = adventure {
                    self.core.adventures.push((moved, p));
                }
                if let Some(i) = commander_cast {
                    let n = match self.core.commander_casts.iter_mut().find(|(x, _)| *x == i) {
                        Some((_, n)) => {
                            *n += 1;
                            *n - 1
                        }
                        None => {
                            self.core.commander_casts.push((i, 1));
                            0
                        }
                    };
                    self.stack_data_mut(moved).tax = 2 * n;
                }
                if gone_from_exile {
                    self.core.adventures.retain(|(x, _)| x != object);
                }
                self.core.commander_stays.retain(|x| x != object);
                *new = Some(moved);
                self.core.successors.push((*object, moved));
                // 712.11a: put onto the battlefield transformed (a card with a back face only).
                if self.core.enter_transformed.contains(object) {
                    self.core.enter_transformed.retain(|x| x != object);
                    if *to == Zone::Battlefield
                        && db.def(*card.as_ref().expect("set above")).back.is_some()
                        && let Some(n) = self.core.objects.get_mut(moved.0)
                    {
                        n.transformed = true;
                    }
                }
                // 702.167c: returned by a craft ability, the permanent was crafted with the materials.
                if let Some(i) = self.core.crafting.iter().position(|(x, _)| x == object) {
                    let (_, materials) = self.core.crafting.remove(i);
                    if *to == Zone::Battlefield {
                        self.core.crafted_with.extend(materials.into_iter().map(|m| (moved, m)));
                    }
                }
                // 614.12a: what was chosen or set up as it entered belongs to the permanent.
                let old = *object;
                if *to == Zone::Battlefield {
                    // … a delayed trigger its own ability set up too ("sacrifice the permanent this
                    // spell becomes", 702.152a).
                    for d in self.core.delayed.iter_mut().filter(|d| d.source == old) {
                        d.source = moved;
                        for v in d.env.iter_mut().filter(|v| **v == Value::Object(old)) {
                            *v = Value::Object(moved);
                        }
                    }
                    for m in &mut self.core.memory {
                        if m.0 == old {
                            m.0 = moved;
                        }
                    }
                    // What it linked as it entered (607) stays linked to the permanent.
                    for l in &mut self.core.links {
                        if l.0 == old {
                            l.0 = moved;
                        }
                    }
                    // 613.7b: an effect that begins as the permanent enters is later than the
                    // permanent's own abilities. (Copy effects keep their order, 707.9e.)
                    let copies = |e: &RecordedEffect| {
                        e.rules.iter().any(|r| {
                            matches!(r, tcg_ir::Rule::Affect { mods, .. }
                                if mods.iter().any(|m| matches!(m, tcg_ir::Mod::CopyOf(..))))
                        })
                    };
                    let later = self.core.effects.iter().any(|e| e.follows == Some(old) && !copies(e));
                    let began = if later { self.timestamp() } else { 0 };
                    for e in &mut self.core.effects {
                        // Created as it entered, by another source (Essence of the Wild): the
                        // effect still applies to the permanent it became.
                        if e.follows == Some(old) {
                            if !copies(e) {
                                e.timestamp = began;
                            }
                            e.follows = Some(moved);
                            for set in &mut e.sets {
                                for x in set.iter_mut() {
                                    if *x == old {
                                        *x = moved;
                                    }
                                }
                            }
                            for g in &mut e.grant_args {
                                if g.2 == old {
                                    g.2 = moved;
                                }
                            }
                        }
                        if e.ctx.this == old {
                            e.ctx.this = moved;
                            for set in &mut e.sets {
                                for x in set.iter_mut() {
                                    if *x == old {
                                        *x = moved;
                                    }
                                }
                            }
                        }
                    }
                } else {
                    self.core.memory.retain(|(o, _)| *o != old);
                }
                // 400.7: the new object remembers no mode its abilities chose (Silent Hallcreeper's ruling).
                self.core.modes_chosen.retain(|(o, ..)| *o != old);
                let owner = self.core.objects.get(moved.0).map(|o| o.owner).unwrap_or(PlayerId(0));
                // 305.2: the land play counts for the player who played it (its controller now).
                if let Cause::PlayLand = env.cause {
                    let player = self.core.objects.get(moved.0).map_or(owner, |o| o.controller);
                    self.core.players[player.0 as usize].lands_played += 1;
                }
                // 708.5: a card that stays face down (cast or put onto the battlefield face down) is
                // known only to whom it was; the others see the move without the card.
                let down = self.core.objects.get(moved.0).is_some_and(|o| o.face_down);
                if (!from.is_public() && !to.is_public()) || down {
                    hidden_move = Some(PlayerSet::only(owner));
                } else if let Some(knew) = unseen {
                    // In a hand, its owner sees it.
                    let sees = if *to == Zone::Hand { PlayerSet::only(owner) } else { PlayerSet::EMPTY };
                    hidden_move = Some(PlayerSet(knew.0 | sees.0));
                }
            }
            Event::Mulligan { player, count } => self.core.players[player.0 as usize].mulligans = *count,
            Event::RandomObjects { among, count, chosen } => {
                let mut pool = among.clone();
                chosen.clear();
                while chosen.len() < *count as usize && !pool.is_empty() {
                    let i = self.core.rng.below(pool.len() as u64) as usize;
                    chosen.push(pool.remove(i));
                }
                // 701.24a, 406.3: an order or a choice among hidden cards is no one's to see (a random
                // discard shows its card as it is discarded).
                let hidden =
                    |o: &ObjectId| self.core.objects.get(o.0).is_some_and(|x| !x.zone.is_public() || x.face_down);
                if among.iter().any(hidden) {
                    let redacted = Event::RandomObjects { among: among.clone(), count: *count, chosen: Vec::new() };
                    visibility =
                        Visibility::Private { to: PlayerSet::EMPTY, redacted: alloc::boxed::Box::new(redacted) };
                }
            }
            Event::Reveal { objects, to } => {
                for o in objects {
                    if let Some(x) = self.core.objects.get_mut(o.0) {
                        x.known_to = PlayerSet(x.known_to.0 | to.0);
                    }
                }
            }
            Event::PhaseOut { object, with } => {
                self.core.battlefield.retain(|x| x != object);
                self.core.phased.push(*object);
                // 506.4, 702.26b
                self.remove_from_combat(*object);
                if let Some(host) = with {
                    self.core.phased_with.push((*object, *host));
                }
            }
            Event::PhaseIn { object } => {
                self.core.phased.retain(|x| x != object);
                self.core.phased_with.retain(|(x, _)| x != object);
                self.core.battlefield.push(*object);
            }
            // 704.5d, 111.7: a token that left the battlefield ceases to exist.
            Event::CeaseToExist { object } => {
                if let Some(o) = self.core.objects.remove(object.0) {
                    let owner = o.owner.0 as usize;
                    let list = match o.zone {
                        Zone::Library => &mut self.core.players[owner].library,
                        Zone::Hand => &mut self.core.players[owner].hand,
                        Zone::Graveyard => &mut self.core.players[owner].graveyard,
                        Zone::Battlefield => &mut self.core.battlefield,
                        Zone::Exile => &mut self.core.exile,
                        Zone::Stack => &mut self.core.stack,
                        Zone::Command => &mut self.core.command,
                        Zone::Staging => &mut self.core.staging,
                    };
                    list.retain(|x| x != object);
                }
            }
            // 800.4a: out of the game, with no successor (outside the game is not a zone, 400.11).
            Event::LeftGame { object, card, from } => {
                let o = self.core.objects.get(object.0).expect("an object that leaves the game");
                *card = Some(o.card);
                *from = o.zone;
                let (owner, physical) = (o.owner, o.instance != NO_INSTANCE && !o.token && !o.emblem);
                let gone = *object;
                // 610.3: what it exiled until it leaves stays linked (it returns, 800.4a then
                // 610.3); links to it as the exiled object end.
                self.core.links.retain(|(_, x, _)| *x != gone);
                self.core.encoded.retain(|&(c, on)| c != gone && on != gone);
                self.core.memory.retain(|(x, _)| *x != gone);
                self.core.modes_chosen.retain(|(x, ..)| *x != gone);
                self.core.phased.retain(|&x| x != gone);
                // 702.26k: what phased out with it then phases in by itself.
                self.core.phased_with.retain(|&(x, host)| x != gone && host != gone);
                self.core.stack_data.retain(|(x, _)| *x != gone);
                let list = match *from {
                    Zone::Library => &mut self.core.players[owner.0 as usize].library,
                    Zone::Hand => &mut self.core.players[owner.0 as usize].hand,
                    Zone::Graveyard => &mut self.core.players[owner.0 as usize].graveyard,
                    Zone::Battlefield => &mut self.core.battlefield,
                    Zone::Exile => &mut self.core.exile,
                    Zone::Stack => &mut self.core.stack,
                    Zone::Command => &mut self.core.command,
                    Zone::Staging => &mut self.core.staging,
                };
                list.retain(|&x| x != gone);
                self.core.objects.remove(gone.0);
                if physical {
                    self.core.left_game += 1;
                }
                if !from.is_public() {
                    hidden_move = Some(PlayerSet::only(owner));
                }
            }
            _ => unreachable!("not an event of zones"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
