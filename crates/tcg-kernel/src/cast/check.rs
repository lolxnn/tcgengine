//! Castability: what a player may do with priority (117.1a), and why not (601.3, 602.5): the
//! checks, the ways and modes a card offers, and the total costs.

use super::*;

impl Game {
    /// 601.3, 117.1a, 307.1: cards `p` may begin to cast now.
    pub(crate) fn castable(&self, p: PlayerId) -> Vec<ObjectId> {
        let st = &self.state;
        // 601.3: and cards a permission lets them cast from another zone (flashback, "you may
        // cast this card from your graveyard"); cards a rule lets them cast from the top of
        // their library (Garruk's Horde).
        let from_graveyard = st.player(p).graveyard.iter().chain(st.exile()).copied().filter(|&o| {
            // 601.3: a permission applies to the player it was given to (`permissions` reads
            // that), whoever owns the card (Dauthi Voidwalker; found by XMage: an opponent's
            // exiled card needed a play permission too).
            (!self.permissions(p, o).is_empty() || st.on_adventure(o, p))
                || self.prepare_caster(o) == Some(p)
                || self.spell_permission(p, o)
                // 702.127a: an aftermath half, from its owner's graveyard.
                || st.object(o).is_some_and(|x| {
                    x.zone == Zone::Graveyard && x.owner == p && self.aftermath_half(x.card).is_some()
                })
        });
        // 903.8: a commander its owner may cast from the command zone.
        let from_graveyard =
            from_graveyard.chain(st.command().iter().copied().filter(|&o| st.commander_of(o) == Some(p)));
        let top: Vec<ObjectId> = st
            .player(p)
            .library
            .last()
            .copied()
            .filter(|&o| {
                // 601.3e: the card, or a face it can be cast as (an Adventure, a back face).
                [CastFace::Front, CastFace::Adventure, CastFace::Back, CastFace::Bestow, CastFace::Prototype]
                    .into_iter()
                    .any(|f| !self.top_permissions(p, o, f).is_empty())
                    || !self.top_permissions_down(p, o).is_empty()
            })
            .into_iter()
            .collect();
        let from_graveyard = from_graveyard.chain(top);
        st.player(p).hand.iter().copied().chain(from_graveyard).filter(|&o| self.cast_check(p, o).is_ok()).collect()
    }

    /// Why `p` can't begin to cast `o` now (the first rule that stops it), or `Ok` if they can:
    /// the checks `castable` makes, in its order. The zone permission (601.3) is the caller's.
    pub(crate) fn cast_check(&self, p: PlayerId, o: ObjectId) -> Result<(), Unplayable> {
        let st = &self.state;
        let Some(c) = self.chars(o) else { return Err(Unplayable::Unsupported) };
        if c.is(CardType::Land) {
            return self.land_face_down_check(p, o);
        }
        if self.db.support(st.object(o).expect("card").card).is_some_and(|s| s.is_err()) {
            return Err(Unplayable::Unsupported);
        }
        // 716.3a: each way is judged by its own characteristics: the card's, or its Adventure's.
        // 712.8c: and a modal double-faced card's by the face it is cast as.
        let modes = self.cast_modes(p, o);
        let mut faces: Vec<CastFace> = modes.iter().map(|m| m.face).collect();
        faces.retain(|f| *f != CastFace::Front);
        faces.dedup();
        let mut r = self.way_check(p, o, CastFace::Front);
        for f in faces {
            if r.is_ok() {
                break;
            }
            if self.way_check(p, o, f).is_ok() {
                r = Ok(());
            }
        }
        // 702.190a: or a way used any time an instant could be cast.
        if r.is_err() {
            for m in modes.iter().filter(|m| m.instant) {
                if self.mode_check(p, o, m).is_ok() {
                    return Ok(());
                }
            }
        }
        r
    }

    /// `way_check` for one way of casting `o`, with its own timing (702.190a).
    pub(crate) fn mode_check(&self, p: PlayerId, o: ObjectId, m: &CastMode) -> Result<(), Unplayable> {
        let was = self.instant_way.replace(m.instant);
        let r = self.way_check(p, o, m.face);
        self.instant_way.set(was);
        r
    }

