//! Predicates (arch: engine.interp.predicates): whether an object or player matches a `Pred`, now or through a given view
//! of characteristics; and turn-history patterns counted against the log (`this-turn`, 608.2i).

use super::expressions::names_of;
use super::*;
use crate::invariants::Why;

impl Game {
    pub(crate) fn matches(&self, ctx: Ctx, env: &[Value], id: ObjectId, p: &Pred) -> bool {
        self.matches_in(&|o| self.chars(o), ctx, env, id, p)
    }

    pub(crate) fn matches_in(
        &self,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
        ctx: Ctx,
        env: &[Value],
        id: ObjectId,
        p: &Pred,
    ) -> bool {
        let Some(c) = cv(id) else { return false };
        let ev = |x: &Expr| self.eval_in(cv, ctx, env, x);
        // A comparison's number: `it` is the object checked, unless an `affect` has set it ("toughness greater than
        // its power"; the compiler reads it by the same rule).
        let of_it = |x: &Expr| self.eval_in(cv, Ctx { it: ctx.it.or(Some(id)), ..ctx }, env, x).int();
        // 608.2h: an object that left, as it last existed.
        let last = |x: ObjectId| cv(x).or_else(|| self.state.lki(x).map(|l| l.chars.clone()));
        match p {
            Pred::Any => true,
            // 903.3: the designation is the card's, so a permanent that has left (sacrificed, "if
            // the sacrificed permanent was a commander") is read through the card it became
            // (census c6: Tevesh Szat).
            Pred::Commander => {
                let mut o = Some(id);
                let mut hops = 0;
                while let Some(x) = o {
                    if self.state.commander_of(x).is_some() {
                        break;
                    }
                    o = if self.state.object(x).is_none() && hops < 4 {
                        self.state.follow(x, Why::CardIdentity)
                    } else {
                        None
                    };
                    hops += 1;
                }
                o.is_some()
            }
            Pred::ArrivedThisTurn { from, discarded } => {
                let log = self.state.log();
                let start =
                    log.iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
                log[start..].iter().filter(|e| !e.undone).any(|e| match &e.env.event {
                    Event::Move { new: Some(n), from: z, .. } if *n == id => {
                        from.is_none_or(|f| crate::interp::zone_of(f) == *z) && (!discarded || e.env.cause.is_discard())
                    }
                    // 111.1: a token created this turn entered the battlefield from no zone.
                    Event::CreateTokens { created, .. } => from.is_none() && !discarded && created.contains(&id),
                    _ => false,
                })
            }
            Pred::Param(x) => match ev(x) {
                Value::Pred(q) => self.matches_in(cv, ctx, env, id, &q),
                _ => false,
            },
            Pred::Type(t) => c.is(*t),
            Pred::Supertype(s) => c.supertypes.contains(s),
            Pred::Subtype(s) => c.subtypes.contains(s),
            Pred::ControlledBy(pl) => ev(pl).players().contains(&c.controller),
            // 301.5a; for an object that left the battlefield, what was attached to it then
            // (608.2h).
            // An attachment that left, what it was attached to then (608.2h).
            Pred::AttachedTo(o) if matches!(ev(o), Value::Player(_) | Value::Players(_)) => {
                let ps = ev(o).players();
                match self.state.object(id) {
                    Some(x) => x.attached_player,
                    None => self.state.lki(id).and_then(|l| l.attached_player),
                }
                .is_some_and(|p| ps.contains(&p))
            }
            Pred::AttachedTo(o) => ev(o).objects().into_iter().any(|a| {
                let gone = self.state.object(a).is_none_or(|x| x.zone != Zone::Battlefield);
                if gone {
                    self.state.lki(a).is_some_and(|l| l.attachments.contains(&id))
                } else {
                    match self.state.object(id) {
                        Some(x) => x.attached == Some(a),
                        None => self.state.lki(id).is_some_and(|l| l.attached_to == Some(a)),
                    }
                }
            }),
            // 608.2h: an object that left is read as it last existed (its LKI): "whenever a
            // nontoken creature you own dies" (firing coverage found these read only the live
            // object, so they were false, or for `token` wrongly true, for anything that left).
            Pred::OwnedBy(pl) => {
                let owner = match self.state.object(id) {
                    Some(o) => Some(o.owner),
                    None => self.state.lki(id).map(|l| l.owner).or_else(|| self.state.witnessed(id).map(|w| w.owner)),
                };
                owner.is_some_and(|o| ev(pl).players().contains(&o))
            }
            Pred::Tapped => match self.state.object(id) {
                Some(o) => o.tapped,
                None => self.state.lki(id).is_some_and(|l| l.tapped),
            },
            Pred::FaceDown => match self.state.object(id) {
                // (Or about to be cast face down: the cost of the spell it would be, 601.2f.)
                Some(o) => o.face_down || (self.casting_probe.get() == Some(id) && self.probe_down.get().is_some()),
                None => self.state.lki(id).is_some_and(|l| l.face_down),
            },
            Pred::PhyrexianMana => cv(id).and_then(|c| c.mana_cost).is_some_and(|m| m.phyrexian != [0; 5]),
            // 111.1; a token that left the battlefield is still an object (in its new zone) until
            // 704.5d makes it cease to exist, which is when leave triggers have been matched.
            Pred::Token => match self.state.object(id) {
                Some(o) => o.token,
                None => match self.state.lki(id) {
                    Some(l) => l.token,
                    None => self.state.witnessed(id).is_some_and(|w| w.token),
                },
            },
            // 701.27h: a permanent with its back face up; one that left, as it last existed there (608.2h).
            Pred::Transformed => match self.state.object(id) {
                // (614.12: one entering is judged as on the battlefield.)
                Some(o) => o.transformed && (o.zone == Zone::Battlefield || self.hypothetical.get() == Some(id)),
                None => self.state.lki(id).is_some_and(|l| l.transformed && l.zone == Zone::Battlefield),
            },
            Pred::Prepared => self.state.prepared(id),
            Pred::Paired => self.paired_with_by(id, &cv).is_some(),
            Pred::Saddled => self.state.saddled(id),
            Pred::ControlSinceLastUpkeep(pl) => match ev(pl).players().first() {
                Some(&p) => c.controller == p && self.state.came_under_control_since_last_upkeep(id, p),
                None => false,
            },
            Pred::Plotted => self.state.plotted(id).is_some(),
            Pred::Warped => self.state.warped(id).is_some(),
            Pred::Designated(n) => self.state.designation(id, n).is_some(),
            Pred::Foretold => self.state.foretold(id).is_some(),
            Pred::CastVia(l) => {
                self.state.cast_via(id) == Some(l.as_str())
                    || self.state.paid_optional(id, l)
                    || self.state.cast_under(id, l)
                    || self.optional_probe.borrow().as_ref().is_some_and(|(o, ls)| *o == id && ls.contains(l))
            }
            // A card judged as the spell it would become (the casting probe) would be cast from
            // the zone it is in (Savvy Trader's "spells you cast from anywhere other than your
            // hand" isn't a reduction for a card in hand).
            Pred::CastFrom(z) => {
                let zone = self.cast_zone(id).or_else(|| {
                    (self.casting_probe.get() == Some(id)).then(|| self.state.object(id).map(|o| o.zone)).flatten()
                });
                zone == Some(crate::interp::zone_of(*z))
            }
            Pred::Untapped => match self.state.object(id) {
                Some(o) => !o.tapped,
                None => self.state.lki(id).is_some_and(|l| !l.tapped),
            },
            Pred::Other => id != ctx.this,
            Pred::Is(x) => ev(x).objects().contains(&id),
            // 201.2: the names as they are now (a copy has the copied name, 707.2), or as the
            // object last existed; an object with no name (face down, 708.2) shares none.
            Pred::SameNameAs(x) => ev(x).objects().iter().any(|&o| {
                // (Through `cv`, as the layer pass sees it, 611.3: in a static ability's set.)
                // 201.2a: at least one name in common.
                last(o).is_some_and(|x| names_of(&x.name).any(|a| names_of(&c.name).any(|b| a == b)))
            }),
            Pred::Power(op, x) => c.power.is_some_and(|v| cmp(*op, i64::from(v), of_it(x))),
            Pred::Toughness(op, x) => c.toughness.is_some_and(|v| cmp(*op, i64::from(v), of_it(x))),
            Pred::ManaValue(op, x) => cmp(*op, i64::from(c.mana_value), of_it(x)),
            Pred::Has(k) => c.has(k),
            Pred::Color(i) => c.colors & (1 << i) != 0,
            Pred::ManaCostIs(m) => c.mana_cost == Some(**m),
            Pred::ColorCount(lo, hi) => (*lo..=*hi).contains(&((c.colors & 0x1f).count_ones() as u8)),
            Pred::DrawnThisTurn => self.state.drawn_this_turn(id),
            Pred::NameIs(n) => names_of(&c.name).any(|x| x == n) || c.name == *n,
            // (With nothing chosen, nothing matches: 607.2d.)
            Pred::TypeValue(v) => {
                let Value::Int(i) = ev(v) else { return false };
                i >= 0 && tcg_ir::PERMANENT_TYPES.get(i as usize).is_some_and(|t| c.is(*t))
            }
            Pred::SubtypeValue(v) => {
                let Value::Int(i) = ev(v) else { return false };
                i >= 0 && self.db.creature_types().get(i as usize).is_some_and(|t| c.subtypes.contains(t))
            }
            Pred::DamagedThisTurn => self.state.damaged_object_this_turn(id),
            Pred::DealtDamageBy(o) => ev(o).objects().first().is_some_and(|&src| self.state.dealt_damage(src, id)),
            // 614.12: the object of a hypothetical projection is judged as being on the battlefield.
            Pred::InZone(z) if self.hypothetical.get() == Some(id) => zone_of(*z) == Zone::Battlefield,
            Pred::InZone(z) => self.state.object(id).is_some_and(|x| x.zone == zone_of(*z)),
            // 608.2h: a spell that left the stack, as it last existed there.
            Pred::Spell => {
                self.casting_probe.get() == Some(id)
                    || match self.state.object(id) {
                        Some(x) => x.zone == Zone::Stack && x.instance != NO_INSTANCE,
                        None => self
                            .state
                            .lki(id)
                            .and_then(|l| l.spell.as_ref())
                            .is_some_and(|s| s.0.instance != NO_INSTANCE),
                    }
            }
            Pred::TargetsOnly(q) => self.stack_data_or_lki(id).is_some_and(|d| {
                let mut ts: Vec<crate::protocol::TargetChoice> = d.targets.iter().flatten().copied().collect();
                ts.sort();
                ts.dedup();
                matches!(ts[..], [crate::protocol::TargetChoice::Object(o)] if self.matches_in(cv, ctx, env, o, q))
            }),
            Pred::AsSpell(q) => self
                .free_faces(id)
                .into_iter()
                .any(|f| self.judged_as(ctx.you, id, f, || self.matches(ctx, env, id, q))),
            Pred::CouldTarget(s) => ev(s).objects().first().is_some_and(|&spell| {
                // 608.2h: a spell that has left the stack can still be copied, as it last existed there.
                let you = match self.state.object(spell) {
                    Some(o) if o.zone == Zone::Stack => o.controller,
                    Some(_) => return false,
                    None => match self.state.lki(spell) {
                        Some(l) if l.spell.is_some() => l.controller,
                        _ => return false,
                    },
                };
                let data = self.stack_data_or_lki(spell).cloned().unwrap_or_default();
                let sctx = Ctx { this: spell, you, it: None };
                // 707.10d: legal for each instance of the word "target" (so never for "another target").
                let slots = self.spell_targets(spell);
                !slots.is_empty()
                    && slots.iter().all(|t| {
                        t.other_than.is_empty()
                            && target_candidates(self, sctx, &data.env, &t.from)
                                .contains(&crate::protocol::TargetChoice::Object(id))
                    })
            }),
            // 601.2c, 601.2f: a card not yet cast, priced for the best targets it could have.
            Pred::Targets(q) if self.target_probe.get() && self.casting_probe.get() == Some(id) => {
                let Some(you) = self.target_pricing.get() else { return false };
                self.could_target_matching(id, you, &|o| self.matches_in(cv, ctx, env, o, q))
            }
            Pred::Targets(q) => self.stack_data_or_lki(id).is_some_and(|d| {
                d.targets.iter().flatten().any(|t| match t {
                    crate::protocol::TargetChoice::Object(o) => self.matches_in(cv, ctx, env, *o, q),
                    crate::protocol::TargetChoice::Player(_) => false,
                })
            }),
            Pred::SharesTypeWith(o) => ev(o)
                .objects()
                .iter()
                .filter_map(|&x| last(x))
                .any(|other| other.types.iter().any(|t| c.types.contains(t))),
            Pred::SharesCreatureTypeWith(o) => ev(o)
                .objects()
                .iter()
                .filter_map(|&x| last(x))
                .any(|other| c.subtypes.iter().any(|t| other.subtypes.contains(t) && self.db.is_creature_type(t))),
            Pred::SharesColorWith(o) => {
                // (Colorless isn't a color, 105.2c.)
                ev(o).objects().first().and_then(|&x| last(x)).is_some_and(|other| other.colors & c.colors & 0x1f != 0)
            }
            // 303.4b: what an Aura is attached to is enchanted; an Equipment doesn't enchant
            // (it used to count: Thran Golem got its bonus from an Equipment).
            Pred::Enchanted => {
                let aura = |a: ObjectId| last(a).is_some_and(|ac| ac.subtypes.iter().any(|s| s == "aura"));
                match self.state.object(id) {
                    // 608.2h
                    None => self.state.lki(id).is_some_and(|l| l.attachments.iter().any(|&a| aura(a))),
                    Some(_) => self
                        .state
                        .battlefield()
                        .iter()
                        .any(|&a| self.state.object(a).is_some_and(|x| x.attached == Some(id)) && aura(a)),
                }
            }
            Pred::Modified => {
                // Characteristics through `cv`, as the layer pass sees them (a control change
                // on the Aura counts, 613.1b).
                // A permanent that left: what was attached to it then (608.2h).
                let gone = self.state.object(id).is_none_or(|x| x.zone != Zone::Battlefield);
                let counts = |ac: &Chars| {
                    ac.subtypes.iter().any(|s| s == "equipment")
                        || (ac.subtypes.iter().any(|s| s == "aura") && ac.controller == c.controller)
                };
                self.counters_on(id, "any") > 0
                    || if gone {
                        // What was attached as it left, each as it last existed: an Aura put into a
                        // graveyard with it (704.5m) still counted then (608.2h, 603.10a).
                        self.state.lki(id).is_some_and(|l| {
                            l.attachments.iter().any(|&a| cv(a).or_else(|| last(a)).is_some_and(|ac| counts(&ac)))
                        })
                    } else {
                        self.state.battlefield().iter().any(|&a| {
                            self.state.object(a).is_some_and(|x| x.attached == Some(id))
                                && cv(a).is_some_and(|ac| counts(&ac))
                        })
                    }
            }
            Pred::Unblocked => {
                let declared = matches!(
                    self.state.step(),
                    Some(crate::Step::DeclareBlockers | crate::Step::CombatDamage | crate::Step::EndOfCombat)
                );
                declared
                    && self
                        .state
                        .combat()
                        .is_some_and(|k| k.attackers.iter().any(|a| a.0 == id) && !k.blocked.contains(&id))
            }
            Pred::Attacking => self.state.combat().is_some_and(|k| k.attackers.iter().any(|a| a.0 == id)),
            Pred::Blocking => self.state.combat().is_some_and(|k| k.blocks.iter().any(|b| b.0 == id)),
            // 508.1b, 506.4: attacking one of these players, not a planeswalker or battle.
            Pred::AttackingPlayers(ps) => self.state.combat().is_some_and(|k| {
                !k.at_planeswalker.iter().any(|x| x.0 == id)
                    && k.attackers.iter().find(|a| a.0 == id).is_some_and(|a| ev(ps).players().contains(&a.1))
            }),
            // 509.1g: (blocker, attacker) pairs.
            Pred::BlockingAny(xs) => {
                let xs = ev(xs).objects();
                self.state.combat().is_some_and(|k| k.blocks.iter().any(|b| b.0 == id && xs.contains(&b.1)))
            }
            Pred::BlockedBy(xs) => {
                let xs = ev(xs).objects();
                self.state.combat().is_some_and(|k| k.blocks.iter().any(|b| b.1 == id && xs.contains(&b.0)))
            }
            // 301.5a: an Equipment attached to it (608.2h: to one that left, what was attached then).
            Pred::Equipped => {
                let equipment = |a: ObjectId| last(a).is_some_and(|ac| ac.subtypes.iter().any(|s| s == "equipment"));
                match self.state.object(id) {
                    Some(x) if x.zone == Zone::Battlefield => self
                        .state
                        .battlefield()
                        .iter()
                        .any(|&a| self.state.object(a).is_some_and(|y| y.attached == Some(id)) && equipment(a)),
                    Some(_) => false,
                    None => self.state.lki(id).is_some_and(|l| l.attachments.iter().any(|&a| equipment(a))),
                }
            }
            // 115.9b: a target player still in the game.
            Pred::TargetsPlayer(ps) => {
                let ps = ev(ps).players();
                self.stack_data_or_lki(id).is_some_and(|d| {
                    d.targets.iter().flatten().any(|t| {
                        matches!(t, crate::protocol::TargetChoice::Player(p)
                            if ps.contains(p) && self.state.player(*p).lost.is_none())
                    })
                })
            }
            // 202.3: zero is even.
            Pred::ManaValueEven(even) => (c.mana_value % 2 == 0) == *even,
            // 107.3, 202.1
            Pred::XInManaCost => c.mana_cost.is_some_and(|m| m.x > 0),
            Pred::ColorIs(v) => match ev(v) {
                Value::Int(i @ 0..=4) => c.colors & (1 << i) != 0,
                _ => false,
            },
            Pred::Named(v) => match ev(v) {
                // 709.4a: an object has the chosen name if one of its names is it.
                Value::Int(i) if i >= 0 => self
                    .db
                    .get(crate::db::CardId(i as u32))
                    .is_some_and(|d| names_of(&d.name).any(|a| names_of(&c.name).any(|b| a == b))),
                _ => false,
            },
            Pred::Counters(k, op, n) => cmp(*op, i64::from(self.counters_on(id, k)), ev(n).int()),
            Pred::And(ps) => ps.iter().all(|q| self.matches_in(cv, ctx, env, id, q)),
            Pred::Or(ps) => ps.iter().any(|q| self.matches_in(cv, ctx, env, id, q)),
            Pred::Not(q) => !self.matches_in(cv, ctx, env, id, q),
        }
    }

