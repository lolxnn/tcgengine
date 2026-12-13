//! Where a card can be cast or played from, and how (601.3, 305.1): permissions of the card, of
//! effects and of the top of a library; face-down and face-up costs, doors, the commander.

use super::*;

impl Game {
    /// 601.3e: the rules that let `p` cast the top card of their library as this face, judged as the spell it
    /// would become (its colors, its chosen type, changeling, not only its printed types): the additional
    /// cost each sets, if any (118.8), each once, with the once-each-turn limit it carries (601.3).
    pub(super) fn top_permissions(&self, p: PlayerId, o: ObjectId, face: CastFace) -> Vec<(Option<Cost>, Limits)> {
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
    pub(super) fn top_permissions_down(&self, p: PlayerId, o: ObjectId) -> Vec<(Option<Cost>, Limits)> {
        let Some(x) = self.state.object(o).filter(|x| !x.face_down) else { return Vec::new() };
        let Some((_, _, down_as)) = self.morph(x.card) else { return Vec::new() };
        let down = self.probe_down.replace(Some(down_as));
        let r = self.top_permissions(p, o, CastFace::Front);
        self.probe_down.set(down);
        r
    }

    /// 601.3e: whether a permission "you may cast [PRED] spells from …" (`may-cast :as-spell`) covers `o` for `p`
    /// where it is (its ways are judged in `cast_modes`).
    pub(super) fn spell_permission(&self, p: PlayerId, o: ObjectId) -> bool {
        let Some(zone) = self.state.object(o).map(|x| x.zone) else { return false };
        self.legal_mods_env(Subject::Object(o)).iter().any(|(m, ctx, _)| {
            ctx.you == p
                && matches!(m, Mod::MayCast { from, as_spell: Some(_), .. } if crate::interp::zone_of(*from) == zone)
        })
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

    pub(super) fn mod_permissions(&self, p: PlayerId, o: ObjectId, zone: crate::state::Zone) -> Vec<CastMode> {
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
    pub(super) fn own_permissions(&self, p: PlayerId, o: ObjectId, zone: Zone) -> Vec<Option<Cost>> {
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
}