    /// 305.9, 702.37c, 702.168b: a land card is never cast as itself, but with morph or disguise it may be cast
    /// face down: that is judged by the 2/2 creature card it becomes (708.4), not by the land.
    fn land_face_down_check(&self, p: PlayerId, o: ObjectId) -> Result<(), Unplayable> {
        let st = &self.state;
        let x = st.object(o).expect("card");
        let Some((_, _, down_as)) = self.morph(x.card).filter(|_| !x.face_down) else {
            return Err(Unplayable::Land);
        };
        let mods = self.legal_mods_env(Subject::Player(p));
        self.probe_down.set(Some(down_as));
        let (flash, cant) = self.judged_as(p, o, CastFace::Front, || {
            let any = |ok: &dyn Fn(&Mod, Ctx, &[Value]) -> bool| mods.iter().any(|(m, ctx, env)| ok(m, *ctx, env));
            (
                any(&|m, ctx, env| matches!(m, Mod::FlashFor(pred) if self.matches(ctx, env, o, pred))),
                any(&|m, ctx, env| self.cast_forbidden(p, m, ctx, env, o)),
            )
        });
        self.probe_down.set(None);
        if !flash {
            if p != st.active() || !st.step().is_some_and(crate::state::Step::is_main) {
                return Err(Unplayable::SorceryTiming);
            }
            if !st.stack().is_empty() {
                return Err(Unplayable::StackNotEmpty);
            }
        }
        if cant {
            return Err(Unplayable::CantCast);
        }
        if self.payable_modes(p, o, None).is_empty() {
            return Err(Unplayable::CantPay);
        }
        Ok(())
    }

    /// 601.2a, 702.62c: whether `p` could begin to cast `o` now, by putting it onto the stack:
    /// its timing (an instant, flash, or a sorcery's main phase with an empty stack) and the
    /// rules forbidding it to be cast. Targets and costs come later (601.2c, 601.2h).
    pub(crate) fn begin_check(&self, p: PlayerId, o: ObjectId) -> Result<(), Unplayable> {
        let st = &self.state;
        let Some(c) = self.chars(o) else { return Err(Unplayable::Unsupported) };
        if c.is(CardType::Land) {
            return Err(Unplayable::Land);
        }
        let flash_for = self
            .legal_mods_env(Subject::Player(p))
            .iter()
            .any(|(m, ctx, env)| matches!(m, Mod::FlashFor(pred) if self.matches(*ctx, env, o, pred)));
        if !(c.is(CardType::Instant) || c.has("flash") || flash_for) {
            if p != st.active() || !st.step().is_some_and(crate::state::Step::is_main) {
                return Err(Unplayable::SorceryTiming);
            }
            if !st.stack().is_empty() {
                return Err(Unplayable::StackNotEmpty);
            }
        }
        if self.legal_mods_env(Subject::Player(p)).iter().any(|(m, ctx, env)| self.cast_forbidden(p, m, *ctx, env, o)) {
            return Err(Unplayable::CantCast);
        }
        Ok(())
    }

    /// 101.2, 601.3: whether a rule on `p` forbids casting `o`: "can't cast [PRED] spells", or "can't
    /// cast more than N [PRED] spells each turn" once `p` has cast N of them this turn, each judged as
    /// it was cast (608.2i).
    pub(crate) fn cast_forbidden(&self, p: PlayerId, m: &Mod, ctx: Ctx, env: &[Value], o: ObjectId) -> bool {
        match m {
            Mod::CantCast(pred) => self.matches(ctx, env, o, pred),
            Mod::CantCastMore { pred, more_than } => {
                self.matches(ctx, env, o, pred) && self.casts_this_turn(p, ctx, env, pred) >= *more_than as usize
            }
            _ => false,
        }
    }

    /// 205.4e: whether `p` controls a legendary creature or a legendary planeswalker, which a
    /// legendary instant or sorcery spell needs to be cast.
    pub(crate) fn controls_legendary_hero(&self, p: PlayerId) -> bool {
        self.state.battlefield().iter().any(|&x| {
            self.chars(x).is_some_and(|ch| {
                ch.controller == p
                    && ch.supertypes.contains(&tcg_ir::Supertype::Legendary)
                    && (ch.is(CardType::Creature) || ch.is(CardType::Planeswalker))
            })
        })
    }