    /// How many log events in `start..end` match a trigger pattern, reading an object that has
    /// since changed zones as it last existed (608.2h): `this-turn`, `last-turn`, and `:nth`.
    pub(crate) fn count_turn_matches(
        &self,
        p: &tcg_ir::EventPattern,
        ctx: Ctx,
        env: &[Value],
        start: usize,
        end: usize,
    ) -> usize {
        self.turn_matches(p, ctx, env, start, end).len()
    }

    /// The events of the log between `start` and `end` that match the pattern: for each, the
    /// environment with the pattern's bindings, and the objects as the event found them (608.2i)
    /// where they differ from now.
    pub(crate) fn turn_matches(
        &self,
        p: &tcg_ir::EventPattern,
        ctx: Ctx,
        env: &[Value],
        start: usize,
        end: usize,
    ) -> Vec<(Vec<Value>, crate::chars::CharsMap)> {
        let full = self.state.log();
        let log = &full[..end];
        // An object that has since changed zones is read as the card it became (a stand-in
        // for its last known characteristics, 608.2h, which aren't kept for history): a
        // permanent that left the battlefield, a spell that was cast and resolved.
        let stand_in = |mut o: ObjectId| {
            // 608.2h: its last known information, kept for the turn.
            if let Some(l) = self.state.lki(o) {
                return Some(l.chars.clone());
            }
            for _ in 0..8 {
                if self.state.object(o).is_some() {
                    // Printed characteristics, never the projection: turn history is read
                    // while the projection is computed (a static's condition, Foggy Swamp
                    // Hunters); re-entering it would recurse forever.
                    return self.base_chars(o).map(alloc::sync::Arc::new);
                }
                o = full.iter().find_map(|e| match e.env.event {
                    Event::Move { object, new: Some(n), .. } if object == o => Some(n),
                    _ => None,
                })?;
            }
            None
        };
        log[start..]
            .iter()
            .filter(|e| !e.undone)
            .filter_map(|e| {
                let mut env2 = env.to_vec();
                // 608.2i: the event's objects as they were when it happened.
                let seen = self.state.witnesses(e.env.id.0);
                if !seen.is_empty() {
                    let then = seen.iter().map(|w| (w.id, w.chars.clone())).collect();
                    return self
                        .trigger_matches(
                            p,
                            ctx,
                            &mut env2,
                            e.env.cause,
                            &e.env.event,
                            crate::triggers::Seen::History(&then),
                        )
                        .then_some((env2, then));
                }
                // The turn the event was in, for "your upkeep".
                if let Event::StepBegan { step } = e.env.event {
                    let of = full.iter().rev().skip_while(|x| x.env.id != e.env.id || x.undone).find_map(|x| {
                        match x.env.event {
                            Event::TurnBegan { player, .. } => Some(player),
                            _ => None,
                        }
                    });
                    return (p.kind == tcg_ir::EventKind::StepBegan
                        // (Which added phase it was in isn't kept.)
                        && p.phase.is_none()
                        && p.step.is_none_or(|s| s == crate::triggers::step_name(step))
                        && match (&p.players, of) {
                            (Some(x), Some(of)) => self.eval(ctx, &env2, x).players().contains(&of),
                            (Some(_), None) => false,
                            (None, _) => true,
                        })
                    .then(|| (env2, alloc::collections::BTreeMap::new()));
                }
                let mut before = alloc::collections::BTreeMap::new();
                // 608.2h: a permanent that left is read as it last existed (its LKI, kept
                // for the turn), else as the card it became.
                match e.env.event {
                    Event::Move { object, new: Some(_), from: Zone::Battlefield, .. } => {
                        if let Some(c) = stand_in(object) {
                            before.insert(object, c);
                        }
                    }
                    Event::LeftGame { object, from: Zone::Battlefield, .. } => {
                        if let Some(l) = self.state.lki(object) {
                            before.insert(object, l.chars.clone());
                        }
                    }
                    _ => {}
                }
                // A permanent that entered and has since left (a Black Lotus sacrificed for
                // mana, a creature that died): read as it last existed (608.2h; Armory Mice's
                // ruling: they "don't need to remain on the battlefield").
                // As it entered, recorded after its batch (608.2h: the event as it happened, a
                // creature Ashaya made a land is a land); else, if it has left, its stand-in.
                if let Event::Move { new: Some(n), to: Zone::Battlefield, .. } = e.env.event {
                    if let Some(c) = self.state.entered_as(n) {
                        before.insert(n, c.clone());
                    } else if !self.state.object(n).is_some_and(|o| o.zone == Zone::Battlefield)
                        && let Some(c) = stand_in(n)
                    {
                        before.insert(n, c);
                    }
                }
                if let Event::Cast { spell } = e.env.event
                    && self.state.object(spell).is_none()
                    && let Some(c) = stand_in(spell)
                {
                    before.insert(spell, c);
                }
                // A damage event's source or object that has since left (a resolved Shock):
                // found by XMage's Hercules test (":nth 1" didn't count the first damage).
                if let Event::Damage { source, to, .. } = &e.env.event {
                    let mut ids = alloc::vec![*source];
                    if let crate::events::DamageTarget::Object(o) = to {
                        ids.push(*o);
                    }
                    for id in ids {
                        if self.state.object(id).is_none()
                            && let Some(c) = stand_in(id)
                        {
                            before.insert(id, c);
                        }
                    }
                }
                self.trigger_matches(
                    p,
                    ctx,
                    &mut env2,
                    e.env.cause,
                    &e.env.event,
                    crate::triggers::Seen::History(&before),
                )
                .then_some((env2, before))
            })
            .collect()
    }
}
