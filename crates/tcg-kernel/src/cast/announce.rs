//! Starting to cast or activate (601.2a, 602.2): the frames, and the target slots of what is
//! being cast, an Aura's from its enchant ability included (303.4a, 702.5d).

use super::*;

impl Game {
    pub(crate) fn begin_cast(&self, player: PlayerId, card: ObjectId) -> Frame {
        let key = ProgKey {
            card: self.state.object(card).expect("card").card,
            ability: self.spell_program(card).map_or(u16::MAX, |(i, _)| i),
        };
        let extra = match self.spell_program(card) {
            Some((_, prog)) => prog.header.additional_cost.clone(),
            None => self.card_additional_cost(self.state.object(card).expect("card").card),
        };
        // 716.3a: only the ways whose own checks pass (an Adventure's timing is its own; 702.190a: so is a
        // way used any time an instant could be cast).
        let modes: Vec<CastMode> = self
            .payable_modes(player, card, extra.as_ref())
            .into_iter()
            .filter(|m| self.mode_check(player, card, m).is_ok())
            .collect();
        Frame::Cast(Box::new(CastFrame {
            player,
            from: card,
            ability: None,
            key,
            object: None,
            stage: 0,
            slot: 0,
            trigger: None,
            mode: (modes.len() == 1).then(|| modes[0].clone()),
            modes,
            picked: Vec::new(),
            dividing: None,
            rule: None,
            free: false,
            mode_bound: false,
            via: false,
            one_of: None,
            one_of_among: Vec::new(),
            kick_asked: false,
            kick_pending: false,
            opt_asked: 0,
            wild: self.wild_for(player, card),
            opt_pending: None,
            args: Vec::new(),
        }))
    }

    pub(crate) fn begin_activate(
        &self,
        player: PlayerId,
        source: ObjectId,
        card: crate::db::CardId,
        ability: u16,
        nth: u16,
    ) -> Frame {
        // A copy's abilities are the copied card's (707.2); a granted one, the granting card's.
        let key = ProgKey { card, ability };
        let args = self
            .ability_instances(source)
            .into_iter()
            .find(|x| x.0 == card && x.1 == ability && x.2 == nth)
            .map(|x| x.3)
            .unwrap_or_default();
        Frame::Cast(Box::new(CastFrame {
            player,
            from: source,
            ability: Some(ability),
            key,
            object: None,
            stage: 0,
            slot: 0,
            trigger: None,
            modes: Vec::new(),
            mode: None,
            picked: Vec::new(),
            dividing: None,
            rule: None,
            free: false,
            mode_bound: false,
            via: false,
            one_of: None,
            one_of_among: Vec::new(),
            kick_asked: false,
            kick_pending: false,
            opt_asked: 0,
            wild: 0,
            opt_pending: None,
            args,
        }))
    }

    /// 603.3: put a pending triggered ability on the stack (no cost; targets chosen now).
    pub(crate) fn begin_trigger(&self, t: crate::state::PendingTrigger, index: u32) -> Frame {
        Frame::Cast(Box::new(CastFrame {
            player: t.controller,
            from: t.source,
            ability: Some(t.ability),
            key: ProgKey { card: t.card, ability: t.ability },
            object: None,
            stage: 10,
            slot: 0,
            trigger: Some((index, t.env)),
            modes: Vec::new(),
            mode: None,
            picked: Vec::new(),
            dividing: None,
            rule: t.program,
            free: false,
            mode_bound: false,
            via: false,
            one_of: None,
            one_of_among: Vec::new(),
            kick_asked: false,
            kick_pending: false,
            opt_asked: 0,
            wild: 0,
            opt_pending: None,
            args: Vec::new(),
        }))
    }

    /// Cast a card paying `cost` rather than its mana cost, as part of a resolving effect (madness),
    /// as one of `faces`.
    pub(crate) fn begin_cast_paying(
        &self,
        player: PlayerId,
        card: ObjectId,
        cost: tcg_ir::Cost,
        faces: Vec<CastFace>,
    ) -> Frame {
        let Frame::Cast(mut c) = self.begin_cast(player, card) else { unreachable!() };
        let mode = |face| CastMode { alt: Some(cost.clone()), ..Self::free_mode(face) };
        c.modes = faces.into_iter().map(mode).collect();
        c.mode = (c.modes.len() == 1).then(|| c.modes[0].clone());
        Frame::Cast(c)
    }