    /// 205.4e: a legendary instant or sorcery spell `p` may not cast now (`o` as the spell it
    /// would become, 601.3e).
    pub(crate) fn legendary_spell_blocked(&self, p: PlayerId, o: ObjectId) -> bool {
        self.chars(o).is_some_and(|c| {
            (c.is(CardType::Instant) || c.is(CardType::Sorcery)) && c.supertypes.contains(&tcg_ir::Supertype::Legendary)
        }) && !self.controls_legendary_hero(p)
    }

    /// How many spells matching `pred` `p` has cast this turn, each as it was cast (608.2i).
    fn casts_this_turn(&self, p: PlayerId, ctx: Ctx, env: &[Value], pred: &tcg_ir::Pred) -> usize {
        let log = self.state.log();
        let start = log.iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
        // The caster is bound past the rule's own bindings, then compared.
        let caster = env.len();
        let mut pat = tcg_ir::EventPattern::new(tcg_ir::EventKind::Cast);
        pat.object_pred = Some(pred.clone());
        pat.player = Some(tcg_ir::Bind(caster as u16));
        let mut env = env.to_vec();
        env.push(Value::None);
        self.turn_matches(&pat, ctx, &env, start, log.len())
            .iter()
            .filter(|(e, _)| e.get(caster) == Some(&Value::Player(p)))
            .count()
    }

