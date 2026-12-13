//! The ways to cast a spell and what each costs (601.2b, 601.2f): alternative and additional
//! costs, modes, and the total cost with its changes.

use super::*;

/// 709.3a: in a split card's cost, "its mana cost": the mana cost of the half being cast, not yet known
/// (`fix_cost` leaves it, `cast_modes` fills it in for each half). Never in a compiled cost.
pub(super) const HALF_COST: CostPart = CostPart::Mana(tcg_ir::Expr::This);
/// Puts `own`, the mana cost of what the card is cast as, where the cost says "its mana cost".
pub(super) fn own_cost(cost: &mut Cost, own: &ManaCost) {
    if cost.parts.contains(&HALF_COST) {
        cost.parts.retain(|p| *p != HALF_COST);
        let mut total = cost.mana.unwrap_or_default();
        total.add(own);
        cost.mana = Some(total);
    }
}
/// 601.2f: `more` added to `cost`, its mana and its parts.
pub(crate) fn add_cost(cost: &mut Cost, more: &Cost) {
    if let Some(m) = &more.mana {
        cost.mana.get_or_insert_with(ManaCost::default).add(m);
    }
    cost.parts.extend(tcg_ir::unbound(&more.parts));
}
impl Game {
    /// The card's spell program and its index, if it has one.
    pub(crate) fn spell_program(&self, id: ObjectId) -> Option<(u16, &Program)> {
        self.spell_program_of(self.state.object(id)?, self.state.stack_data(id))
    }

    /// `spell_program`, of an object in hand (a spell as it last existed on the stack, 608.2h).
    pub(crate) fn spell_program_of(
        &self,
        o: &crate::state::Object,
        data: Option<&crate::state::StackData>,
    ) -> Option<(u16, &Program)> {
        // 708.2a: a face-down spell has no text: it resolves as the permanent its
        // characteristics say (a 2/2 creature). 406.3a: a card exiled face down is turned face up
        // just before it is cast.
        if o.face_down && o.zone != Zone::Exile {
            return None;
        }
        let card = self.face_of(o, data);
        // 702.96a: cast for a named alternative cost that changes its text, that text.
        let via = data.and_then(|d| d.via.as_deref());
        self.via_program(card, via).or_else(|| self.via_program(card, None))
    }

    /// A card's spell ability for a named alternative cost (`None`: its own text).
    pub(super) fn via_program(&self, card: crate::db::CardId, via: Option<&str>) -> Option<(u16, &Program)> {
        self.db.def(card).abilities.iter().enumerate().find_map(|(i, a)| match a {
            Ability::Spell(p) if p.header.via.as_deref() == via => Some((i as u16, p)),
            _ => None,
        })
    }

    /// 601.3e: whether `o`, cast by `p` this way (a face, face down), would be a spell matching `pred`.
    pub(super) fn way_is(
        &self,
        p: PlayerId,
        o: ObjectId,
        way: &CastMode,
        ctx: Ctx,
        env: &[Value],
        pred: &tcg_ir::Pred,
    ) -> bool {
        let down = self.probe_down.replace(way.face_down.then_some(way.down_as));
        let r = self.judged_as(p, o, way.face, || self.matches(ctx, env, o, pred));
        self.probe_down.set(down);
        r
    }

