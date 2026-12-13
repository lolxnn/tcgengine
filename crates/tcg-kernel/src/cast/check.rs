//! Castability: what a player may do with priority (117.1a), and why not (601.3, 602.5): the
//! checks, the ways and modes a card offers, and the total costs.

use super::*;

/// 709.3a: in a split card's cost, "its mana cost": the mana cost of the half being cast, not yet known
/// (`fix_cost` leaves it, `cast_modes` fills it in for each half). Never in a compiled cost.
const HALF_COST: CostPart = CostPart::Mana(tcg_ir::Expr::This);

/// The X looked at for a filter that reads it ("a card with mana value X").
pub(super) const MOST_FILTER_X: core::ops::RangeInclusive<u32> = 0..=40;

/// 107.3a: whether a part that moves objects takes those matching the announced X ("discard a card
/// with mana value X").
pub(super) fn part_filter_reads_x(part: &CostPart) -> bool {
    let (CostPart::Sacrifice { from, .. }
    | CostPart::Discard { from, .. }
    | CostPart::ExileFrom { from, .. }
    | CostPart::ReturnToHand { from, .. }) = part
    else {
        return false;
    };
    // (As the IR prints: the expression `X`, a word of its own.)
    alloc::format!("{from:?}").split(|c: char| !c.is_alphanumeric()).any(|w| w == "X")
}