    /// `cast_check` for one way of casting `o`: normally, or (716.3a) as its Adventure.
    pub(crate) fn way_check(&self, p: PlayerId, o: ObjectId, way: CastFace) -> Result<(), Unplayable> {
        let st = &self.state;
        let card = st.object(o).expect("card").card;
        let face = match way {
            // 719.5: a prototyped spell keeps the card's types and abilities (timing, flash).
            CastFace::Front | CastFace::Prototype => card,
            CastFace::Adventure => self.db.adventure_of(card).expect("an Adventure"),
            CastFace::Back => self.db.back_of(card).expect("a back face"),
            CastFace::Bestow => self.db.bestow_of(card).expect("a bestow card"),
            CastFace::Half(h) => {
                let (l, r) = self.db.halves_of(card).expect("a split card");
                if h == 0 { l } else { r }
            }
        };
        let adventure = !matches!(way, CastFace::Front | CastFace::Prototype);
        let d = self.db.def(face);
        // 601.3e: a face-down card outside the battlefield (foretold, Praetor's Grasp) has no
        // characteristics there; it is judged as the spell it would become: its card's.
        let hidden = st.object(o).is_some_and(|x| x.face_down && x.zone != Zone::Battlefield);
        let c = if adventure || hidden { None } else { self.chars(o) };
        let is = |t: CardType| c.as_ref().map_or(d.has_type(t), |c| c.is(t));
        // 305.9: a land is never cast, nor a card exiled face down that is one (no characteristics).
        if is(CardType::Land) {
            return if way == CastFace::Front { self.land_face_down_check(p, o) } else { Err(Unplayable::Land) };
        }
        let has_flash = c.as_ref().map_or_else(
            || d.abilities.iter().any(|a| matches!(a, Ability::Keyword(k, _) if k == "flash")),
            |c| c.has("flash"),
        );
        // 601.3e, 702.103d: cast as another face (or bestowed), only its characteristics as that
        // spell count for what may be cast, and when.
        let probed = |f: &dyn Fn() -> bool| {
            if way != CastFace::Front || hidden { self.judged_as(p, o, way, f) } else { f() }
        };
        let judged = |ok: &dyn Fn(&Mod, Ctx, &[Value]) -> bool| {
            let mods = self.legal_mods_env(Subject::Player(p));
            probed(&|| mods.iter().any(|(m, ctx, env)| ok(m, *ctx, env)))
        };
        let cant = judged(&|m, ctx, env| self.cast_forbidden(p, m, ctx, env, o));
        // 702.8a: flash lets a spell be cast any time an instant could be; 601.3b: so does an
        // effect letting the player cast it as though it had flash.
        let flash_for = judged(&|m, ctx, env| matches!(m, Mod::FlashFor(pred) if self.matches(ctx, env, o, pred)));
        // 702.190a: or the way judged may be used any time an instant could be cast.
        let instant_way = self.instant_way.get();
        if !(is(CardType::Instant) || has_flash || flash_for || instant_way) || self.plot_timing(p, o) {
            if p != st.active() || !st.step().is_some_and(crate::state::Step::is_main) {
                return Err(Unplayable::SorceryTiming);
            }
            if !st.stack().is_empty() {
                return Err(Unplayable::StackNotEmpty);
            }
        }
        // 101.2: "can't cast" rules on the player (split second).
        if cant {
            return Err(Unplayable::CantCast);
        }
        // 205.4e: a legendary instant or sorcery spell only while its caster controls a legendary
        // creature or a legendary planeswalker (judged as the spell it would become, 601.3e).
        let legendary = |s: &[tcg_ir::Supertype]| s.contains(&tcg_ir::Supertype::Legendary);
        if (is(CardType::Instant) || is(CardType::Sorcery))
            && c.as_ref().map_or(legendary(&d.supertypes), |c| legendary(&c.supertypes))
            && !self.controls_legendary_hero(p)
        {
            return Err(Unplayable::CantCast);
        }
        let ctx = Ctx { this: o, you: p, it: None };
        let spell = if adventure {
            d.abilities.iter().find_map(|a| match a {
                Ability::Spell(p) => Some(p),
                _ => None,
            })
        } else {
            self.spell_program(o).map(|(_, p)| p)
        };
        // 601.2a, 601.2c: targets are chosen once the card is a spell on the stack, so "spells"
        // see it (protection from spells: Emrakul, the World Anew; found by XMage).
        self.casting_probe.set(Some(o));
        let (header_ok, extra) = match spell {
            Some(prog) => (
                // (With a text of its own for an alternative cost, each way is judged: `payable_modes`.)
                d.abilities.iter().any(|a| matches!(a, Ability::Spell(p) if p.header.via.is_some()))
                    || self.targets_possible(ctx, &[], &prog.header.targets)
                        && self.some_mode_possible(ctx, &prog.header),
                prog.header.additional_cost.clone(),
            ),
            // A permanent spell: an Aura targets what it will enchant (303.4a).
            None => (self.targets_possible(ctx, &[], &self.aura_targets(face)), self.card_additional_cost(face)),
        };
        // 601.2b: X is announced before targets are chosen, and they may depend on it ("target
        // creature card with mana value X"): with X in the cost their existence is checked when
        // they're chosen, as for activated abilities (602.2b). Found by XMage's Postmortem Lunge
        // test: the spell was never offered.
        // Offered only if some X the player could pay has a target (else every attempt would be
        // rolled back).
        let x_cost = match (way, &self.db.def(card).bestow) {
            (CastFace::Bestow, Some((_, cost))) => cost.mana.is_some_and(|m| m.x > 0),
            _ => d.mana_cost.is_some_and(|m| m.x > 0),
        };
        let least_x = || {
            let targets = match spell {
                Some(prog) => prog.header.targets.clone(),
                None => self.aura_targets(face),
            };
            (0..=self.mana_potential(p).min(40)).find(|&x| {
                self.x_probe.set(Some((o, x)));
                let ok = self.targets_possible(ctx, &[], &targets)
                    && spell.is_none_or(|prog| self.some_mode_possible(ctx, &prog.header));
                self.x_probe.set(None);
                ok
            })
        };
        // The least X that has the targets: the spell must be payable with it (else every attempt is rolled back:
        // Blue Sun's Twilight, its only target of mana value 2, was offered with mana for X = 0 only).
        let least = if header_ok {
            Some(0)
        } else if x_cost {
            least_x()
        } else {
            None
        };
        self.casting_probe.set(None);
        let Some(least) = least else {
            return Err(Unplayable::NoTargets);
        };
        let x_symbols = match (way, &self.db.def(card).bestow) {
            (CastFace::Bestow, Some((_, cost))) => cost.mana.map_or(0, |m| m.x),
            _ => d.mana_cost.map_or(0, |m| m.x),
        };
        let mut extra = extra;
        if least > 0 {
            let c = extra.get_or_insert_with(Cost::default);
            c.mana.get_or_insert_with(ManaCost::default).generic += least * x_symbols;
        }
        // 700.2h, 702.172a: with costs on its modes, payable with some mode's cost added.
        let ways: Vec<Option<Cost>> = match spell.filter(|prog| !prog.header.mode_costs.is_empty()) {
            Some(prog) => prog
                .header
                .mode_costs
                .iter()
                .map(|mc| match mc {
                    Some(mc) => {
                        let mut c = extra.clone().unwrap_or_default();
                        add_cost(&mut c, mc);
                        Some(c)
                    }
                    None => extra.clone(),
                })
                .collect(),
            None => vec![extra],
        };
        if !ways
            .iter()
            .any(|e| self.payable_modes(p, o, e.as_ref()).iter().any(|m| m.face == way && (!instant_way || m.instant)))
        {
            return Err(Unplayable::CantPay);
        }
        Ok(())
    }

