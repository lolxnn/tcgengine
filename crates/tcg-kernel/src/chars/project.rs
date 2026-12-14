//! Computing the projection (613): the continuous effects instantiated from static abilities and
//! recorded effects, ordered by dependency and timestamp, and applied layer by layer.

use super::*;

impl Game {
    /// The abilities of a static or keyword ability reference.
    /// The static abilities behind an ability reference, borrowed (no program is cloned).
    pub(super) fn statics_of<'a>(&'a self, a: &AbilityRef) -> Vec<(u32, &'a tcg_ir::StaticOpts, &'a [Rule])> {
        let one = |i: u32, ab: &'a Ability| match ab {
            Ability::Static { opts, rules } => Some((i, opts, rules.as_slice())),
            _ => None,
        };
        match a {
            AbilityRef::Card { card, index } => {
                one(u32::from(*index), self.db.def(*card).abilities[*index as usize].unhidden()).into_iter().collect()
            }
            AbilityRef::Keyword(k) => {
                self.db.keyword(k).iter().enumerate().filter_map(|(i, ab)| one(1000 + i as u32, ab)).collect()
            }
        }
    }

    /// Instantiate the static abilities of every object, from the partial projection.
    /// `applied`: the effects applied so far, whose grants' timestamps 613.7a reads.
    pub(super) fn instantiate(&self, partial: &Partial, which: Pass, hyp: Hyp, applied: &[Inst]) -> Vec<(Inst, Rule)> {
        let mut out = Vec::new();
        for (&id, c) in partial {
            let Some(o) = self.state.object(id) else { continue };
            // 614.12: the entering object as it would exist on the battlefield.
            let o_zone = if hyp.is_some_and(|(h, _)| h == id) { Zone::Battlefield } else { o.zone };
            let spell = c.is(CardType::Instant) || c.is(CardType::Sorcery);
            for inst in &c.abilities {
                let args = &inst.args;
                for (ai, opts, rules) in self.statics_of(&inst.def) {
                    let ai = inst.ident(ai);
                    // 604.3: a characteristic-defining ability functions in every zone.
                    let cda = rules.iter().any(|r| {
                        matches!(r, Rule::Affect { mods, .. } if !mods.is_empty() && mods.iter().all(|m| matches!(m, Mod::CdaPt(..))))
                    });
                    let zone = match opts.zone {
                        Some(z) => crate::interp::zone_of(z),
                        // 113.6b: an ability that functions everywhere.
                        None if opts.anywhere => o_zone,
                        None if cda => o_zone,
                        // 114.4: an emblem's abilities function in the command zone; another
                        // object's there only if they say so (113.6: eminence, `:zone command`).
                        None if o_zone == Zone::Command && o.emblem => Zone::Command,
                        None if spell => Zone::Stack,
                        None => Zone::Battlefield,
                    };
                    if o_zone != zone {
                        continue;
                    }
                    let ctx = Ctx { this: id, you: c.controller, it: None };
                    // 611.3: a static ability whose condition is false generates no effect.
                    if let Some(cond) = &opts.cond
                        && !self
                            .eval_in(
                                &|o| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new)),
                                ctx,
                                args,
                                cond,
                            )
                            .truthy()
                    {
                        continue;
                    }
                    for (ri, r) in rules.iter().enumerate() {
                        // Only evaluate what this pass needs.
                        let wanted = match (which, r) {
                            (Pass::Exists, _) => true,
                            (Pass::Layer(l), Rule::Affect { mods, .. }) => mods.iter().any(|m| layer_of(m) == Some(l)),
                            (Pass::Layer(_), _) => false,
                            (Pass::Final, Rule::Affect { mods, .. }) => mods.iter().any(|m| layer_of(m).is_none()),
                            (Pass::Final, _) => true,
                        };
                        if !wanted {
                            continue;
                        }
                        if which == Pass::Exists {
                            out.push((
                                Inst {
                                    key: (0, 0, 0, 0),
                                    timestamp: 0,
                                    ctx,
                                    env: Vec::new(),
                                    set: Vec::new(),
                                    mods: Vec::new(),
                                    card: None,
                                },
                                r.clone(),
                            ));
                            return out;
                        }
                        let mut set = match r {
                            Rule::Affect { set, .. } => self.subjects_env(partial, ctx, args, set),
                            _ => Vec::new(),
                        };
                        // 116.2d: players who paid to ignore this ability's effect.
                        if opts.ignore.is_some() {
                            set.retain(|s| !matches!(s, Subject::Player(p) if self.state.ignores(*p, id, ai)));
                        }
                        let mods = match r {
                            Rule::Affect { mods, .. } => mods.clone(),
                            _ => Vec::new(),
                        };
                        // An ability it got by copying isn't the one its own card has at that index
                        // (707.9e's example: each copy effect's replacement applies in turn).
                        let ki = match &inst.def {
                            AbilityRef::Card { card, .. }
                                if *card != o.card && inst.provenance == Provenance::Printed =>
                            {
                                0x4000_0000 | (card.0 << 10) | (ai & 0x3ff)
                            }
                            _ => ai,
                        };
                        let key = (0u8, (u64::from(id.0.slot) << 32) | u64::from(id.0.generation), ki, ri as u32);
                        // 613.7a: its object's timestamp, or that of the effect that granted the
                        // ability, whichever is later.
                        let timestamp = match inst.provenance {
                            Provenance::Printed => o.timestamp,
                            Provenance::Granted { key, .. } | Provenance::Query { key, .. } => applied
                                .iter()
                                .find(|l| l.key == key)
                                .map_or(o.timestamp, |l| l.timestamp.max(o.timestamp)),
                        };
                        let card = match &inst.def {
                            AbilityRef::Card { card, .. } => Some(*card),
                            AbilityRef::Keyword(_) => None,
                        };
                        out.push((Inst { key, timestamp, ctx, env: args.clone(), set, mods, card }, r.clone()));
                    }
                }
            }
        }
        out
    }

    pub(super) fn subjects_env(
        &self,
        partial: &Partial,
        ctx: Ctx,
        env: &[crate::value::Value],
        set: &tcg_ir::Expr,
    ) -> Vec<Subject> {
        let v =
            self.eval_in(&|id| partial.get(&id).cloned().or_else(|| self.base_chars(id).map(Arc::new)), ctx, env, set);
        let mut out: Vec<Subject> = v.objects().into_iter().map(Subject::Object).collect();
        out.extend(v.players().into_iter().map(Subject::Player));
        out
    }

    /// Recorded effects (611.2) as instances, with their fixed sets (611.2c).
    pub(super) fn recorded(&self, hyp: Hyp) -> Vec<(Inst, Rule)> {
        let mut out = Vec::new();
        for e in self.state.effects() {
            // 611.2e, 614.12a: what begins as an object enters isn't true of the card in the zone it
            // leaves, only of the permanent (and of it as it would exist on the battlefield). A permanent
            // spell that enters as a copy is read as the copy while it does (the mana spent on it).
            if let Some(o) = e.follows
                && hyp.is_none_or(|(h, _)| h != o)
                && self.state.object(o).is_some_and(|x| !matches!(x.zone, Zone::Battlefield | Zone::Stack))
            {
                continue;
            }
            // A delayed-start effect isn't active before its turn begins.
            if matches!(e.duration, tcg_ir::Duration::DuringNextTurnOf(_)) && !e.started {
                continue;
            }
            for (ri, r) in e.rules.iter().enumerate() {
                let set: Vec<Subject> = e
                    .sets
                    .get(ri)
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .map(Subject::Object)
                    .chain(e.players.get(ri).cloned().unwrap_or_default().into_iter().map(Subject::Player))
                    .collect();
                let mods = match r {
                    Rule::Affect { mods, .. } => mods.clone(),
                    _ => Vec::new(),
                };
                out.push((
                    Inst {
                        key: (1, u64::from(e.id), 0, ri as u32),
                        timestamp: e.timestamp,
                        ctx: e.ctx,
                        env: e.env.clone(),
                        set,
                        mods,
                        card: None,
                    },
                    r.clone(),
                ));
            }
        }
        out
    }

    /// 614.12 (arch: engine.chars.projection): the projection with `object` on the battlefield under `controller`.
    /// Never cached, never applied.
    pub(crate) fn project_hypothetical(&self, object: ObjectId, controller: PlayerId) -> Projection {
        self.hypothetical.set(Some(object));
        let p = self.project_with(Some((object, controller)));
        self.hypothetical.set(None);
        p
    }

    pub(super) fn project(&self) -> Projection {
        self.project_with(None)
    }

    pub(super) fn project_with(&self, hyp: Hyp) -> Projection {
        // (Not as of turn history being read, 800.4i.)
        let departed = self.departed.replace(false);
        let p = self.project_now(hyp);
        self.departed.set(departed);
        p
    }

    pub(super) fn project_now(&self, hyp: Hyp) -> Projection {
        crate::stats::PROJECT.bump();
        // Projected zones: everything, libraries only while a permanent's static ability may change
        // cards in one (Maskwood Nexus; found by a conversion agent with XMage's test of it). A
        // permanent that copies such a card counts too.
        let copies = self.state.effects().iter().any(|e| {
            e.rules
                .iter()
                .any(|r| matches!(r, Rule::Affect { mods, .. } if mods.iter().any(|m| matches!(m, Mod::CopyOf(..)))))
        });
        let libraries = self.state.battlefield().iter().any(|&o| {
            self.state.object(o).is_some_and(|x| self.db.has_library_rule(x.card))
                || copies && self.copy_source(o).is_some_and(|s| self.db.has_library_rule(s.card))
        });
        let mut partial: Partial = BTreeMap::new();
        let mut ids: Vec<ObjectId> = Vec::new();
        ids.extend(self.state.battlefield());
        ids.extend(self.state.stack());
        ids.extend(self.state.exile());
        ids.extend(self.state.command());
        for p in 0..self.state.players() {
            let pl = self.state.player(PlayerId(p));
            ids.extend(&pl.hand);
            ids.extend(&pl.graveyard);
            // 113.6b: cards in a library with an ability that functions everywhere
            // (Blightsteel Colossus's "from anywhere").
            ids.extend(pl.library.iter().filter(|&&o| {
                libraries
                    || self.state.object(o).is_some_and(|x| {
                        self.db
                            .def(x.card)
                            .abilities
                            .iter()
                            .any(|a| matches!(a.unhidden(), Ability::Static { opts, .. } if opts.anywhere))
                    })
            }));
        }
        ids.extend(hyp.map(|(h, _)| h));
        for id in ids {
            if let Some(mut c) = self.base_chars(id) {
                if let Some((h, controller)) = hyp
                    && h == id
                {
                    c.controller = controller;
                    // 708.2: projected as it will be on the battlefield: a face-down object
                    // there is a 2/2 creature (in a library it has no characteristics at all), or
                    // has what the effect putting it there lists (`base_chars` gave it already).
                    if self.state.object(id).is_some_and(|o| o.face_down && !o.down_as.entering()) {
                        c.types = alloc::vec![tcg_ir::CardType::Creature];
                        c.power = Some(2);
                        c.toughness = Some(2);
                    }
                }
                partial.insert(id, Arc::new(c));
            }
        }
        let recorded = self.recorded(hyp);
        // Fast path: no static ability functions anywhere and no recorded effect.
        if recorded.is_empty()
            && !self.counters_give_statics(&partial)
            && self.instantiate(&partial, Pass::Exists, hyp, &[]).is_empty()
        {
            let mut partial = partial;
            self.apply_keyword_counters(&mut partial);
            self.apply_counters(&mut partial);
            let mut events = self.counter_rules(&partial);
            events.sort_by_key(|r| r.key);
            return Projection { chars: partial, events, ..Projection::default() };
        }
        let mut latched: Vec<Inst> = Vec::new();
        for layer in LAYERS {
            if layer == Layer::Ability {
                self.apply_keyword_counters(&mut partial);
            }
            // 613.4c: counters that modify power and toughness apply in layer 7c too: first, as
            // they depend on nothing, and an effect that reads a power they change depends on them
            // (613.8a); among independent modifications the order doesn't matter.
            if layer == Layer::PtModify {
                self.apply_counters(&mut partial);
            }
            // The effects whose existence, set and values can't change while the layers apply
            // (613.6: already applying; 611.2c-d: from a resolved spell or ability) are taken once
            // per layer; only the static abilities' effects are re-instantiated at each pick. (Taking
            // them all at each pick made a turn with hundreds of "until end of turn" effects crawl:
            // census r1, a random game activating Hyalopterous Lemure 373 times.)
            let mut fixed: Vec<Inst> = Vec::new();
            for l in &latched {
                if l.mods.iter().any(|m| layer_of(m) == Some(layer)) {
                    fixed.push(l.clone());
                }
            }
            for (inst, _) in &recorded {
                if inst.mods.iter().any(|m| layer_of(m) == Some(layer)) && !fixed.iter().any(|c| c.key == inst.key) {
                    fixed.push(inst.clone());
                }
            }
            let fixed_keys: alloc::collections::BTreeSet<_> = fixed.iter().map(|c| c.key).collect();
            let mut applied: alloc::collections::BTreeSet<(u8, u64, u32, u32)> = alloc::collections::BTreeSet::new();
            loop {
                let started: alloc::collections::BTreeSet<_> = latched.iter().map(|l| l.key).collect();
                let statics: Vec<Inst> = self
                    .instantiate(&partial, Pass::Layer(layer), hyp, &latched)
                    .into_iter()
                    .map(|(i, _)| i)
                    .filter(|i| {
                        !applied.contains(&i.key)
                            && !fixed_keys.contains(&i.key)
                            && i.mods.iter().any(|m| layer_of(m) == Some(layer))
                    })
                    .collect();
                let mut cands: Vec<&Inst> =
                    fixed.iter().filter(|c| !applied.contains(&c.key)).chain(statics.iter()).collect();
                if cands.is_empty() {
                    break;
                }
                cands.sort_by_key(|c| (c.timestamp, c.key));
                // 613.8: an effect waits for the effects it depends on; in a loop, timestamps.
                let pick = cands
                    .iter()
                    .position(|c| {
                        // 613.6: an effect that already started applying keeps applying to the same
                        // set; its existence and set can't depend on anything.
                        let fixed = started.contains(&c.key) || c.key.0 == 1;
                        // ... but in layer 7 what it does can, if its amounts aren't fixed.
                        if fixed && !Self::pt_reader(layer, c) {
                            return true;
                        }
                        !cands.iter().any(|d| d.key != c.key && self.depends(&partial, layer, c, d, hyp, fixed))
                    })
                    .unwrap_or(0);
                let inst = cands[pick].clone();
                self.apply_layer(&mut partial, layer, &inst);
                applied.insert(inst.key);
                if let Some(l) = latched.iter_mut().find(|l| l.key == inst.key) {
                    *l = inst;
                } else {
                    latched.push(inst);
                }
            }
            // 113.11: what an object can't have goes once every layer-6 effect has applied, a later one that
            // adds it included.
            if layer == Layer::Ability {
                for l in latched.iter().filter(|l| applied.contains(&l.key)) {
                    for m in &l.mods {
                        let Mod::CantHave(k) = m else { continue };
                        for s in &l.set {
                            if let Subject::Object(id) = s
                                && let Some(c) = partial.get_mut(id).map(Arc::make_mut)
                            {
                                c.abilities.retain(|a| !matches!(&a.def, AbilityRef::Keyword(x) if is_keyword(x, k)));
                            }
                        }
                    }
                }
            }
            // 205.3d: once the types are settled (an effect adding a subtype waits for one giving
            // the type, 613.8a), a subtype gained that corresponds to none of them goes.
            if layer == Layer::Type {
                for l in latched.iter().filter(|l| applied.contains(&l.key) && l.mods.iter().any(gains_subtypes)) {
                    for s in &l.set {
                        if let Subject::Object(id) = s
                            && let Some(c) = partial.get_mut(id).map(Arc::make_mut)
                        {
                            own_subtypes(c);
                        }
                    }
                }
            }
        }
        // Rules from the final abilities (arch: engine.chars.layers).
        let mut proj = Projection { chars: partial.clone(), ..Projection::default() };
        for (mut inst, rule) in self.instantiate(&partial, Pass::Final, hyp, &[]).into_iter().chain(recorded) {
            // 611.2c: only an effect changing characteristics or control fixes its set; a rule
            // effect ("creatures without flying can't block this turn") applies to whatever
            // matches as the game goes on.
            // The parts of one that does both are independent.
            if inst.key.0 == 1
                && let Rule::Affect { set, mods } = &rule
                && mods.iter().any(|m| layer_of(m).is_none())
                && (matches!(set, tcg_ir::Expr::Objects { .. }) || mods.iter().all(|m| layer_of(m).is_none()))
            {
                inst.set = self.subjects_env(&partial, inst.ctx, &inst.env, set);
            }
            match rule {
                Rule::Affect { mods, .. } => {
                    for m in mods.into_iter().filter(|m| layer_of(m).is_none()) {
                        for &s in &inst.set {
                            // 611.3a: `it` in the modification is the object it applies to.
                            let it = match s {
                                Subject::Object(o) => Some(o),
                                Subject::Player(_) => inst.ctx.it,
                            };
                            proj.legal.push(Legal {
                                subject: s,
                                rule: m.clone(),
                                ctx: Ctx { it, ..inst.ctx },
                                env: inst.env.clone(),
                            });
                        }
                    }
                }
                Rule::CostChange { spells, generic } => {
                    proj.cost_increases.push((spells, generic, inst.ctx, inst.env.clone()))
                }
                Rule::CostAdd { spells, cost } => proj.cost_additions.push((spells, cost, inst.ctx, inst.env.clone())),
                Rule::AsYouCascade { exiled, program } => {
                    proj.as_you_cascade.push((program, exiled, inst.ctx, inst.env.clone()))
                }
                Rule::AbilityCostChange { sources, generic, min_one, kind, targeting } => {
                    proj.ability_cost_changes.push(AbilityCostRule {
                        sources,
                        generic,
                        min_one,
                        kind,
                        targeting,
                        ctx: inst.ctx,
                        env: inst.env.clone(),
                    })
                }
                Rule::Forbid(ref pat) => {
                    let who = || match &pat.players {
                        Some(e) => self.eval_in(&|id| partial.get(&id).cloned(), inst.ctx, &inst.env, e).players(),
                        None => self.state.turn_order_from(PlayerId(0)),
                    };
                    match pat.kind {
                        EventKind::LoseGame => proj.cant_lose.extend(who()),
                        EventKind::WinGame => proj.cant_win.extend(who()),
                        _ => {}
                    }
                    proj.events.push(EventRule { key: inst.key, ctx: inst.ctx, env: inst.env, rule });
                }
                Rule::Replace { .. } | Rule::TriggerMod { .. } => {
                    proj.events.push(EventRule { key: inst.key, ctx: inst.ctx, env: inst.env, rule })
                }
            }
        }
        proj.events.extend(self.counter_rules(&partial));
        proj.events.sort_by_key(|r| r.key);
        proj
    }

    /// 613.8a: does `a` depend on `b` (same layer, applying `b` changes `a`'s existence or what it
    /// applies to)? Decided by applying `b` to a copy of the partial projection.
    pub(super) fn depends(&self, partial: &Partial, layer: Layer, a: &Inst, b: &Inst, hyp: Hyp, fixed: bool) -> bool {
        let reader = Self::pt_reader(layer, a);
        let mut trial = partial.clone();
        self.apply_layer(&mut trial, layer, b);
        // "… or what it does to any of the things it applies to": in layer 7, its amounts.
        if reader && self.pt_amounts(partial, layer, a) != self.pt_amounts(&trial, layer, a) {
            return true;
        }
        if fixed {
            return false; // its existence and affected set are fixed
        }
        let after = self.instantiate(&trial, Pass::Layer(layer), hyp, &[]);
        match after.iter().find(|(i, _)| i.key == a.key) {
            None => true,
            Some((i, _)) if i.set != a.set => true,
            // "… or what it does to any of the things it applies to": in layer 6, the abilities
            // `a` adds (a grant by query reads abilities other effects grant).
            Some(_) if layer == Layer::Ability => {
                let added = |base: &Partial| -> Vec<(AbilityRef, Vec<crate::value::Value>)> {
                    let mut with = base.clone();
                    self.apply_layer(&mut with, layer, a);
                    let mut out = Vec::new();
                    for s in &a.set {
                        let Subject::Object(id) = s else { continue };
                        let (Some(x), Some(y)) = (base.get(id), with.get(id)) else { continue };
                        // Counted, not by presence: an ability the object already has is still
                        // added again when instances add up (702.83b exalted: Turn to Frog on a
                        // Sublime Archangel looked like it changed what the other Archangel's
                        // grant does, so the grant waited for it and survived; found by XMage).
                        let mut have: Vec<&AbilityInst> = x.abilities.iter().collect();
                        for inst in &y.abilities {
                            match have.iter().position(|z| z.def == inst.def && z.args == inst.args) {
                                Some(i) => {
                                    have.remove(i);
                                }
                                None => out.push((inst.def.clone(), inst.args.clone())),
                            }
                        }
                    }
                    out
                };
                added(partial) != added(&trial)
            }
            // … in layer 2, who it gives control to ("you control enchanted creature" on an Aura
            // whose own control changes).
            Some((i, _)) if layer == Layer::Control && i.ctx.you != a.ctx.you => {
                let given = |base: &Partial, inst: &Inst| -> Vec<Option<PlayerId>> {
                    let mut with = base.clone();
                    self.apply_layer(&mut with, layer, inst);
                    let of = |s: &Subject| match s {
                        Subject::Object(id) => with.get(id).map(|c| c.controller),
                        _ => None,
                    };
                    a.set.iter().map(of).collect()
                };
                given(partial, a) != given(&trial, i)
            }
            Some(_) => false,
        }
    }
}
