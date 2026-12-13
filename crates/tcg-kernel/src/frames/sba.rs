//! State-based actions (704) and the end of the game (104).

use super::*;

impl Game {
    /// 704.3: every state-based action that applies, with its cause (704.5g destroys).
    pub(crate) fn sba_events(&self) -> Vec<(Cause, Event)> {
        let mut out = Vec::new();
        for p in self.state.turn_order_from(self.state.active()) {
            let pl = self.state.player(p);
            // 101.2: a player who can't lose isn't made to by a state-based action (Platinum Angel).
            if self.cant_lose(p) {
                continue;
            }
            let poison = pl.counters.iter().find(|(k, _)| k == "poison").map_or(0, |c| c.1);
            if pl.life <= 0 {
                out.push((Cause::Sba, Event::LoseGame { player: p, reason: LossReason::Life }));
            } else if pl.drew_from_empty {
                out.push((Cause::Sba, Event::LoseGame { player: p, reason: LossReason::EmptyLibrary }));
            } else if poison >= 10 {
                // 704.5c
                out.push((Cause::Sba, Event::LoseGame { player: p, reason: LossReason::Poison }));
            } else if let Some(n) = self.setup().options.commander.and_then(|c| c.commander_damage)
                && self.state.commander_damage().iter().any(|(_, q, d)| *q == p && *d >= n)
            {
                // 704.6c, 903.10a: 21 or more combat damage from the same commander.
                out.push((Cause::Sba, Event::LoseGame { player: p, reason: LossReason::CommanderDamage }));
            }
        }
        // 702.95e: a pair that stopped holding is broken for good (control changed, one left or
        // stopped being a creature), even if that is later undone.
        for (a, _, _) in self.state.pairs() {
            if self.paired_with(*a).is_none() {
                out.push((Cause::Sba, Event::Unpair { a: *a }));
            }
        }
        // 704.5d: a token in a zone other than the battlefield ceases to exist.
        let mut elsewhere: Vec<ObjectId> = self.state.exile().to_vec();
        for p in 0..self.state.players() {
            let pl = self.state.player(PlayerId(p));
            elsewhere.extend(pl.hand.iter().chain(&pl.graveyard).chain(&pl.library));
        }
        for id in elsewhere {
            // 723.3c: a prepare spell's copy stays in exile while its permanent is on the
            // battlefield and prepared (an exception to 704.5e).
            if self.prepare_caster(id).is_some() {
                continue;
            }
            if self.state.object(id).is_some_and(|o| o.token) {
                out.push((Cause::Sba, Event::CeaseToExist { object: id }));
            }
        }
        // 704.5q: a permanent with both +1/+1 and -1/-1 counters loses N of each, N the smaller.
        for &id in self.state.battlefield() {
            let n = self.counters_on(id, "+1/+1").min(self.counters_on(id, "-1/-1"));
            if n > 0 {
                for kind in ["+1/+1", "-1/-1"] {
                    out.push((
                        Cause::Sba,
                        Event::RemoveCounters { object: id, kind: alloc::string::String::from(kind), amount: n },
                    ));
                }
            }
        }
        // 704.5n: an Equipment attached illegally, or to nothing that's still there, becomes
        // unattached (it stays on the battlefield).
        for &id in self.state.battlefield() {
            let Some(to) = self.state.object(id).and_then(|o| o.attached) else { continue };
            let equipment = self.chars(id).is_some_and(|c| c.subtypes.iter().any(|s| s == "equipment"));
            let creature = self.chars(id).is_some_and(|c| c.is(CardType::Creature));
            if equipment && !creature && !self.attachment_legal(id, to) {
                out.push((Cause::Sba, Event::Unattach { object: id, from: to }));
            }
        }
        // 704.5p, 303.4d: a creature attached to something becomes unattached (an Aura that is also a
        // creature then goes to the graveyard, 704.5m; a bestowed one ceases to be bestowed,
        // 702.103f), and so does what is no Aura, Equipment or Fortification (an Equipment that Song of
        // the Dryads made a Forest; found by a blind conversion).
        for &id in self.state.battlefield() {
            if let Some(from) = self.state.object(id).and_then(|o| o.attached)
                && self.chars(id).is_some_and(|c| {
                    c.is(CardType::Creature)
                        || !c.subtypes.iter().any(|s| matches!(s.as_str(), "aura" | "equipment" | "fortification"))
                })
            {
                out.push((Cause::Sba, Event::Unattach { object: id, from }));
            }
        }
        // 704.5i: a planeswalker with loyalty 0.
        for &id in self.state.battlefield() {
            if self.chars(id).is_some_and(|c| c.is(CardType::Planeswalker)) && self.counters_on(id, "loyalty") == 0 {
                out.push((Cause::Sba, move_to(id, Zone::Graveyard, Position::Top)));
            }
        }
        // 704.5s, 715.4: a Saga with chapter abilities whose lore counters reach its final
        // chapter number (715.2d), unless it is the source of a chapter ability that has
        // triggered but not yet left the stack, is sacrificed by its controller.
        for &id in self.state.battlefield() {
            let Some(last) = self.chapters(id).into_iter().max() else { continue };
            if !self.chars(id).is_some_and(|c| c.subtypes.iter().any(|s| s == "saga"))
                || self.counters_on(id, "lore") < last
            {
                continue;
            }
            let chapter = |card: crate::db::CardId, ability: u16| {
                ability != u16::MAX
                    && matches!(self.db.def(card).abilities.get(ability as usize).map(|a| a.unhidden()),
                        Some(tcg_ir::Ability::Triggered { opts, .. }) if opts.chapter.is_some())
            };
            let waiting = self.state.triggers().iter().any(|t| t.source == id && chapter(t.card, t.ability));
            // The ability's index is into the card it came from, which the ability object carries
            // (`AbilityOnStack`): for a transformed permanent that is its back face's definition,
            // not the source object's card (the front face).
            let on_stack = self.state.stack().iter().any(|&s| {
                self.state
                    .stack_data(s)
                    .and_then(|d| d.ability)
                    .is_some_and(|(src, ab)| src == id && self.state.object(s).is_some_and(|o| chapter(o.card, ab)))
            });
            if !waiting && !on_stack {
                out.push((Cause::Sacrifice, move_to(id, Zone::Graveyard, Position::Top)));
            }
        }
        // 704.5m: an Aura attached to nothing, or to an illegal object or player.
        for &id in self.state.battlefield() {
            let Some(o) = self.state.object(id) else { continue };
            // (One that isn't an Aura any more is none of this rule's: 704.5p.)
            if !o.bestowed
                && !self.chars(id).is_some_and(|c| c.subtypes.iter().any(|s| s == "aura") || c.is(CardType::Creature))
            {
                continue;
            }
            // (707.2: of what became a copy of an Aura, the copied card's enchant ability.)
            let card = self.copied_card(id);
            if let Some(set) = self.enchant_players(card) {
                let ctx = crate::interp::Ctx { this: id, you: self.controller(id), it: None };
                // 702.16j: nor to a player with protection from everything.
                let ok = o.attached_player.is_some_and(|p| {
                    self.state.player(p).lost.is_none()
                        && self.eval(ctx, &[], &set).players().contains(&p)
                        && !self.protected(p)
                });
                if !ok {
                    out.push((Cause::Sba, move_to(id, Zone::Graveyard, Position::Top)));
                }
                continue;
            }
            let Some(pred) = self.db.def(card).abilities.iter().find_map(|a| match a {
                tcg_ir::Ability::Enchant(p) => Some(p.clone()),
                _ => None,
            }) else {
                continue;
            };
            let ctx = crate::interp::Ctx { this: id, you: self.controller(id), it: None };
            let ok = o.attached.is_some_and(|t| {
                self.state.object(t).is_some_and(|x| x.zone == Zone::Battlefield)
                    && self.matches(ctx, &[], t, &pred)
                    // 702.16c: nor to something with protection from it.
                    && self.attachment_legal(id, t)
            });
            // 702.103f: a bestowed Aura becomes unattached and ceases to be bestowed instead.
            if o.attached.is_some() && self.chars(id).is_some_and(|c| c.is(CardType::Creature)) {
                continue; // 303.4d: it becomes unattached first (above).
            }
            if !ok && o.bestowed {
                out.push((
                    Cause::Sba,
                    match o.attached {
                        Some(from) => Event::Unattach { object: id, from },
                        None => Event::Bestowed { object: id, on: false },
                    },
                ));
            } else if !ok {
                out.push((Cause::Sba, move_to(id, Zone::Graveyard, Position::Top)));
            }
        }
        for (id, c) in self.creatures() {
            let toughness = c.toughness.unwrap_or(0);
            let damage = self.state.object(id).map_or(0, |o| o.damage);
            if toughness <= 0 {
                // 704.5f: put into its owner's graveyard (not destroyed: regeneration can't help).
                out.push((Cause::Sba, move_to(id, Zone::Graveyard, Position::Top)));
            } else if ((damage > 0 && i64::from(damage) >= i64::from(toughness))
                || self.state.object(id).is_some_and(|o| o.deathtouched))
                && !self.has_mod(id, &Mod::Indestructible)
            {
                // 704.5g lethal damage, 704.5h damage from a deathtouch source: destroyed (701.8;
                // regeneration can replace it).
                out.push((Cause::DestroyForDamage, move_to(id, Zone::Graveyard, Position::Top)));
            }
        }
        out
    }