    pub(crate) fn cast_modes(&self, p: PlayerId, o: ObjectId) -> Vec<CastMode> {
        let Some(obj) = self.state.object(o) else { return Vec::new() };
        // (`it` in the cost: the card cast, "the blitz cost is equal to its mana cost", Henzie.)
        // 702.190a: a cost given `:during` a step: only during that step of the player's own turn.
        let now = self.state.step().map(crate::triggers::step_name);
        let alts: Vec<(Cost, Option<alloc::string::String>, Limits, bool)> = self
            .legal_mods_env(Subject::Player(p))
            .into_iter()
            .filter_map(|(m, ctx, env)| {
                let limit = match &m {
                    Mod::AltCost { each_turn: true, .. } | Mod::AltCostNamed { each_turn: true, .. } => {
                        vec![self.each_turn_limit(ctx.this, &m)?]
                    }
                    _ => Vec::new(),
                };
                match m {
                    Mod::AltCost { spells, cost, .. } if self.matches(ctx, &env, o, &spells) => {
                        Some((self.fix_cost(Ctx { it: Some(o), ..ctx }, &env, cost), None, limit, false))
                    }
                    Mod::AltCostNamed { during: Some(st), .. } if p != self.state.active() || now != Some(st) => None,
                    Mod::AltCostNamed { spells, cost, label, during, .. } if self.matches(ctx, &env, o, &spells) => {
                        let fixed = self.fix_cost(Ctx { it: Some(o), ..ctx }, &env, cost);
                        Some((fixed, Some(label), limit, during.is_some()))
                    }
                    _ => None,
                }
            })
            .collect();
        // 702.37a, 702.37c: a card with morph may also be cast face down for {3}, from any zone
        // it could be cast from (the keyword is the card's own: read from its definition).
        let down_as = self.morph(obj.card).map_or(crate::state::FaceDown::Plain, |m| m.2);
        let morph = self.morph_cost(obj.card).is_some() && !obj.face_down;
        let three = Cost { mana: Some(tcg_ir::ManaCost { generic: 3, ..Default::default() }), parts: Vec::new() };
        let normal = |exile: bool| {
            core::iter::once(CastMode {
                alt: None,
                exile,
                coupled: false,
                face_down: false,
                down_as: crate::state::FaceDown::Plain,
                face: CastFace::Front,
                label: None,
                extra: None,
                under: None,
                limit: Vec::new(),
                instant: false,
            })
            .chain(alts.iter().map(move |(c, label, limit, instant)| CastMode {
                alt: Some(c.clone()),
                exile,
                coupled: false,
                face_down: false,
                down_as: crate::state::FaceDown::Plain,
                face: CastFace::Front,
                label: label.clone(),
                extra: None,
                under: None,
                limit: limit.clone(),
                instant: *instant,
            }))
            .chain(morph.then(|| CastMode {
                alt: Some(three.clone()),
                exile,
                coupled: false,
                face_down: true,
                down_as,
                face: CastFace::Front,
                label: None,
                extra: None,
                under: None,
                limit: Vec::new(),
                instant: false,
            }))
        };
        // 716.3: an adventurer card may be cast as its Adventure, for the Adventure's mana cost.
        let adventure = self.db.adventure_of(obj.card).map(|a| CastMode {
            alt: Some(Cost { mana: Some(self.db.def(a).mana_cost.unwrap_or_default()), parts: Vec::new() }),
            exile: false,
            coupled: false,
            face_down: false,
            down_as: crate::state::FaceDown::Plain,
            face: CastFace::Adventure,
            label: None,
            extra: None,
            under: None,
            limit: Vec::new(),
            instant: false,
        });
        // 712.8b: a modal double-faced card may be cast as its back face (not a land: played).
        let back = self.db.back_of(obj.card).filter(|_| self.db.def(obj.card).modal).and_then(|b| {
            let d = self.db.def(b);
            (!d.has_type(CardType::Land)).then(|| CastMode {
                alt: Some(Cost { mana: Some(d.mana_cost.unwrap_or_default()), parts: Vec::new() }),
                exile: false,
                coupled: false,
                face_down: false,
                down_as: crate::state::FaceDown::Plain,
                face: CastFace::Back,
                label: None,
                extra: None,
                under: None,
                limit: Vec::new(),
                instant: false,
            })
        });
        // 719.3, 702.160a: a prototype card may be cast prototyped, for the prototype's mana cost.
        let proto = self.db.prototype_of(obj.card).map(|p| CastMode {
            alt: Some(Cost { mana: Some(self.db.def(p).mana_cost.unwrap_or_default()), parts: Vec::new() }),
            exile: false,
            coupled: false,
            face_down: false,
            down_as: crate::state::FaceDown::Plain,
            face: CastFace::Prototype,
            label: None,
            extra: None,
            under: None,
            limit: Vec::new(),
            instant: false,
        });
        // 702.103a: a bestow card may be cast bestowed, for its bestow cost (an alternative cost).
        let bestow = self.db.def(obj.card).bestow.as_ref().map(|(_, cost)| CastMode {
            alt: Some(cost.clone()),
            exile: false,
            coupled: false,
            face_down: false,
            down_as: crate::state::FaceDown::Plain,
            face: CastFace::Bestow,
            label: Some("bestow".into()),
            extra: None,
            under: None,
            limit: Vec::new(),
            instant: false,
        });
        let mut out: Vec<CastMode> = Vec::new();
        let top = obj.zone == Zone::Library && self.state.player(p).library.last() == Some(&o);
        if obj.zone == Zone::Hand {
            out.extend(normal(false));
            out.extend(adventure.clone());
            out.extend(back.clone());
            out.extend(proto.clone());
            out.extend(bestow.clone());
        } else if top {
            // 601.3e: a permission to cast spells matching PRED from the top of the library is
            // judged by the face each way casts: Melek casts Treats to Share (an instant), not
            // Curious Pair (a creature). Both were offered or refused together; found by XMage.
            // (Face down, as the face-down spell it would be: 702.37c.)
            for (extra, limit) in self.top_permissions(p, o, CastFace::Front) {
                out.extend(normal(false).filter(|w| !w.face_down).map(|w| {
                    let limit = [w.limit.as_slice(), &limit].concat();
                    CastMode { extra: extra.clone(), limit, ..w }
                }));
            }
            for (extra, limit) in self.top_permissions_down(p, o) {
                out.extend(normal(false).filter(|w| w.face_down).map(|w| {
                    let limit = [w.limit.as_slice(), &limit].concat();
                    CastMode { extra: extra.clone(), limit, ..w }
                }));
            }
            // (702.103d: bestowed, judged by the characteristics it would have so.)
            for way in [&proto, &adventure, &bestow, &back].into_iter().flatten() {
                let extras = self.top_permissions(p, o, way.face);
                out.extend(extras.into_iter().map(|(extra, limit)| CastMode { extra, limit, ..way.clone() }));
            }
        }
        // 903.8: a commander may be cast from the command zone by its owner.
        if obj.zone == Zone::Command && self.state.commander_of(o) == Some(p) {
            out.extend(normal(false));
            out.extend(adventure.clone());
            out.extend(back.clone());
            out.extend(proto.clone());
            out.extend(bestow.clone());
        }
        // "You may play that card" from any zone, "you may cast that card" from exile: as any face it
        // could be cast as (702.103a, 712.8b, 716.3, 719.3), for that face's cost. (A permission for
        // some kind of spells, "cast creature spells from your graveyard", reads the front face only:
        // 601.3e, 702.103d.)
        let mine = self.legal_mods_env(Subject::Object(o));
        let usual_cost = mine.iter().any(|(m, ctx, _)| {
            ctx.you == p
                && match m {
                    Mod::MayPlay => true,
                    Mod::MayCast {
                        from,
                        cost: None,
                        exile: false,
                        additional: None,
                        each_turn: false,
                        as_spell: None,
                        ..
                    } => obj.zone == Zone::Exile && crate::interp::zone_of(*from) == Zone::Exile,
                    _ => false,
                }
        });
        if usual_cost {
            out.extend(adventure.clone());
            out.extend(back.clone());
            out.extend(proto.clone());
            out.extend(bestow.clone());
        }
        // The same at a cost the permission sets, whichever face: not bestowed, whose cost is an
        // alternative cost of its own (118.9a).
        for (m, ctx, env) in mine {
            let limit = match &m {
                Mod::MayCast { each_turn: true, .. } => match self.each_turn_limit(ctx.this, &m) {
                    Some(l) => vec![l],
                    None => continue,
                },
                _ => Vec::new(),
            };
            let (cost, extra) = match m {
                Mod::MayPlayFree if ctx.you == p => (Cost::default(), None),
                Mod::MayCast {
                    from,
                    cost: Some(c),
                    exile: false,
                    additional,
                    as_spell: None,
                    transformed: false,
                    ..
                } if ctx.you == p && obj.zone == Zone::Exile && crate::interp::zone_of(from) == Zone::Exile => {
                    (self.fix_cost(ctx, &env, c), additional.map(|c| self.fix_cost(ctx, &env, c)))
                }
                _ => continue,
            };
            out.extend([&adventure, &back, &proto].into_iter().flatten().map(|w| CastMode {
                alt: Some(cost.clone()),
                coupled: true,
                extra: extra.clone(),
                limit: limit.clone(),
                ..w.clone()
            }));
        }
        // 716.3d: sent on an Adventure, it may be cast from exile, but not as an Adventure.
        if obj.zone == Zone::Exile && self.state.on_adventure(o, p) {
            out.extend(normal(false));
        }
        // 723.3c: the copy of a prepared permanent's prepare spell, by that permanent's controller.
        if obj.zone == Zone::Exile && self.prepare_caster(o) == Some(p) {
            out.extend(normal(false));
        }
        for perm in self.permissions(p, o) {
            match perm.alt {
                Some(_) => out.push(perm),
                None => {
                    // (A named permission from exile, or one with an additional cost, covers every face, as a
                    // plain one does above.)
                    // (A once-each-turn one too: it isn't among the plain ones above.)
                    let any_face = obj.zone == Zone::Exile
                        && !perm.exile
                        && (perm.under.is_some() || perm.extra.is_some() || !perm.limit.is_empty());
                    let faces = [&adventure, &back, &proto, &bestow].into_iter().flatten().filter(|_| any_face);
                    let ways = normal(perm.exile).chain(faces.cloned());
                    out.extend(ways.map(|w| {
                        let limit = [w.limit.as_slice(), &perm.limit].concat();
                        CastMode { under: perm.under.clone(), extra: perm.extra.clone(), limit, ..w }
                    }));
                }
            }
        }
        // 601.3e: "you may cast [PRED] spells from …": each way the card could be cast (a face, face down, an
        // alternative cost), when the spell it would become matches: an Equipment back face, an Adventure, a face-down
        // creature spell. A cost the permission sets replaces the mana cost, so not
        // with another alternative cost (118.9a: face down, bestowed).
        for (m, ctx, env) in self.legal_mods_env(Subject::Object(o)) {
            let Mod::MayCast { from, cost, exile, additional, each_turn, as_spell: Some(pred), .. } = &m else {
                continue;
            };
            if ctx.you != p || crate::interp::zone_of(*from) != obj.zone {
                continue;
            }
            let limit = match each_turn {
                true => match self.each_turn_limit(ctx.this, &m) {
                    Some(l) => vec![l],
                    None => continue,
                },
                false => Vec::new(),
            };
            let alt = cost.clone().map(|c| self.fix_cost(ctx, &env, c));
            let extra = additional.clone().map(|c| self.fix_cost(ctx, &env, c));
            let faces = [&adventure, &back, &proto, &bestow].into_iter().flatten().cloned();
            for w in normal(*exile).chain(faces) {
                let own_alt =
                    w.face_down || w.face == CastFace::Bestow || (w.face == CastFace::Front && w.alt.is_some());
                if (alt.is_some() && own_alt) || !self.way_is(p, o, &w, ctx, &env, pred) {
                    continue;
                }
                let limit = [w.limit.as_slice(), &limit].concat();
                out.push(match &alt {
                    Some(a) => CastMode {
                        alt: Some(a.clone()),
                        coupled: true,
                        exile: *exile,
                        extra: extra.clone(),
                        limit,
                        ..w
                    },
                    None => CastMode { exile: *exile, extra: extra.clone(), limit, ..w },
                });
            }
        }
        // 702.81a: "you may cast this card from your graveyard" (retrace): as any face it could be cast as, not
        // only its front one.
        if obj.zone == Zone::Graveyard && [&adventure, &back, &proto, &bestow].into_iter().any(Option::is_some) {
            for extra in self.own_permissions(p, o, Zone::Graveyard) {
                let faces = [&adventure, &back, &proto, &bestow].into_iter().flatten();
                out.extend(faces.map(|w| CastMode { extra: extra.clone(), ..w.clone() }));
            }
        }
        // 305.9: a land card is cast only face down (702.37c).
        if self.db.def(obj.card).has_type(CardType::Land) {
            out.retain(|m| m.face_down || m.face != CastFace::Front);
        }
        // 709.3: a split card is cast as one of its halves, never whole: each way becomes one way
        // per half (for the half's mana cost, unless the way has a cost of its own).
        if let Some((l, r)) = self.db.halves_of(obj.card) {
            // 702.127a: an aftermath half may be cast from its owner's graveyard (as any spell from there,
            // for its mana cost or an alternative cost), and from no other zone.
            let after = self.aftermath_half(obj.card);
            let graveyard = obj.zone == Zone::Graveyard;
            let own_graveyard: Vec<CastMode> = match after {
                Some(_) if graveyard && obj.owner == p => normal(false).filter(|w| !w.face_down).collect(),
                _ => Vec::new(),
            };
            out = out
                .into_iter()
                .filter(|m| m.face == CastFace::Front && !m.face_down)
                .flat_map(|m| {
                    [(0u8, l), (1u8, r)].map(|(h, half)| {
                        let own = self.db.def(half).mana_cost.unwrap_or_default();
                        let mut alt = m.alt.clone().unwrap_or(Cost { mana: Some(own), parts: Vec::new() });
                        // 709.3a: a cost that is "its mana cost" is the half's.
                        own_cost(&mut alt, &own);
                        CastMode { alt: Some(alt), face: CastFace::Half(h), ..m.clone() }
                    })
                })
                .filter(|m| m.face != CastFace::Half(after.unwrap_or(2)) || graveyard)
                .chain(own_graveyard.into_iter().filter_map(|m| {
                    let h = after?;
                    let half = if h == 0 { l } else { r };
                    let own = self.db.def(half).mana_cost.unwrap_or_default();
                    let mut alt = m.alt.clone().unwrap_or(Cost { mana: Some(own), parts: Vec::new() });
                    own_cost(&mut alt, &own);
                    Some(CastMode { alt: Some(alt), face: CastFace::Half(h), ..m })
                }))
                // 702.127a: cast from a graveyard, under whatever permission, it is exiled as it leaves the stack.
                .map(|m| CastMode { exile: m.exile || (graveyard && Some(m.face) == after.map(CastFace::Half)), ..m })
                .collect();
        } else if out.iter().any(|m| m.alt.as_ref().is_some_and(|a| a.parts.contains(&HALF_COST))) {
            // The same of an adventurer or a prototype card: cast as any of its faces under the permission
            // that sets the cost, for that face's mana cost.
            let front = self.db.def(obj.card).mana_cost.unwrap_or_default();
            out = out
                .into_iter()
                .flat_map(|m| {
                    let given = m.alt.as_ref().is_some_and(|a| a.parts.contains(&HALF_COST));
                    let others = [&adventure, &proto].into_iter().flatten().filter(|_| given && m.coupled);
                    let faces = core::iter::once((m.face, front))
                        .chain(others.filter_map(|w| Some((w.face, w.alt.as_ref()?.mana?))));
                    faces
                        .map(|(face, own)| {
                            let mut way = CastMode { face, ..m.clone() };
                            if let Some(alt) = way.alt.as_mut() {
                                own_cost(alt, &own);
                            }
                            way
                        })
                        .collect::<Vec<_>>()
                })
                .collect();
        }
        // 601.3: a once-each-turn permission isn't used up by a spell another permission allows the same way
        // (the player may cast it under that one); of two limited ones, each stays a way of its own.
        let free: Vec<CastMode> = out.iter().filter(|m| m.limit.is_empty()).cloned().collect();
        out.retain(|m| m.limit.is_empty() || !free.contains(&CastMode { limit: Vec::new(), ..m.clone() }));
        out
    }