/// Puts `own`, the mana cost of what the card is cast as, where the cost says "its mana cost".
fn own_cost(cost: &mut Cost, own: &ManaCost) {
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
    fn via_program(&self, card: crate::db::CardId, via: Option<&str>) -> Option<(u16, &Program)> {
        self.db.def(card).abilities.iter().enumerate().find_map(|(i, a)| match a {
            Ability::Spell(p) if p.header.via.as_deref() == via => Some((i as u16, p)),
            _ => None,
        })
    }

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

    /// 601.3e: the rules that let `p` cast the top card of their library as this face, judged as the spell it
    /// would become (its colors, its chosen type, changeling, not only its printed types): the additional
    /// cost each sets, if any (118.8), each once, with the once-each-turn limit it carries (601.3).
    fn top_permissions(&self, p: PlayerId, o: ObjectId, face: CastFace) -> Vec<(Option<Cost>, Limits)> {
        let Some(card) = self.state.object(o).map(|x| x.card) else { return Vec::new() };
        let has = match face {
            CastFace::Front => true,
            CastFace::Adventure => self.db.adventure_of(card).is_some(),
            CastFace::Back => self.db.def(card).modal && self.db.back_of(card).is_some(),
            CastFace::Bestow => self.db.bestow_of(card).is_some(),
            CastFace::Prototype => self.db.prototype_of(card).is_some(),
            _ => false,
        };
        let mut out = Vec::new();
        if !has {
            return out;
        }
        for (m, ctx, env) in self.legal_mods_env(Subject::Player(p)) {
            let limit = match &m {
                Mod::CastFromTop(_, _, true) => match self.each_turn_limit(ctx.this, &m) {
                    Some(l) => vec![l],
                    None => continue,
                },
                _ => Vec::new(),
            };
            let (pred, additional) = match m {
                Mod::PlayFromTop(pred) => (pred, None),
                Mod::CastFromTop(pred, additional, _) => (pred, additional),
                _ => continue,
            };
            if self.judged_as(p, o, face, || self.matches(ctx, &env, o, &pred)) {
                let way = (additional.map(|c| self.fix_cost(ctx, &env, c)), limit);
                if !out.contains(&way) {
                    out.push(way);
                }
            }
        }
        out
    }

    /// 601.3e, 702.37c: the same for the top card cast face down (morph, disguise), judged as the face-down
    /// spell it would be: Assemble the Players casts a 6/6 morph card face down (its ruling).
    fn top_permissions_down(&self, p: PlayerId, o: ObjectId) -> Vec<(Option<Cost>, Limits)> {
        let Some(x) = self.state.object(o).filter(|x| !x.face_down) else { return Vec::new() };
        let Some((_, _, down_as)) = self.morph(x.card) else { return Vec::new() };
        let down = self.probe_down.replace(Some(down_as));
        let r = self.top_permissions(p, o, CastFace::Front);
        self.probe_down.set(down);
        r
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

    /// 601.3e: whether a permission "you may cast [PRED] spells from …" (`may-cast :as-spell`) covers `o` for `p`
    /// where it is (its ways are judged in `cast_modes`).
    fn spell_permission(&self, p: PlayerId, o: ObjectId) -> bool {
        let Some(zone) = self.state.object(o).map(|x| x.zone) else { return false };
        self.legal_mods_env(Subject::Object(o)).iter().any(|(m, ctx, _)| {
            ctx.you == p
                && matches!(m, Mod::MayCast { from, as_spell: Some(_), .. } if crate::interp::zone_of(*from) == zone)
        })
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
            let from = alloc::format!("{:?}", t.from);
            // Every name it reads has its value already (a keyword's arguments, its predicate among them):
            // judged now. A name still unknown (an earlier target, a cost's choice) is judged below or later.
            let known = from.split("Var(Bind(").skip(1).all(|r| {
                r.split(')').next().and_then(|n| n.parse::<usize>().ok()).is_some_and(|b| {
                    !slots[..i].iter().any(|e| usize::from(e.bind.0) == b)
                        && env.get(b).is_some_and(|v| !matches!(v, Value::None))
                })
            });
            if known {
                return !target_candidates(self, ctx, env, &t.from).is_empty();
            }
            // Goblin Welder: an artifact whose controller has an artifact card in their graveyard.
            let earlier = slots[..i].iter().find(|e| {
                let var = alloc::format!("Var({:?})", e.bind);
                e.min == 1
                    && e.max == 1
                    && e.count.is_none()
                    && e.mode.is_none()
                    && from.contains(&var)
                    && !from.replace(&var, "").contains("Var(")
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
    fn some_mode_possible(&self, ctx: Ctx, h: &tcg_ir::Header) -> bool {
        if h.modes == 0 {
            return true;
        }
        let possible = (1..=h.modes)
            .filter(|&m| {
                h.targets.iter().filter(|t| t.mode == Some(m)).all(|t| {
                    t.min == 0
                        || alloc::format!("{:?}", t.from).contains("Var(")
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
                t.min == 0
                    || alloc::format!("{:?}", t.from).contains("Var(")
                    || !target_candidates(self, ctx, &[], &t.from).is_empty()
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

    /// "You may play that card", "you may play lands from …": an effect lets `p` play `o` as a land
    /// from the zone it's in.
    pub(crate) fn may_play_land(&self, p: PlayerId, o: ObjectId) -> bool {
        // 401.5: the top card of their library.
        if self.state.player(p).library.last() == Some(&o) && self.lands_from_top(p) {
            return true;
        }
        self.legal_mods_env(Subject::Object(o))
            .iter()
            .any(|(m, ctx, _)| matches!(m, Mod::MayPlay | Mod::MayPlayFree | Mod::MayPlayLand) && ctx.you == p)
    }

    /// For a page: the zone a card `p` may play from outside their hand is in, and the objects whose
    /// effects let them (601.3 permissions to cast or play it; 401.5, 601.3e: the top of their
    /// library). The sources are empty when a rule of the card itself lets them (flashback,
    /// foretell, plot, a commander). None for a card in a hand.
    pub fn play_from(&self, p: PlayerId, o: ObjectId) -> Option<(crate::state::Zone, Vec<ObjectId>)> {
        let zone = self.state.object(o)?.zone;
        if zone == crate::state::Zone::Hand {
            return None;
        }
        let mut sources: Vec<ObjectId> = self
            .legal_mods_env(Subject::Object(o))
            .into_iter()
            .filter(|(m, ctx, _)| {
                ctx.you == p
                    && matches!(
                        m,
                        Mod::MayCast { .. }
                            | Mod::MayCastNamed { .. }
                            | Mod::MayPlay
                            | Mod::MayPlayFree
                            | Mod::MayPlayLand
                    )
            })
            .map(|(_, ctx, _)| ctx.this)
            .collect();
        if self.state.player(p).library.last() == Some(&o) {
            sources.extend(
                self.legal_mods_env(Subject::Player(p))
                    .into_iter()
                    .filter(|(m, ..)| matches!(m, Mod::PlayFromTop(_) | Mod::CastFromTop(..) | Mod::LandsFromTop))
                    .map(|(_, ctx, _)| ctx.this),
            );
        }
        let mut seen = alloc::vec::Vec::new();
        sources.retain(|s| {
            let new = !seen.contains(s);
            seen.push(*s);
            new
        });
        Some((zone, sources))
    }

    /// 601.3: the permissions to cast `o` from the zone it's in, for `p` (its owner): each
    /// with the alternative cost it requires, if any, and its exile rider.
    pub(super) fn permissions(&self, p: PlayerId, o: ObjectId) -> Vec<CastMode> {
        let Some(zone) = self.state.object(o).map(|x| x.zone) else { return Vec::new() };
        let mut out = self.mod_permissions(p, o, zone);
        // 702.170d: a plotted card's owner may cast it without paying its mana cost on a later
        // turn (at sorcery timing: `plot_timing`), plot ability or not.
        if self.state.plotted(o).is_some_and(|t| t < self.state.turn_number())
            && self.state.object(o).is_some_and(|x| x.owner == p)
        {
            out.push(CastMode {
                alt: Some(Cost::default()),
                exile: false,
                coupled: true,
                face_down: false,
                down_as: crate::state::FaceDown::Plain,
                face: CastFace::Front,
                label: Some("plot".into()),
                extra: None,
                under: None,
                limit: Vec::new(),
                instant: false,
            });
        }
        // 702.185a: a warped card's owner may cast it after the turn it was exiled.
        if self.state.warped(o).is_some_and(|t| t < self.state.turn_number())
            && self.state.object(o).is_some_and(|x| x.owner == p)
        {
            out.push(CastMode {
                alt: None,
                exile: false,
                coupled: true,
                face_down: false,
                down_as: crate::state::FaceDown::Plain,
                face: CastFace::Front,
                label: None,
                extra: None,
                under: None,
                limit: Vec::new(),
                instant: false,
            });
        }
        // 702.143a: a foretold card's owner may cast it after the turn it was foretold, for its
        // printed foretell cost rather than its mana cost (601.2b, 601.2f-h), at its normal
        // timing. A card foretold without a foretell cost of its own isn't (702.143d gives one
        // only by an effect that says so).
        if zone == crate::state::Zone::Exile
            && self.state.foretold(o).is_some_and(|t| t < self.state.turn_number())
            && self.state.object(o).is_some_and(|x| x.owner == p)
            && let Some(cost) = self.foretell_cost(self.state.object(o).expect("card").card)
        {
            out.push(CastMode {
                alt: Some(cost),
                exile: false,
                coupled: true,
                face_down: false,
                down_as: crate::state::FaceDown::Plain,
                face: CastFace::Front,
                label: Some("foretell".into()),
                extra: None,
                under: None,
                limit: Vec::new(),
                instant: false,
            });
        }
        out
    }

    /// 702.143a: the printed foretell cost of `card`.
    pub(crate) fn foretell_cost(&self, card: crate::db::CardId) -> Option<Cost> {
        self.db.def(card).abilities.iter().find_map(|a| match a {
            Ability::Keyword(k, args) if k == "foretell" => match args.first().map(crate::interp::constant) {
                Some(Value::Cost(c)) => Some((*c).clone()),
                _ => None,
            },
            _ => None,
        })
    }

    /// 702.170d: `o` may be cast only as a plotted card (during its owner's main phase while
    /// the stack is empty).
    pub(super) fn plot_timing(&self, p: PlayerId, o: ObjectId) -> bool {
        let Some(zone) = self.state.object(o).map(|x| x.zone) else { return false };
        zone == crate::state::Zone::Exile
            && self.state.plotted(o).is_some()
            && self.mod_permissions(p, o, zone).is_empty()
    }

    fn mod_permissions(&self, p: PlayerId, o: ObjectId, zone: crate::state::Zone) -> Vec<CastMode> {
        // 712.8a: a permission to cast it "transformed" casts its back face (not a land's: 305.9); a card
        // without one isn't cast by it.
        let back_face = |transformed: bool| -> Option<CastFace> {
            if !transformed {
                return Some(CastFace::Front);
            }
            let card = self.state.object(o)?.card;
            self.db.back_of(card).filter(|&b| !self.db.def(b).has_type(CardType::Land)).map(|_| CastFace::Back)
        };
        self.legal_mods_env(Subject::Object(o))
            .into_iter()
            .filter_map(|(m, ctx, env)| {
                // 601.3: a once-each-turn permission already used this turn gives nothing.
                let limit = match &m {
                    Mod::MayCast { each_turn: true, .. } | Mod::MayCastNamed { each_turn: true, .. } => {
                        vec![self.each_turn_limit(ctx.this, &m)?]
                    }
                    _ => Vec::new(),
                };
                match m {
                    // (`:as-spell`: judged way by way, in `cast_modes`.)
                    Mod::MayCast { from, cost, exile, additional, as_spell: None, transformed, .. }
                        if crate::interp::zone_of(from) == zone && ctx.you == p =>
                    {
                        Some(CastMode {
                            alt: cost.map(|c| self.fix_cost(ctx, &env, c)),
                            exile,
                            coupled: true,
                            face_down: false,
                            down_as: crate::state::FaceDown::Plain,
                            face: back_face(transformed)?,
                            label: None,
                            extra: additional.map(|c| self.fix_cost(ctx, &env, c)),
                            under: None,
                            limit,
                            instant: false,
                        })
                    }
                    Mod::MayCastNamed { from, cost, exile, label, additional, transformed, .. }
                        if crate::interp::zone_of(from) == zone && ctx.you == p =>
                    {
                        // The name is the cost's, or, setting none, the permission's own (`cast_modes` then
                        // keeps it beside whatever cost is chosen).
                        let (label, under) = if cost.is_some() { (Some(label), None) } else { (None, Some(label)) };
                        Some(CastMode {
                            alt: cost.map(|c| self.fix_cost(ctx, &env, c)),
                            exile,
                            coupled: true,
                            face_down: false,
                            down_as: crate::state::FaceDown::Plain,
                            face: back_face(transformed)?,
                            label,
                            extra: additional.map(|c| self.fix_cost(ctx, &env, c)),
                            under,
                            limit,
                            instant: false,
                        })
                    }
                    Mod::MayPlay | Mod::MayPlayFree if ctx.you == p => Some(CastMode {
                        alt: (m == Mod::MayPlayFree).then(Cost::default),
                        exile: false,
                        coupled: m == Mod::MayPlayFree,
                        face_down: false,
                        down_as: crate::state::FaceDown::Plain,
                        face: CastFace::Front,
                        label: None,
                        extra: None,
                        under: None,
                        limit: Vec::new(),
                        instant: false,
                    }),
                    _ => None,
                }
            })
            .collect()
    }

    /// The ways `p` may cast `o` now (601.2b, 601.3, 118.9): the normal permission (from the
    /// hand, or the top of the library under a rule) and permissions from effects, each with
    /// the mana cost or an alternative cost.
    /// 903.4, 702.124c: the combined color identity of these players' commanders (0: none).
    pub(crate) fn commander_identity(&self, players: &[PlayerId]) -> u8 {
        self.state
            .commanders_of(players)
            .iter()
            .filter_map(|&o| self.state.object(o).map(|x| self.db.color_identity(x.card)))
            .fold(0, |m, b| m | b)
    }

    /// 903.8: the commander tax on casting this object: {2} for each earlier cast from the command
    /// zone (for a commander there), or what it was cast with (a spell on the stack).
    pub(crate) fn commander_tax(&self, o: ObjectId) -> u32 {
        match self.state.object(o).map(|x| x.zone) {
            Some(Zone::Command) if self.state.commander_of(o).is_some() => 2 * self.state.commander_casts(o),
            Some(Zone::Stack) => self.state.stack_data(o).map_or(0, |d| d.tax),
            _ => 0,
        }
    }

    /// 702.37e: the face-down permanents `p` controls that have morph and whose morph cost they
    /// can pay now.
    /// 709.5e, 116.2m: the locked halves of Rooms `p` controls they may unlock now (their main
    /// phase, the stack empty) and can pay for.
    pub(crate) fn unlockable_doors(&self, p: PlayerId) -> Vec<(ObjectId, u8)> {
        let st = &self.state;
        if p != st.active() || !st.step().is_some_and(crate::state::Step::is_main) || !st.stack().is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for &o in st.battlefield() {
            let Some(x) = st.object(o) else { continue };
            // 709.5b: a permanent copying a Room has its halves too.
            let card = self.chars(o).map_or(x.card, |c| c.card);
            let Some((l, r)) = self.db.halves_of(card) else { continue };
            if self.controller(o) != p || x.face_down {
                continue;
            }
            for (half, h) in [(0u8, l), (1u8, r)] {
                if st.unlocked(o) & (1 << half) != 0 {
                    continue;
                }
                let cost = Cost { mana: Some(self.db.def(h).mana_cost.unwrap_or_default()), parts: Vec::new() };
                // 709.5e: unlocking is a special action (116.2m), not an activated ability.
                if self.afford(p, Ctx { this: o, you: p, it: None }, &cost, Some(o), false) != Afford::Unpayable {
                    out.push((o, half));
                }
            }
        }
        out
    }

    pub(crate) fn turnable_face_up(&self, p: PlayerId) -> Vec<ObjectId> {
        self.state
            .battlefield()
            .iter()
            .copied()
            .filter(|&o| {
                let Some(x) = self.state.object(o) else { return false };
                x.face_down
                    && self.controller(o) == p
                    && self.face_up_cost(o).is_some_and(|(c, _)| {
                        // 116.2b: turning face up is a special action.
                        self.afford(p, Ctx { this: o, you: p, it: None }, &c, Some(o), false) != Afford::Unpayable
                    })
            })
            .collect()
    }

    /// 702.37a: a card's morph cost, if it has morph (its printed keyword); 702.37b: a megamorph
    /// cost is a morph cost (`megamorph` tells which).
    pub(crate) fn morph_cost(&self, card: crate::db::CardId) -> Option<Cost> {
        self.morph(card).map(|m| m.0)
    }

    /// 702.127a: the half of a split card that has aftermath (0 left, 1 right), its printed keyword: cast only
    /// from a graveyard, from its owner's under the keyword itself, and exiled as it leaves the stack.
    pub(crate) fn aftermath_half(&self, card: crate::db::CardId) -> Option<u8> {
        let (l, r) = self.db.halves_of(card)?;
        let has = |c| self.db.def(c).abilities.iter().any(|a| matches!(a, Ability::Keyword(k, _) if k == "aftermath"));
        if has(l) {
            Some(0)
        } else if has(r) {
            Some(1)
        } else {
            None
        }
    }

    /// The morph cost, whether it is a megamorph cost (702.37b), and what the card is face down
    /// as (702.168a disguise: with ward {2}). Morph, megamorph and disguise are cast and turned
    /// face up the same way.
    pub(crate) fn morph(&self, card: crate::db::CardId) -> Option<(Cost, bool, crate::state::FaceDown)> {
        self.db.def(card).abilities.iter().find_map(|a| match a {
            Ability::Keyword(k, args) if matches!(k.as_str(), "morph" | "megamorph" | "disguise") => {
                match args.first().map(crate::interp::constant) {
                    Some(Value::Cost(c)) => Some((
                        (*c).clone(),
                        k == "megamorph",
                        if k == "disguise" { crate::state::FaceDown::Ward } else { crate::state::FaceDown::Plain },
                    )),
                    _ => None,
                }
            }
            _ => None,
        })
    }

    /// What turning this face-down permanent face up costs (and whether it is a megamorph cost):
    /// its morph, megamorph or disguise cost (702.37e, 702.168d), else, manifested or cloaked, a
    /// creature card's mana cost (701.40b, 701.58b; an instant or sorcery can't, 701.40g).
    /// Recorded bound (701.40c): a manifested card with morph is turned up its morph way only.
    /// Public for hosts and the scenario runner (`None`: not a face-down permanent, or one that
    /// can't be turned face up).
    pub fn face_up_cost(&self, o: ObjectId) -> Option<(Cost, bool)> {
        let x = self.state.object(o).filter(|x| x.face_down && x.zone == Zone::Battlefield)?;
        if let Some((c, mega, _)) = self.morph(x.card) {
            return Some((c, mega));
        }
        let d = self.db.def(x.card);
        (x.down_as.by_mana_cost() && d.has_type(tcg_ir::CardType::Creature))
            .then(|| (Cost { mana: Some(d.mana_cost.unwrap_or_default()), parts: Vec::new() }, false))
    }

    /// 723.3c: who may cast a prepare spell's copy in exile: the controller of its permanent,
    /// while that is on the battlefield and prepared (else the copy ceases to exist).
    pub(crate) fn prepare_caster(&self, copy: ObjectId) -> Option<PlayerId> {
        let perm = self.state.prepare_copy_of(copy)?;
        let ok = self.state.object(copy).is_some_and(|c| c.zone == Zone::Exile)
            && self.state.object(perm).is_some_and(|x| x.zone == Zone::Battlefield)
            && self.state.prepared(perm);
        ok.then(|| self.controller(perm))
    }

    /// 601.3: the additional costs of the card's own permissions ("you may cast this card from your graveyard",
    /// not "you may cast creature spells …") that cover every face it could be cast as.
    fn own_permissions(&self, p: PlayerId, o: ObjectId, zone: Zone) -> Vec<Option<Cost>> {
        self.legal_mods_env(Subject::Object(o))
            .into_iter()
            .filter_map(|(m, ctx, env)| match m {
                Mod::MayCast { from, cost: None, exile: false, additional, as_spell: None, .. }
                    if ctx.this == o && ctx.you == p && crate::interp::zone_of(from) == zone =>
                {
                    Some(additional.map(|c| self.fix_cost(ctx, &env, c)))
                }
                _ => None,
            })
            .collect()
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
    fn target_priced(&self, o: ObjectId) -> bool {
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

    fn payable_modes_priced(&self, p: PlayerId, o: ObjectId, extra: Option<&Cost>) -> Vec<CastMode> {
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

    fn payable_modes_with(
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
    fn has_several_costs(&self, o: ObjectId) -> bool {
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
    fn spells_have_probed(&self, card: ObjectId, p: PlayerId) -> Vec<(alloc::string::String, Vec<Value>, ObjectId)> {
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

    /// Whether activating non-mana (or, with `mana`, mana) abilities of `o` is forbidden for `p`.
    pub(super) fn activation_forbidden(&self, p: PlayerId, o: ObjectId, mana: bool) -> bool {
        self.legal_mods(Subject::Player(p))
            .into_iter()
            .chain(self.legal_mods(Subject::Object(o)))
            .any(|(m, _)| matches!(m, Mod::CantActivate { non_mana } if !(mana && non_mana)))
    }

    /// 601.2b, 602.2b: the most X can be when a part of the cost other than mana has it (X energy, X life,
    /// X counters, −X loyalty); None when none has. `spell_or_ability`: not a special action's cost (116.1).
    pub(super) fn most_x_of_parts(
        &self,
        p: PlayerId,
        from: ObjectId,
        parts: &[CostPart],
        spell_or_ability: bool,
    ) -> Option<u32> {
        parts.iter().find_map(|part| match part {
            CostPart::PayEnergy(tcg_ir::Expr::X) => Some(self.player_counters(p, "energy")),
            // 119.8
            CostPart::PayLifeExpr(tcg_ir::Expr::X) if self.cant_pay_life(p, spell_or_ability) => Some(0),
            CostPart::PayLifeExpr(tcg_ir::Expr::X) => Some(self.state.player(p).life.max(0) as u32),
            // 606.4: at most the loyalty counters there are.
            CostPart::LoyaltyMinusX => Some(self.counters_on(from, "loyalty")),
            CostPart::RemoveFrom { from: set, n, one } if **n == tcg_ir::Expr::X => {
                Some(self.removable_counters(Ctx { this: from, you: p, it: None }, &[], set, *one))
            }
            // "Discard a card with mana value X": the greatest X some object meets (0 if none does).
            CostPart::Sacrifice { .. }
            | CostPart::Discard { .. }
            | CostPart::ExileFrom { .. }
            | CostPart::ReturnToHand { .. }
                if part_filter_reads_x(part) =>
            {
                let ctx = Ctx { this: from, you: p, it: None };
                Some(MOST_FILTER_X.rev().find(|&x| self.filter_x_payable(ctx, parts, x, spell_or_ability)).unwrap_or(0))
            }
            _ => None,
        })
    }

    /// 107.3a, 601.2b: whether announcing `x` leaves enough objects for each part of the cost that
    /// takes objects matching X ("exile a green card with mana value X from your hand").
    pub(super) fn filter_x_payable(&self, ctx: Ctx, parts: &[CostPart], x: u32, spell_or_ability: bool) -> bool {
        let saved = self.x_probe.replace(Some((ctx.this, x)));
        let ok = parts.iter().filter(|p| part_filter_reads_x(p)).all(|part| {
            let (CostPart::Sacrifice { from, count, .. }
            | CostPart::Discard { from, count, .. }
            | CostPart::ExileFrom { from, count, .. }
            | CostPart::ReturnToHand { from, count, .. }) = part
            else {
                return true;
            };
            self.cost_candidates(ctx, &[], part, from, spell_or_ability).len() as u32 >= *count
        });
        self.x_probe.set(saved);
        ok
    }

    /// The objects a part that moves objects could take now.
    pub(super) fn cost_candidates(
        &self,
        ctx: Ctx,
        env: &[Value],
        part: &CostPart,
        from: &tcg_ir::Expr,
        spell_or_ability: bool,
    ) -> Vec<ObjectId> {
        let sacrifice = matches!(part, CostPart::Sacrifice { .. });
        let blight = matches!(part, CostPart::Blight { .. });
        self.eval(ctx, env, from)
            .objects()
            .into_iter()
            .filter(|&o| !(sacrifice && self.sac_forbidden(ctx.you, o, spell_or_ability)))
            // 701.68b: a creature that can't have the -1/-1 counters can't be blighted.
            .filter(|&o| !(blight && self.counters_barred(o, "-1/-1", ctx.you)))
            // 601.2a: the card being cast is on the stack when its costs are paid.
            .filter(|&o| self.casting_probe.get() != Some(o))
            .collect()
    }

    /// 602.2: non-mana activated abilities `p` may activate now, from the battlefield and from
    /// zones abilities say they function in (113.6).
    pub(crate) fn activatable(&self, p: PlayerId) -> Vec<(ObjectId, crate::db::CardId, u16, u16)> {
        let st = &self.state;
        let mut out = Vec::new();
        let mut objects: Vec<(ObjectId, Zone)> = st.battlefield().iter().map(|&o| (o, Zone::Battlefield)).collect();
        objects.extend(st.player(p).graveyard.iter().map(|&o| (o, Zone::Graveyard)));
        // 602.1, 702.29a: abilities that function in a hand (cycling) are activated by the
        // hand's owner.
        objects.extend(st.player(p).hand.iter().map(|&o| (o, Zone::Hand)));
        // 113.6, 602.1: abilities that function in exile (Mister Immortal), activated by the
        // card's owner (face-down cards have none; found by XMage: they were never offered).
        objects.extend(
            st.exile()
                .iter()
                .filter(|&&o| st.object(o).is_some_and(|x| x.owner == p && !x.face_down))
                .map(|&o| (o, Zone::Exile)),
        );
        // 114.4, 113.6: an emblem's abilities and those that say they function in the command
        // zone, activated by its controller (found in census c4: an emblem's activated ability
        // was never offered).
        objects.extend(st.command().iter().map(|&o| (o, Zone::Command)));
        for (o, zone) in objects {
            let Some(c) = self.chars(o) else { continue };
            if matches!(zone, Zone::Battlefield | Zone::Command) && c.controller != p {
                continue;
            }
            let emblem = zone == Zone::Command && st.object(o).is_some_and(|x| x.emblem);
            for (card, i, nth, args) in self.ability_instances(o) {
                let Ability::Activated { cost, opts, program } = self.db.def(card).abilities[i as usize].unhidden()
                else {
                    continue;
                };
                // The instance's arguments are its program's first bindings.
                let mut env = args.clone();
                env.resize(program.binds.len().max(env.len()), Value::None);
                // 606.3: one loyalty ability per permanent per turn; "only once each turn".
                // 702.193a, 702.177a: a power-up or exhaust ability only once.
                if (opts.loyalty && self.state.loyalty_used(o))
                    || (opts.once_each_turn && self.state.activated_this_turn(o, i))
                    || (opts.power_up && self.powered_up(o, i))
                    || (opts.exhaust && self.exhausted(o, i))
                {
                    continue;
                }
                let functions_in =
                    opts.zone.map_or(if emblem { Zone::Command } else { Zone::Battlefield }, crate::interp::zone_of);
                // 605.1a: a loyalty ability is never a mana ability, even when it adds mana.
                if (is_mana_ability(program) && !opts.loyalty)
                    || functions_in != zone
                    // 116.1, 702.61b: a special action isn't an activated ability.
                    || (!opts.special && self.activation_forbidden(p, o, false))
                {
                    continue;
                }
                if opts.your_turn && p != st.active() {
                    continue;
                }
                // 602.1b
                if let Some(cond) = &opts.cond
                    && !self.eval(crate::interp::Ctx { this: o, you: p, it: None }, &env, cond).truthy()
                {
                    continue;
                }
                // 702.62a, 702.62c: "if you could begin to cast this card" (suspend).
                if opts.castable && self.begin_check(p, o).is_err() {
                    continue;
                }
                if opts.sorcery
                    && !(p == st.active()
                        && st.step().is_some_and(crate::state::Step::is_main)
                        && st.stack().is_empty())
                {
                    continue;
                }
                let ctx = Ctx { this: o, you: p, it: None };
                // With X in the cost the targets may depend on X, unknown before it's announced
                // (602.2b): their existence is checked when they're chosen.
                let x_cost = cost.mana.as_ref().is_some_and(|m| m.x > 0);
                if !x_cost && !self.targets_possible(ctx, &env, &program.header.targets) {
                    // X life, energy, counters or loyalty: some X there can be must have the targets ("return
                    // target creature card with mana value X").
                    let most = self.most_x_of_parts(p, o, &cost.parts, !opts.special);
                    let some_x = (1..=most.unwrap_or(0).min(40)).any(|x| {
                        let saved = self.x_probe.replace(Some((o, x)));
                        let ok = self.targets_possible(ctx, &env, &program.header.targets);
                        self.x_probe.set(saved);
                        ok && self.filter_x_payable(ctx, &cost.parts, x, !opts.special)
                    });
                    if !some_x {
                        continue;
                    }
                }
                // 116.1: nor is its cost an activation cost.
                let cost = if opts.power_up { self.power_up_cost(o, cost) } else { cost.clone() };
                // A keyword's cost parameter (equip, cycling): fixed with the instance's arguments first, so
                // that a change to its generic part applies to it (602.2b, 601.2f). (A card's own `(mana …)`
                // part may read what another part chooses: fixed as it's paid.)
                let cost = if cost.parts.iter().any(|x| {
                    matches!(x, CostPart::Given(_))
                        || (matches!(x, CostPart::Mana(_)) && self.db.is_keyword_holder(card))
                }) {
                    self.fix_cost(ctx, &env, cost)
                } else {
                    cost
                };
                let cost = if opts.special {
                    cost
                } else {
                    self.ability_cost(o, Some(crate::chars::Activation { card, ability: Some(i), object: None }), &cost)
                };
                if self.afford_env(p, ctx, &env, &cost, Some(o), !opts.special) != Afford::Unpayable {
                    out.push((o, card, i, nth));
                }
            }
        }
        out
    }
}