    /// 601.2c, 115.1: whether each target slot that needs a target has a candidate. A slot
    /// that may take none ("up to three") needs nothing; one whose candidates depend on an
    /// earlier choice (cards in the targeted player's graveyard) needs one for some choice of that
    /// target; with more it depends on, it is checked when it's chosen.
    pub(super) fn targets_possible(&self, ctx: Ctx, env: &[Value], slots: &[tcg_ir::Target]) -> bool {
        slots.iter().enumerate().all(|(i, t)| {
            if t.min == 0 || t.mode.is_some() {
                return true;
            }
            // The names it reads (`Expr::Var`).
            struct Reads(Vec<tcg_ir::Bind>);
            impl tcg_ir::Visitor for Reads {
                fn expr(&mut self, e: &tcg_ir::Expr) {
                    if let tcg_ir::Expr::Var(b) = e {
                        self.0.push(*b);
                    }
                }
            }
            let mut reads = Reads(Vec::new());
            tcg_ir::Visit::visit(&t.from, &mut reads);
            let reads = reads.0;
            // Every name it reads has its value already (a keyword's arguments, its predicate among them):
            // judged now. A name still unknown (an earlier target, a cost's choice) is judged below or later.
            let known = reads.iter().all(|b| {
                !slots[..i].iter().any(|e| e.bind == *b)
                    && env.get(usize::from(b.0)).is_some_and(|v| !matches!(v, Value::None))
            });
            if known {
                return !target_candidates(self, ctx, env, &t.from).is_empty();
            }
            // Goblin Welder: an artifact whose controller has an artifact card in their graveyard.
            let earlier = slots[..i].iter().find(|e| {
                e.min == 1
                    && e.max == 1
                    && e.count.is_none()
                    && e.mode.is_none()
                    && reads.contains(&e.bind)
                    && reads.iter().all(|b| *b == e.bind)
            });
            let Some(e) = earlier else { return true };
            let bind = usize::from(e.bind.0);
            target_candidates(self, ctx, env, &e.from).into_iter().any(|c| {
                let mut env = env.to_vec();
                env.resize(env.len().max(bind + 1), Value::None);
                env[bind] = match c {
                    TargetChoice::Object(o) => Value::Object(o),
                    TargetChoice::Player(p) => Value::Player(p),
                };
                target_candidates(self, ctx, &env, &t.from).iter().any(|x| *x != c || !t.other_than.contains(&e.bind))
            })
        })
    }

    /// 700.2a: a mode whose targets can't be chosen can't be chosen, so a modal spell needs as
    /// many modes it could choose as it must ("choose two": two; otherwise one).
    pub(super) fn some_mode_possible(&self, ctx: Ctx, h: &tcg_ir::Header) -> bool {
        if h.modes == 0 {
            return true;
        }
        let possible = (1..=h.modes)
            .filter(|&m| {
                h.targets.iter().filter(|t| t.mode == Some(m)).all(|t| {
                    t.min == 0
                        || tcg_ir::reads_binding(&t.from)
                        || !target_candidates(self, ctx, &[], &t.from).is_empty()
                })
            })
            .count() as u32;
        possible >= h.modes_count.map_or(1, u32::from)
    }