    /// 601.3: a once-each-turn permission or alternative cost of `source`, if still unused this turn: the
    /// limit to record on the way it gives (the source and the rule's hash). None: used up.
    pub(super) fn each_turn_limit(&self, source: ObjectId, rule: &Mod) -> Option<(ObjectId, u64)> {
        let key = tcg_ir::stable::hash64(rule);
        (!self.state.permission_used(source, key)).then_some((source, key))
    }

    /// The cast modes `p` can pay for (with the spell's additional cost).
    pub(super) fn payable_modes(&self, p: PlayerId, o: ObjectId, extra: Option<&Cost>) -> Vec<CastMode> {
        let mut out = self.payable_modes_priced(p, o, extra);
        // 601.2c, 601.2f: or with targets that make it cheaper ("costs {2} less to cast if it
        // targets a tapped creature"): they're chosen before the cost is determined.
        if out.len() < self.cast_modes(p, o).len() && self.target_priced(o) {
            self.target_pricing.set(Some(p));
            let more = self.payable_modes_priced(p, o, extra);
            self.target_pricing.set(None);
            for m in more {
                if !out.contains(&m) {
                    out.push(m);
                }
            }
        }
        // 702.96a-b: each way of casting it has its own text, and so its own targets.
        if let Some(card) = self.state.object(o).map(|x| x.card)
            && self.db.def(card).abilities.iter().any(|a| matches!(a, Ability::Spell(p) if p.header.via.is_some()))
        {
            let ctx = Ctx { this: o, you: p, it: None };
            let probing = self.casting_probe.replace(Some(o));
            out.retain(|m| {
                let prog = self.via_program(card, m.label.as_deref()).or_else(|| self.via_program(card, None));
                m.face != CastFace::Front
                    || prog.is_none_or(|(_, g)| {
                        self.targets_possible(ctx, &[], &g.header.targets) && self.some_mode_possible(ctx, &g.header)
                    })
            });
            self.casting_probe.set(probing);
        }
        out
    }