    /// 104.2a, 104.4a: the game ends as soon as at most one player remains.
    pub(crate) fn check_game_over(&mut self) {
        if self.state.outcome().is_some() {
            return;
        }
        let alive = self.state.turn_order_from(PlayerId(0));
        let outcome = match alive.as_slice() {
            [] => Outcome::Draw,
            [winner] => Outcome::Win(*winner),
            _ => return,
        };
        let batch = self.state.new_batch();
        let env = self.state.envelope(batch, Cause::Procedure, Event::GameOver { outcome });
        let _ = self.state.apply(&self.db, env);
    }

    /// Whether an object has this legality modification.
    pub(crate) fn has_mod(&self, id: ObjectId, m: &Mod) -> bool {
        self.legal_mods(Subject::Object(id)).iter().any(|(x, _)| x == m)
    }

    /// 704.5j: a player controlling two or more legendary permanents with the same name.
    pub(crate) fn legend_violation(&self) -> Option<(PlayerId, Vec<ObjectId>)> {
        let legends: Vec<(ObjectId, alloc::sync::Arc<crate::chars::Chars>)> = self
            .state
            .battlefield()
            .iter()
            .filter_map(|&o| {
                self.chars(o).filter(|c| c.supertypes.contains(&tcg_ir::Supertype::Legendary)).map(|c| (o, c))
            })
            .collect();
        for (i, (_, a)) in legends.iter().enumerate() {
            let same: Vec<ObjectId> = legends[i..]
                .iter()
                .filter(|(_, b)| b.name == a.name && b.controller == a.controller)
                .map(|(o, _)| *o)
                .collect();
            if same.len() > 1 {
                return Some((a.controller, same));
            }
        }
        None
    }
}