    /// 601.2c: whether choosing mode `m` (a number, or a bitmask with `modes_any`) leaves every
    /// target slot of the chosen modes a candidate. Choosing one that doesn't is legal, but the
    /// cast is then undone (734); the legal moves offer only the ones that can finish.
    /// 601.2b-c, 602.2b: whether announcing `x` leaves every target slot that needs one a
    /// candidate ("counter target spell with mana value X"). Announcing an X that doesn't is legal,
    /// but the cast is then undone (734); like modes, the legal moves offer only the X values that
    /// can finish (all of them if none can, as the rules allow).
    pub(crate) fn x_targets_possible(&self, c: &super::CastFrame, x: u32) -> bool {
        let slots: Vec<tcg_ir::Target> = match &c.rule {
            Some(p) => p.header.targets.clone(),
            None => self.targets_of(c.key),
        }
        .into_iter()
        .filter(|t| t.mode.is_none())
        .collect();
        let ctx = Ctx { this: c.object.unwrap_or(c.from), you: c.player, it: None };
        let saved = self.x_probe.replace(Some((ctx.this, x)));
        let ok = self.targets_possible(ctx, &[], &slots);
        self.x_probe.set(saved);
        // An X no object of a cost's filter meets can't be paid (118.3).
        let (parts, spell_or_ability) = self.frame_cost_parts(c);
        let ctx = Ctx { this: c.from, ..ctx };
        ok && self.filter_x_payable(ctx, &parts, x, spell_or_ability)
    }

    /// 601.2b, 602.2b: the parts other than mana of the cost being announced: an ability's activation
    /// cost; a spell's additional cost and the alternative cost it's cast for; none for a trigger.
    /// And whether it is the cost of a spell or ability (not of a special action, 116.1).
    pub(super) fn frame_cost_parts(&self, c: &super::CastFrame) -> (Vec<CostPart>, bool) {
        match (c.ability, &c.trigger) {
            (_, Some(_)) => (Vec::new(), true),
            (Some(i), None) => match self.db.def(c.key.card).abilities.get(i as usize).map(Ability::unhidden) {
                Some(Ability::Activated { cost, opts, .. }) => (cost.parts.clone(), !opts.special),
                _ => (Vec::new(), true),
            },
            (None, None) => {
                let additional = match self.header(c.key) {
                    Some(p) => p.header.additional_cost.clone(),
                    None => self.card_additional_cost(c.key.card),
                };
                let alternative = c.mode.as_ref().and_then(|m| m.alt.clone());
                // 700.2h: and the costs of the modes chosen.
                let modes = match (c.object, self.frame_header(c)) {
                    (Some(o), Some(h)) => self.chosen_mode_costs(o, &h),
                    _ => Vec::new(),
                };
                (additional.into_iter().chain(alternative).chain(modes).flat_map(|a| a.parts).collect(), true)
            }
        }
    }

    /// 700.2: whether `m` (a set of modes as a bitmask, or a mode's number when one mode is chosen; 0 none,
    /// which the question's minimum allows or not) is a choice the rules allow: as many modes as it says
    /// (700.2d), a repeated mode's copies in order, the pawprints (700.2i), no mode this object's ability chose
    /// before when it says so, and the chosen modes' costs payable with the rest of the cost (700.2h).
    pub(crate) fn mode_set_legal(&self, c: &super::CastFrame, h: &tcg_ir::Header, m: u32) -> bool {
        if m == 0 {
            return true;
        }
        let set = h.entwine || h.modes_any && !self.modes_single(c, h);
        let mask = if set { m } else { 1u32 << (m - 1) };
        if set {
            let all = (1u32 << h.modes) - 1;
            let ones = m.count_ones();
            if let Some(n) = h.modes_count {
                if !(ones == u32::from(n) || h.entwine && m == all) {
                    return false;
                }
            } else if h.entwine && !(ones == 1 || m == all) {
                return false;
            }
            // 700.2: "choose one; if COND, choose all instead": all of them when it holds, else one.
            if let Some(every) = self.modes_all(c, h)
                && (if every { m != all } else { ones != 1 })
            {
                return false;
            }
            if h.modes_up_to.is_some_and(|n| ones > u32::from(n)) {
                return false;
            }
            // 700.2d: a mode chosen again is the next copy of its run.
            if (1..h.mode_of.len())
                .any(|k| m >> k & 1 == 1 && h.mode_of[k] == h.mode_of[k - 1] && m >> (k - 1) & 1 == 0)
            {
                return false;
            }
            if let Some(total) = h.pawprint_total {
                let paws: u32 =
                    h.pawprints.iter().enumerate().filter(|(k, _)| m >> k & 1 == 1).map(|(_, p)| u32::from(*p)).sum();
                if paws > u32::from(total) {
                    return false;
                }
            }
        }
        if let Some(this_turn) = h.unchosen
            && self.state.modes_chosen(c.from, c.key.ability, this_turn) & mask != 0
        {
            return false;
        }
        // 700.2h: the chosen modes' costs, with the spell's mana cost (or the alternative cost) and its other
        // additional costs.
        if !h.mode_costs.is_empty()
            && let Some(object) = c.object
        {
            let (parts, _) = self.frame_cost_parts(c);
            let mana = match c.mode.as_ref().and_then(|w| w.alt.as_ref()) {
                Some(a) => a.mana.unwrap_or_default(),
                None => self.chars(object).and_then(|x| x.mana_cost).unwrap_or_default(),
            };
            let mut cost = Cost { mana: Some(mana), parts: tcg_ir::unbound(&parts) };
            for (k, mc) in h.mode_costs.iter().enumerate() {
                if let Some(mc) = mc.as_ref().filter(|_| mask >> k & 1 == 1) {
                    add_cost(&mut cost, mc);
                }
            }
            let ctx = Ctx { this: object, you: c.player, it: None };
            if self.afford(c.player, ctx, &cost, Some(object), true) == Afford::Unpayable {
                return false;
            }
        }
        true
    }