    /// Whether a cost change that may apply to `o` as a spell reads its targets.
    pub(super) fn target_priced(&self, o: ObjectId) -> bool {
        fn reads(p: &tcg_ir::Pred) -> bool {
            use tcg_ir::Pred;
            match p {
                Pred::Targets(_) => true,
                Pred::And(v) | Pred::Or(v) => v.iter().any(reads),
                _ => false,
            }
        }
        let own = self.state.object(o).is_some_and(|x| {
            self.db.def(x.card).abilities.iter().any(|a| match a {
                Ability::Static { rules, .. } => {
                    rules.iter().any(|r| matches!(r, tcg_ir::Rule::CostChange { spells, .. } if reads(spells)))
                }
                _ => false,
            })
        });
        own || self.with_projection(|p| p.cost_increases.iter().any(|(pred, ..)| reads(pred)))
    }

    /// Whether `card`, not yet cast, could be cast by `you` with a target `ok` accepts.
    pub(crate) fn could_target_matching(&self, card: ObjectId, you: PlayerId, ok: &dyn Fn(ObjectId) -> bool) -> bool {
        let slots = match self.spell_program(card) {
            Some((_, p)) => p.header.targets.clone(),
            None => self.aura_targets(self.face_card(card)),
        };
        let ctx = Ctx { this: card, you, it: None };
        // (What could be targeted is asked of the game as it is, not priced.)
        let probing = self.target_probe.replace(false);
        let any = slots.iter().any(|t| {
            target_candidates(self, ctx, &[], &t.from).iter().any(|t| matches!(t, TargetChoice::Object(o) if ok(*o)))
        });
        self.target_probe.set(probing);
        any
    }