    /// Cast a card without paying its mana cost, as part of a resolving effect, as one of `faces`.
    pub(crate) fn begin_cast_free(&self, player: PlayerId, card: ObjectId, faces: Vec<CastFace>) -> Frame {
        let Frame::Cast(mut c) = self.begin_cast(player, card) else { unreachable!() };
        c.free = true;
        c.modes = faces.into_iter().map(Self::free_mode).collect();
        c.mode = (c.modes.len() == 1).then(|| c.modes[0].clone());
        Frame::Cast(c)
    }

    /// The faces `card` could be cast as by an effect that casts it for some cost of its own (found
    /// by XMage's AdventureCardsTest: cascade into Curious Pair could only cast the creature):
    /// 716.3 its Adventure, 712.8b a modal double-faced card's back face (not a land), 709.3 one
    /// half of a split card (never whole), 719.3 its prototype. Not a land.
    pub(crate) fn free_faces(&self, card: ObjectId) -> Vec<CastFace> {
        let Some(d) = self.state.object(card).map(|o| o.card) else { return Vec::new() };
        if self.db.halves_of(d).is_some() {
            // 702.127a: an aftermath half, only from a graveyard.
            let graveyard = self.state.object(card).is_some_and(|o| o.zone == Zone::Graveyard);
            let after = self.aftermath_half(d).filter(|_| !graveyard);
            return [0, 1].into_iter().filter(|&h| Some(h) != after).map(CastFace::Half).collect();
        }
        let mut faces = Vec::new();
        if !self.chars(card).is_some_and(|c| c.is(CardType::Land)) && !self.db.def(d).has_type(CardType::Land) {
            faces.push(CastFace::Front);
        }
        if self.db.adventure_of(d).is_some() {
            faces.push(CastFace::Adventure);
        }
        if self.db.prototype_of(d).is_some() {
            faces.push(CastFace::Prototype);
        }
        if self.db.def(d).modal && self.db.back_of(d).is_some_and(|b| !self.db.def(b).has_type(CardType::Land)) {
            faces.push(CastFace::Back);
        }
        faces
    }

    /// The faces `ctx.you` may cast `card` as now by a resolving effect: each judged as the spell it
    /// would become (601.3e) by the rules against casting it (101.2; found in census r3: free casts
    /// skipped them) and by what the effect asks of the spell.
    pub(crate) fn castable_faces(
        &self,
        ctx: Ctx,
        env: &[Value],
        card: ObjectId,
        spell: Option<&tcg_ir::Pred>,
    ) -> Vec<CastFace> {
        let mods = self.legal_mods_env(crate::chars::Subject::Player(ctx.you));
        let mut faces = self.free_faces(card);
        faces.retain(|&face| {
            self.judged_as(ctx.you, card, face, || {
                spell.is_none_or(|p| self.matches(ctx, env, card, p))
                    && !mods.iter().any(|(m, mctx, menv)| self.cast_forbidden(ctx.you, m, *mctx, menv, card))
                    && !self.legendary_spell_blocked(ctx.you, card)
            })
        });
        faces
    }

    /// 601.3e: evaluate with `card` judged as the spell it would become, cast as `face` by `you`.
    pub(crate) fn judged_as<R>(&self, you: PlayerId, card: ObjectId, face: CastFace, f: impl FnOnce() -> R) -> R {
        let probe = self.casting_probe.replace(Some(card));
        let was = self.probe_face.replace(Some((face, you)));
        let r = f();
        self.casting_probe.set(probe);
        self.probe_face.set(was);
        r
    }

    fn free_mode(face: CastFace) -> CastMode {
        CastMode {
            alt: None,
            exile: false,
            coupled: false,
            face_down: false,
            down_as: crate::state::FaceDown::Plain,
            face,
            label: None,
            extra: None,
            under: None,
            limit: Vec::new(),
            instant: false,
        }
    }