    /// 700.2: the answers to the mode question the rules allow, from `min` to `max` (`mode_set_legal`).
    pub(crate) fn mode_sets(&self, c: &super::CastFrame, min: u32, max: u32) -> Vec<u32> {
        let sets: Vec<u32> = match self.frame_header(c) {
            Some(h) => (min..=max).filter(|&m| self.mode_set_legal(c, &h, m)).collect(),
            None => (min..=max).collect(),
        };
        // A triggered ability with none is removed from the stack as it would be put there; a spell or
        // activated ability isn't offered then (castability), and an answer is always given.
        if sets.is_empty() && !c.is_trigger() { (min..=max).collect() } else { sets }
    }

    /// 700.2h, 702.172a: the costs of the modes chosen for this spell, once they are.
    pub(crate) fn chosen_mode_costs(&self, object: ObjectId, h: &tcg_ir::Header) -> Vec<Cost> {
        let Some(b) = h.mode.filter(|_| !h.mode_costs.is_empty()) else { return Vec::new() };
        let Some(Value::Int(m)) = self.state.stack_data(object).and_then(|d| d.env.get(usize::from(b.0)).cloned())
        else {
            return Vec::new();
        };
        let m = m as u32;
        let mask = if h.modes_any || h.entwine { m } else { 1u32.checked_shl(m.wrapping_sub(1)).unwrap_or(0) };
        h.mode_costs.iter().enumerate().filter(|(k, _)| mask >> k & 1 == 1).filter_map(|(_, c)| c.clone()).collect()
    }

    pub(crate) fn mode_targets_possible(&self, c: &super::CastFrame, m: u32) -> bool {
        let Some(h) = self.frame_header(c) else { return true };
        let all = match &c.rule {
            Some(p) => p.header.targets.clone(),
            None => self.targets_of(c.key),
        };
        let ctx = Ctx { this: c.object.unwrap_or(c.from), you: c.player, it: None };
        let possible = || {
            all.iter().filter(|t| t.mode.is_some() && super::mode_applies(t.mode, Some(m), h.modes_any)).all(|t| {
                t.min == 0 || tcg_ir::reads_binding(&t.from) || !target_candidates(self, ctx, &[], &t.from).is_empty()
            })
        };
        // 601.2b: X is announced after the mode: with an X to announce, some X the player could
        // pay must have the targets.
        let of_mana = |m: Option<&ManaCost>| m.is_some_and(|m| m.x > 0).then(|| self.mana_potential(c.player));
        let most_x = match c.ability {
            None => of_mana(self.db.def(c.key.card).mana_cost.as_ref()),
            Some(i) => match self.db.def(c.key.card).abilities.get(i as usize).map(Ability::unhidden) {
                Some(Ability::Activated { cost, opts, .. }) => of_mana(cost.mana.as_ref())
                    .or_else(|| self.most_x_of_parts(c.player, c.from, &cost.parts, !opts.special)),
                _ => None,
            },
        };
        possible()
            || (c.trigger.is_none()
                && most_x.is_some_and(|most| {
                    (0..=most.min(40)).any(|x| {
                        self.x_probe.set(Some((ctx.this, x)));
                        let ok = possible();
                        self.x_probe.set(None);
                        ok
                    })
                }))
    }
}