    pub(super) fn payable_modes_priced(&self, p: PlayerId, o: ObjectId, extra: Option<&Cost>) -> Vec<CastMode> {
        let plain = self.payable_modes_with(p, o, extra, &[]);
        // 601.2b: or with its optional additional costs paid, when they make it cheaper
        // (bargain: "this spell costs {2} less to cast if it's bargained").
        let optional = self.card_optional_costs(o, p);
        if optional.is_empty() || plain.len() == self.cast_modes(p, o).len() {
            return plain;
        }
        let mut out = plain;
        for m in self.payable_modes_with(p, o, extra, &optional) {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        out
    }

    /// 601.2f: the mana `o` costs cast this way by `p`, with `added` (optional costs) and the cost
    /// changes that apply: an alternative cost's too, judged on the card as the spell it would
    /// become ("red spells cost {1} less" for a dash cost; found by XMage), a named one being the way
    /// it's cast ("blitz costs you pay cost {1} less" is `(cast-via blitz)`, Henzie).
    pub(crate) fn mode_mana(&self, p: PlayerId, o: ObjectId, mode: &CastMode, added: &ManaCost) -> ManaCost {
        let saved = self.optional_probe.borrow().clone();
        let names: Vec<_> = mode.label.iter().chain(&mode.under).cloned().collect();
        if !names.is_empty() {
            let mut ls = saved.clone().map(|(_, ls)| ls).unwrap_or_default();
            ls.extend(names);
            *self.optional_probe.borrow_mut() = Some((o, ls));
        }
        let mana = match &mode.alt {
            Some(alt) => {
                let mut m = alt.mana.unwrap_or_default();
                m.add(added);
                let probing = self.casting_probe.replace(Some(o));
                let change = self.cost_change(o);
                self.casting_probe.set(probing);
                m.generic = m.generic.saturating_add_signed(change);
                m
            }
            None => self.prospective_mana_cost(o, p, added),
        };
        *self.optional_probe.borrow_mut() = saved;
        mana
    }

    pub(super) fn payable_modes_with(
        &self,
        p: PlayerId,
        o: ObjectId,
        extra: Option<&Cost>,
        optional: &[(alloc::string::String, Cost)],
    ) -> Vec<CastMode> {
        let ctx = Ctx { this: o, you: p, it: None };
        *self.optional_probe.borrow_mut() =
            (!optional.is_empty()).then(|| (o, optional.iter().map(|(l, _)| l.clone()).collect()));
        let out = self
            .cast_modes(p, o)
            .into_iter()
            .filter(|mode| {
                // The probes below judge the card as the spell this way makes it (719.3b).
                self.probe_face.set(Some((mode.face, p)));
                // 601.2f: cast face down, its cost changes are judged on the face-down spell.
                self.probe_down.set(mode.face_down.then_some(mode.down_as));
                let mut cost = extra.cloned().unwrap_or_default();
                for (_, oc) in optional {
                    cost.parts.extend(oc.parts.iter().cloned());
                }
                let mut added = ManaCost::default();
                // (The mana of `extra` too: the least X with targets, from `cast_check`.)
                for oc in optional.iter().map(|o| &o.1).chain(&mode.extra).chain(extra) {
                    if let Some(om) = &oc.mana {
                        added.add(om);
                    }
                }
                let mut m = self.mode_mana(p, o, mode, &added);
                if let Some(alt) = &mode.alt {
                    cost.parts.extend(alt.parts.iter().cloned());
                }
                if let Some(extra) = &mode.extra {
                    cost.parts.extend(extra.parts.iter().cloned());
                }
                m.x = 0;
                // (Delve, improvise and convoke are read from the spell it would be: "[PRED] spells you cast have
                // convoke", 601.2f.)
                self.casting_probe.set(Some(o));
                // 702.66a: a spell with delve may exile graveyard cards for its generic mana.
                if self.chars(o).is_some_and(|c| c.has("delve")) {
                    let gy = self.state.player(p).graveyard.iter().filter(|&&x| x != o).count() as u32;
                    m.generic -= m.generic.min(gy);
                }
                cost.mana = Some(m);
                // 702.51a: a spell with convoke may be paid by tapping creatures.
                self.improvising.set(self.chars(o).is_some_and(|c| c.has("improvise")).then_some(o));
                self.convoking.set(self.chars(o).is_some_and(|c| c.has("convoke")).then_some(o));
                // 106.6: a spending restriction ("only to cast your commander", "only to cast a
                // creature spell") reads the card as the spell it would become (found with Jeweled
                // Lotus: its mana couldn't pay for the commander it's for).
                let ok = self.afford(p, ctx, &cost, None, true) != Afford::Unpayable;
                self.casting_probe.set(None);
                self.convoking.set(None);
                self.improvising.set(None);
                self.probe_face.set(None);
                self.probe_down.set(None);
                ok
            })
            .collect();
        *self.optional_probe.borrow_mut() = None;
        out
    }

    /// A split, adventurer or prototype card: its mana cost depends on what it's cast as (709.3a, 716.3, 719.3).
    pub(super) fn has_several_costs(&self, o: ObjectId) -> bool {
        self.state.object(o).is_some_and(|x| {
            self.db.halves_of(x.card).is_some()
                || self.db.adventure_of(x.card).is_some()
                || self.db.prototype_of(x.card).is_some()
        })
    }

    /// A cost with its mana-valued parts fixed (a keyword's cost parameter, 601.2f).
    pub(crate) fn fix_cost(&self, ctx: Ctx, env: &[Value], mut c: Cost) -> Cost {
        // A whole cost given by a keyword's cost parameter (escape): that cost, fixed now while
        // the keyword's bindings are at hand. In an alternative cost, with the other parts (702.190a).
        if let Some(i) = c.parts.iter().position(|p| matches!(p, CostPart::Given(_)))
            && let CostPart::Given(e) = &c.parts[i]
            && let Value::Cost(given) = self.eval(ctx, env, e)
        {
            let mut g = (*given).clone();
            if let Some(m) = c.mana {
                let mut total = g.mana.unwrap_or_default();
                total.add(&m);
                g.mana = Some(total);
            }
            c.parts.remove(i);
            g.parts.extend(c.parts);
            c = g;
        }
        let mut m = c.mana.unwrap_or_default();
        let mut any = c.mana.is_some();
        let mut of_half = false;
        c.parts.retain(|part| match part {
            CostPart::Mana(e) => {
                // "Its mana cost" inside a keyword's whole cost (a granted escape), of a card with more than
                // one: the cost of what it's cast as.
                if matches!(e, tcg_ir::Expr::ManaCostOf(x) if **x == tcg_ir::Expr::It)
                    && self.has_several_costs(ctx.it.unwrap_or(ctx.this))
                {
                    (of_half, any) = (true, true);
                    return false;
                }
                match self.eval(ctx, env, e) {
                    Value::Mana(v) => m.add(&v),
                    // 709.3a: a split card's, of the half being cast (`half_cost`; filled in by
                    // `cast_modes`).
                    Value::Object(_) => of_half = true,
                    // No mana cost: this way of casting isn't available (an impossible cost).
                    _ => m.generic = u32::MAX / 4,
                }
                any = true;
                false
            }
            _ => true,
        });
        if any {
            c.mana = Some(m);
        }
        if of_half {
            c.parts.push(HALF_COST);
        }
        c
    }

    /// 601.2f: mana cost plus cost increases.
    /// 601.2f for a card not yet cast: its total mana cost as the spell it would become. Rules
    /// for "spells" see it (the casting probe), and its own cost changes that function on the
    /// stack (Stoic Rebuttal) count when their condition holds.
    pub(crate) fn prospective_mana_cost(&self, card: ObjectId, p: PlayerId, additional: &ManaCost) -> ManaCost {
        self.casting_probe.set(Some(card));
        let base = self.chars(card).and_then(|c| c.mana_cost).unwrap_or_default();
        let mut m = self.total_from(card, base, additional);
        self.casting_probe.set(None);
        let Some(def) = self.state.object(card).map(|o| self.db.def(o.card)) else { return m };
        let ctx = Ctx { this: card, you: p, it: None };
        // Its printed abilities and those its keywords define (702.41a affinity), each with its
        // bindings: a keyword's are its arguments ("affinity for [text]").
        let stack_change = |a: &Ability, env: &[Value]| -> i32 {
            let Ability::Static { opts, rules } = a else { return 0 };
            if opts.zone != Some(tcg_ir::ZoneName::Stack)
                || opts.cond.as_ref().is_some_and(|c| !self.eval(ctx, env, c).truthy())
            {
                return 0;
            }
            rules
                .iter()
                .map(|r| match r {
                    tcg_ir::Rule::CostChange { spells, generic } => {
                        // (`targets` on the card reads the probe.)
                        self.casting_probe.set(Some(card));
                        let n = self.cost_change_of(ctx, env, card, spells, generic);
                        self.casting_probe.set(None);
                        n
                    }
                    _ => 0,
                })
                .sum()
        };
        let mut own = 0i32;
        for a in &def.abilities {
            match a {
                Ability::Keyword(k, args) => {
                    let statics = self.db.keyword(k);
                    if statics.iter().any(|x| matches!(x, Ability::Static { .. })) {
                        let env: Vec<Value> = args.iter().map(crate::interp::constant).collect();
                        own += statics.iter().map(|x| stack_change(x, &env)).sum::<i32>();
                    }
                }
                _ => own += stack_change(a, &[]),
            }
        }
        // 702.41a: and those "[PRED] spells you cast have [keyword]" gives it (affinity), with their arguments.
        for (k, env, _) in self.spells_have_probed(card, p) {
            own += self.db.keyword(&k).iter().map(|x| stack_change(x, &env)).sum::<i32>();
        }
        m.generic = m.generic.saturating_add_signed(own);
        m
    }

    /// `spells_have` for `card` judged as the spell `p` would cast (its predicate may ask "a spell").
    pub(super) fn spells_have_probed(
        &self,
        card: ObjectId,
        p: PlayerId,
    ) -> Vec<(alloc::string::String, Vec<Value>, ObjectId)> {
        let probing = self.casting_probe.replace(Some(card));
        let out = self.spells_have(card, p);
        self.casting_probe.set(probing);
        out
    }

    /// 601.2b: a card's optional additional costs (`optional-cost` in its stack-zone statics,
    /// its keywords' with their arguments), by name, as the spell it would become.
    pub(crate) fn card_optional_costs(&self, card: ObjectId, p: PlayerId) -> Vec<(alloc::string::String, Cost)> {
        let Some(def) = self.state.object(card).map(|o| self.db.def(o.card)) else { return Vec::new() };
        let ctx = Ctx { this: card, you: p, it: None };
        let mut out: Vec<(alloc::string::String, Cost)> = Vec::new();
        let mut scan = |a: &Ability, env: &[Value]| {
            let Ability::Static { opts, rules } = a else { return };
            if opts.zone != Some(tcg_ir::ZoneName::Stack) {
                return;
            }
            for r in rules {
                if let tcg_ir::Rule::Affect { mods, .. } = r {
                    for m in mods {
                        if let Mod::OptionalCost { cost, label, .. } = m
                            && !out.iter().any(|(l, _)| l == label)
                        {
                            out.push((label.clone(), self.fix_cost(ctx, env, cost.clone())));
                        }
                    }
                }
            }
        };
        for a in &def.abilities {
            match a {
                Ability::Keyword(k, args) => {
                    let env: Vec<Value> = args.iter().map(crate::interp::constant).collect();
                    for x in self.db.keyword(k) {
                        scan(x, &env);
                    }
                }
                _ => scan(a, &[]),
            }
        }
        // And those "[PRED] spells you cast have [keyword]" gives it (replicate), with their arguments.
        for (k, env, _) in self.spells_have_probed(card, p) {
            for x in self.db.keyword(&k) {
                scan(x, &env);
            }
        }
        out
    }

    /// 601.2f: the total mana cost from a base (the mana cost or an alternative cost) and the mana
    /// of the additional costs: everything is added before reductions apply.
    pub(super) fn total_from(&self, card: ObjectId, mut m: ManaCost, additional: &ManaCost) -> ManaCost {
        m.add(additional);
        // 107.3: each X is the announced value ("spend only black mana on X": colored pips).
        let x = m.x * self.state.stack_data(card).map_or(0, |d| d.x);
        match self.spell_program(card).and_then(|(_, p)| p.header.x_color) {
            Some(c) => m.colored[c as usize] += x,
            None => m.generic += x,
        }
        m.x = 0;
        // 903.8: the commander tax is an additional cost; 601.2f: increases, then reductions; the
        // generic part can't go below {0}.
        m.generic += self.commander_tax(card);
        let change = self.cost_change(card);
        // A reduction beyond the generic part reduces monocolored hybrid symbols paid with
        // generic mana (107.4e; Reaper King ruling 2008-05-01: only "if you've chosen a method
        // of paying for it that includes generic mana"). That method is taken for as many as the
        // rest of the reduction covers: what remains of each ({1} or {0}) is payable by any mana,
        // its color included, so it is never worse than the colored way and asks nothing.
        let mut left = (-change).max(0) as u32;
        left = left.saturating_sub(m.generic);
        for c in 0..5 {
            while left > 0 && m.twobrid[c] > 0 {
                m.twobrid[c] -= 1;
                m.generic += 2;
                left -= left.min(2);
            }
        }
        m.generic = m.generic.saturating_add_signed(change);
        m
    }
}