    /// The target slots of what a cast frame announces.
    pub(super) fn frame_targets(&self, c: &CastFrame) -> Vec<tcg_ir::Target> {
        let all = match &c.rule {
            Some(p) => p.header.targets.clone(),
            None => self.targets_of(c.key),
        };
        // 700.2, 601.2c: a mode's targets only if that mode was chosen.
        let any = self.frame_header(c).is_some_and(|h| h.modes_any);
        let chosen = c.object.and_then(|o| {
            let bind = self.frame_header(c)?.mode?;
            self.state.stack_data(o).and_then(|d| d.env.get(bind.0 as usize).cloned()).map(|v| v.int() as u32)
        });
        all.into_iter().filter(|t| mode_applies(t.mode, chosen, any)).collect()
    }

    /// The program header of what a cast frame announces (none for a permanent spell).
    pub(crate) fn frame_header(&self, c: &CastFrame) -> Option<tcg_ir::Header> {
        match &c.rule {
            Some(p) => Some(p.header.clone()),
            None => self.header(c.key).map(|p| p.header.clone()),
        }
    }

    pub(super) fn header(&self, key: ProgKey) -> Option<&Program> {
        (key.ability != u16::MAX).then(|| program_of(self, key))
    }

    /// 303.4a: an Aura spell targets what it will enchant ("Enchant [quality]").
    pub(super) fn enchant_pred(&self, card: crate::db::CardId) -> Option<tcg_ir::Pred> {
        self.db.def(card).abilities.iter().find_map(|a| match a {
            Ability::Enchant(p) => Some(p.clone()),
            _ => None,
        })
    }

    /// 118.8: a permanent card's "As an additional cost to cast this spell".
    pub(super) fn card_additional_cost(&self, card: crate::db::CardId) -> Option<Cost> {
        self.db.def(card).abilities.iter().find_map(|a| match a {
            Ability::AdditionalCost(c) => Some(c.clone()),
            _ => None,
        })
    }

    /// 702.5d: the players an "Enchant player" Aura can enchant.
    pub(crate) fn enchant_players(&self, card: crate::db::CardId) -> Option<tcg_ir::Expr> {
        self.db.def(card).abilities.iter().find_map(|a| match a {
            Ability::EnchantPlayer(e) => Some(e.clone()),
            _ => None,
        })
    }

    /// The target slots of what is being cast or activated.
    pub(super) fn targets_of(&self, key: ProgKey) -> Vec<tcg_ir::Target> {
        match self.header(key) {
            Some(p) => p.header.targets.clone(),
            None => self.aura_targets(key.card),
        }
    }

    /// 303.4a, 702.5d: an Aura spell's target slot, from its "Enchant …" ability (none for other
    /// cards).
    pub(crate) fn aura_targets(&self, card: crate::db::CardId) -> Vec<tcg_ir::Target> {
        match () {
            _ if self.enchant_players(card).is_some() => alloc::vec![tcg_ir::Target {
                bind: tcg_ir::Bind(0),
                from: self.enchant_players(card).expect("enchant player"),
                min: 1,
                max: 1,
                divide: None,
                evenly: false,
                shares: None,
                other_than: Vec::new(),
                mode: None,
                count: None,
                one_each: 0,
                whose: None,
                total: None,
                among: Vec::new(),
            }],
            _ => self
                .enchant_pred(card)
                .map(|pred| {
                    alloc::vec![tcg_ir::Target {
                        bind: tcg_ir::Bind(0),
                        from: tcg_ir::Expr::Objects {
                            zones: alloc::vec![tcg_ir::ZoneName::Battlefield],
                            owner: None,
                            pred
                        },
                        min: 1,
                        max: 1,
                        divide: None,
                        evenly: false,
                        shares: None,
                        other_than: Vec::new(),
                        mode: None,
                        count: None,
                        one_each: 0,
                        whose: None,
                        total: None,
                        among: Vec::new(),
                    }]
                })
                .unwrap_or_default(),
        }
    }
}
