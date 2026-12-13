//! Paying a cost (601.2g–h, 118): activating mana abilities, spending mana, paying the other
//! parts.

use super::*;

impl Game {
    /// 106.4, 106.6: `p`'s mana that could pay the cost being paid now, by color W U B R G C: the
    /// unrestricted mana (`pool`) and the restricted mana whose restriction the payment's subject
    /// meets (Cavern of Souls' mana while its creature spell is paid). Without a payment, `pool`.
    pub fn paying_pool(&self, p: PlayerId) -> [u32; 6] {
        let mut n = self.state.player(p).pool();
        let subject = self.frames.iter().rev().find_map(|f| match f {
            Frame::Pay(f) => Some(f.subject),
            _ => None,
        });
        for u in &self.state.player(p).mana {
            let Some(r) = &u.only else { continue };
            // (Mana that only carries a rider or a when-spent ability pays anything: 106.6.)
            let met = match subject {
                Some(Some(s)) => self.restriction_met(r, s),
                _ => r.only == tcg_ir::Pred::Any,
            };
            if met {
                n[u.color as usize] += 1;
            }
        }
        n
    }

    /// 106.6: whether mana with this restriction may be spent on `subject` (a spell, or the source of
    /// an ability). Costs are paid in any order (601.2h), so the source may have been sacrificed by
    /// another part already: it is judged as it last existed (608.2h).
    fn restriction_met(&self, r: &crate::state::Restriction, subject: ObjectId) -> bool {
        let ctx = Ctx { this: r.this, you: r.you, it: None };
        self.matches_in(&|id| self.chars_or_lki(id), ctx, &[], subject, &r.only)
    }

    /// 107.4c: the {C} symbols still owed by the cost being paid (only colorless mana pays them);
    /// `paying` counts them with the generic mana.
    pub fn paying_colorless(&self) -> u32 {
        self.frames
            .iter()
            .rev()
            .find_map(|f| match f {
                Frame::Pay(f) => Some(f.colorless),
                _ => None,
            })
            .unwrap_or(0)
    }

    /// 601.2f, 508.1h, 118.12: a cost's computed amounts are fixed as its total cost is
    /// determined, read in the context of the effect that imposes them (`ctx`, `env`): generic
    /// mana of a computed amount ({X} "where X is …") and a mana cost given by an expression join
    /// the mana; a computed amount of life or energy becomes that number. A mana cost that can't
    /// be read yet (it depends on another part of the same cost) stays a part, for `step_pay`.
    pub(crate) fn fix_computed_mana(&self, ctx: Ctx, env: &[Value], cost: &mut Cost) {
        let mut added = tcg_ir::ManaCost::default();
        let mut any = false;
        let amount = |g: &Self, e: &tcg_ir::Expr| g.eval(ctx, env, e).int().clamp(0, i64::from(u32::MAX)) as u32;
        let mut parts = Vec::with_capacity(cost.parts.len());
        for p in core::mem::take(&mut cost.parts) {
            match p {
                // (An amount of 0 adds no mana cost: {0} is no cost to pay.)
                CostPart::GenericMana(e) => {
                    let n = amount(self, &e);
                    added.generic += n;
                    any |= n > 0;
                }
                CostPart::Mana(e) => match self.eval(ctx, env, &e) {
                    Value::Mana(c) => {
                        added.add(&c);
                        any = true;
                    }
                    _ => parts.push(CostPart::Mana(e)),
                },
                _ => parts.push(p),
            }
        }
        cost.parts = parts;
        if any {
            cost.mana.get_or_insert_with(Default::default).add(&added);
        }
    }

    /// 508.1h, 509.1d: an effect's cost whose amounts are read in that effect's own context,
    /// locked in for a payment made in another one (the total cost to attack): `fix_computed_mana`,
    /// and life and energy amounts become numbers.
    pub(crate) fn lock_cost(&self, ctx: Ctx, env: &[Value], mut cost: Cost) -> Cost {
        self.fix_computed_mana(ctx, env, &mut cost);
        for p in cost.parts.iter_mut() {
            let n = |e: &tcg_ir::Expr| self.eval(ctx, env, e).int().clamp(0, i64::from(u32::MAX));
            match p {
                CostPart::PayLifeExpr(e) => *p = CostPart::PayLife(n(e) as u32),
                CostPart::PayEnergy(e) => *e = tcg_ir::Expr::Int(n(e)),
                _ => {}
            }
        }
        cost
    }

    pub(super) fn finish_pay(&mut self, f: &PayFrame, paid: bool) -> Next {
        if f.own_scope {
            if paid {
                self.state.commit_scope();
            } else {
                self.state.rollback_scope();
            }
        }
        self.last_pay = Some(paid);
        self.last_bound = if paid { f.bound.clone() } else { Vec::new() };
        // 701.67c: paying a waterbend cost, however it was paid, is waterbending.
        if paid && f.waterbends {
            return Next::Then(propose(
                Cause::Procedure,
                vec![Event::KeywordAction { player: f.player, action: "waterbend".into(), object: None, with: None }],
            ));
        }
        Next::Pop
    }

    /// Bind what a cost part was paid with: on the spell or ability on the stack, or, with none (a
    /// payment during resolution, 118.12; a mana ability), in the payment's own bindings, which
    /// go to the program that asked for it.
    fn bind_paid(f: &mut PayFrame, slot: u16, value: Value) -> Option<Event> {
        if let Some(object) = f.object {
            return Some(Event::Bound { object, slot, value });
        }
        // (An alternative cost's part, `Bind::ALT`, is recorded only on a spell.)
        if slot == tcg_ir::Bind::ALT.0 {
            return None;
        }
        let i = usize::from(slot);
        if f.env.len() <= i {
            f.env.resize(i + 1, Value::None);
        }
        f.env[i] = value.clone();
        f.bound.retain(|(s, _)| *s != slot);
        f.bound.push((slot, value));
        None
    }

    /// What can be spent now: a color of the pool (0..5), or 6 + the index of a restricted
    /// mana whose restriction the payment's subject meets (106.6).
    /// 702.51a: the creatures `f`'s payer may tap instead of paying one mana, and for which mana:
    /// one per color of the creature still owed, and generic.
    pub(super) fn convokable(&self, f: &PayFrame) -> Vec<Response> {
        let mut out = Vec::new();
        // 702.126a: each untapped artifact, for generic mana only (not toward a hybrid symbol).
        if f.improvise && Self::generic_only_fits(f) {
            for &o in self.state.battlefield() {
                if self.state.object(o).is_some_and(|x| !x.tapped)
                    && self.chars(o).is_some_and(|c| c.is(CardType::Artifact) && c.controller == f.player)
                {
                    out.push(Response::Convoke { creature: o, color: None });
                }
            }
        }
        // 701.67a, b: while waterbend mana is owed, each untapped artifact or creature, for one generic mana
        // (not the source a {T} of the same cost still has to tap).
        if f.waterbend > 0 && Self::generic_only_fits(f) {
            let tap_left = f.parts.iter().any(|(_, p)| *p == CostPart::Tap);
            for &o in self.state.battlefield() {
                if self.state.object(o).is_some_and(|x| !x.tapped)
                    && !(tap_left && f.subject == Some(o))
                    && self.chars(o).is_some_and(|c| {
                        c.controller == f.player && (c.is(CardType::Artifact) || c.is(CardType::Creature))
                    })
                    && !out.contains(&Response::Convoke { creature: o, color: None })
                {
                    out.push(Response::Convoke { creature: o, color: None });
                }
            }
        }
        if !f.convoke {
            return out;
        }
        for (o, c) in self.creatures() {
            if c.controller != f.player || self.state.object(o).is_none_or(|x| x.tapped) {
                continue;
            }
            for k in 0..5u8 {
                if c.colors & (1 << k) != 0 && (f.colored[k as usize] > 0 || self.flexible_takes(f, k)) {
                    out.push(Response::Convoke { creature: o, color: Some(k) });
                }
            }
            // Generic: as colorless mana would.
            let improvised = out.contains(&Response::Convoke { creature: o, color: None });
            if !improvised && if f.hybrid.is_empty() { f.generic > 0 } else { self.flexible_takes(f, 5) } {
                out.push(Response::Convoke { creature: o, color: None });
            }
        }
        out
    }

    /// 702.66a: the cards in the payer's graveyard they may exile instead of paying one generic
    /// mana (only generic: not toward a hybrid symbol).
    pub(super) fn delvable(&self, f: &PayFrame) -> Vec<Response> {
        if !f.delve || f.generic == 0 || !f.hybrid.is_empty() {
            return Vec::new();
        }
        self.state.player(f.player).graveyard.iter().map(|&o| Response::Delve(o)).collect()
    }

    /// 107.4e: whether one more unit (`unit_code`: its color, 5 colorless, and bit 3 if a snow source
    /// made it) can go to the generic and hybrid symbols, which units already went there allowing.
    pub(super) fn flexible_takes(&self, f: &PayFrame, unit: u8) -> bool {
        if f.hybrid.is_empty() {
            return false;
        }
        let mut units = f.spent.clone();
        units.push(if f.wild > 0 { 6 | (unit & 8) } else { unit });
        flexible_fit(&units, f.generic, &f.hybrid).0
    }

    /// Whether one more payment of one generic mana only (a tap for improvise or waterbend, 702.126a,
    /// 701.67b) can go to the generic symbols: with hybrid symbols owed, the matching of 107.4e decides
    /// (it never pays a hybrid symbol).
    fn generic_only_fits(f: &PayFrame) -> bool {
        if f.hybrid.is_empty() {
            return f.generic > 0;
        }
        let mut units = f.spent.clone();
        units.push(5);
        flexible_fit(&units, f.generic, &f.hybrid).0
    }

    /// Whether the mana is paid: colored, generic and hybrid symbols.
    pub(crate) fn mana_paid(f: &PayFrame) -> bool {
        f.colored == [0; 5]
            && f.colorless == 0
            && if f.hybrid.is_empty() { f.generic == 0 } else { flexible_fit(&f.spent, f.generic, &f.hybrid).1 }
    }

    pub(super) fn spendable(&self, f: &PayFrame) -> Vec<u8> {
        let p = self.state.player(f.player);
        let phyrexian = |c: u8| f.parts.iter().any(|(_, p)| *p == CostPart::Phyrexian(c));
        // Whether a unit (`unit_code`: color, and bit 3 from a snow source) pays something owed.
        let fits_unit = |code: u8| {
            let c = code & 7;
            (c < 5 && (f.colored[c as usize] > 0 || phyrexian(c)))
                || (c == 5 && f.colorless > 0)
                // 609.4b
                || (f.wild > 0 && (f.colored != [0; 5] || (0..5).any(&phyrexian)))
                || (f.wild > 1 && f.colorless > 0)
                || if f.hybrid.is_empty() { f.generic > 0 } else { self.flexible_takes(f, code) }
        };
        let unit_fits = |u: &crate::state::ManaUnit| fits_unit(super::unit_code(u.color, u.source.as_ref()));
        // A color some unit of it may pay with (from a snow source or not: 107.4h).
        let fits = |c: u8| fits_unit(c) || fits_unit(c | 8);
        let pool = p.pool();
        let only_from = f.subject.and_then(|s| self.spend_only_from(s));
        let ok = |u: &crate::state::ManaUnit| only_from.as_ref().is_none_or(|from| unit_from(u, from));
        let mut out: Vec<u8> = Vec::new();
        if !self.sources_matter() && p.mana.iter().all(|u| u.until.is_none()) {
            out.extend((0..6u8).filter(|&c| pool[c as usize] > 0 && fits_unit(c)));
        } else {
            // 106.3: which unit pays can matter (a card in the game looks at sources): a color
            // made by different kinds of source is one choice per kind; otherwise one per color. So can
            // whether it is mana that lasts.
            for c in (0..6u8).filter(|&c| fits(c)) {
                let mut kinds: Vec<usize> = Vec::new();
                for (i, u) in p.mana.iter().enumerate().take(249) {
                    if u.color == c
                        && u.only.is_none()
                        && ok(u)
                        && unit_fits(u)
                        && !kinds.iter().any(|&k| {
                            p.mana[k].until == u.until && same_kind(p.mana[k].source.as_ref(), u.source.as_ref())
                        })
                    {
                        kinds.push(i);
                    }
                }
                match kinds.len() {
                    0 => {}
                    1 => out.push(c),
                    _ => out.extend(kinds.iter().map(|&i| 6 + i as u8)),
                }
            }
        }
        for (i, u) in p.mana.iter().enumerate().take(249) {
            let Some(r) = &u.only else { continue };
            // (Mana that only carries a rider or a when-spent ability pays anything: spent on what isn't a
            // spell, a cost paid while an effect resolves, it does nothing more; 106.6.)
            let met = match f.subject {
                Some(s) => self.restriction_met(r, s),
                None => r.only == tcg_ir::Pred::Any,
            };
            if unit_fits(u) && ok(u) && met {
                out.push(6 + i as u8);
            }
        }
        out
    }

    /// 601.2h: a part still to pay needs the source itself on the battlefield ({T}, loyalty,
    /// "remove counters from this").
    fn source_still_needed(&self, f: &PayFrame) -> bool {
        f.parts.iter().any(|(_, p)| {
            matches!(
                p,
                CostPart::Tap | CostPart::Loyalty(_) | CostPart::LoyaltyMinusX | CostPart::RemoveCounters { .. }
            )
        })
    }

    /// 601.2h (no partial payments, unpayable costs can't be paid): a part that could move the
    /// source (sacrifice, exile, discard) is offered while another part still needs the source
    /// only if it can be paid without the source ("{T}, Sacrifice this land": tap first).
    fn part_keeps_payment_possible(&self, f: &PayFrame, i: u32, part: &CostPart) -> bool {
        let (CostPart::Sacrifice { from, count, .. }
        | CostPart::Discard { from, count, .. }
        | CostPart::ExileFrom { from, count, .. }
        | CostPart::ReturnToHand { from, count, .. }) = part
        else {
            return true;
        };
        if !self.source_still_needed(f) {
            return true;
        }
        let sacrifice = matches!(part, CostPart::Sacrifice { .. });
        let others = self
            .eval(f.ctx, f.env_of(i), from)
            .objects()
            .into_iter()
            .filter(|&o| o != f.ctx.this && !(sacrifice && self.sac_forbidden(f.player, o, f.spell_or_ability)))
            .count();
        others as u32 >= *count
    }

    /// 702.122a: the untapped candidates of a tap-power part, and whether the chosen ones' total
    /// power is enough.
    fn tap_power(
        &self,
        f: &PayFrame,
        i: u32,
        from: &tcg_ir::Expr,
        power: &tcg_ir::Expr,
        chosen: &[ObjectId],
    ) -> (Vec<ObjectId>, bool) {
        let left = self
            .eval(f.ctx, f.env_of(i), from)
            .objects()
            .into_iter()
            .filter(|&o| self.state.object(o).is_some_and(|x| !x.tapped) && !chosen.contains(&o))
            .collect();
        let total: i64 = chosen.iter().map(|&o| i64::from(self.chars(o).and_then(|c| c.power).unwrap_or(0))).sum();
        (left, total >= self.eval(f.ctx, f.env_of(i), power).int())
    }

    /// The parts paid by choosing objects one at a time until they are enough, and then any number more
    /// (702.122a crew, 701.59a collect evidence; 702.167a craft materials, up to their most): the candidates
    /// left, and whether the chosen ones are enough. None for another part.
    fn gather(&self, f: &PayFrame, i: u32, part: &CostPart, chosen: &[ObjectId]) -> Option<(Vec<ObjectId>, bool)> {
        match part {
            CostPart::TapPower { from, power, .. } => Some(self.tap_power(f, i, from, power, chosen)),
            // 701.59a: cards from the payer's graveyard, until their total mana value is N or greater.
            CostPart::CollectEvidence(n) => {
                let left =
                    self.state.player(f.player).graveyard.iter().copied().filter(|o| !chosen.contains(o)).collect();
                let total: i64 = chosen.iter().map(|&o| i64::from(self.chars(o).map_or(0, |c| c.mana_value))).sum();
                Some((left, total >= self.eval(f.ctx, f.env_of(i), n).int()))
            }
            // 702.167a: at least `min`, at most `max` of the materials.
            CostPart::Materials { from, min, max, .. } => {
                let left = if chosen.len() as u32 >= *max {
                    Vec::new()
                } else {
                    self.eval(f.ctx, f.env_of(i), from).objects().into_iter().filter(|o| !chosen.contains(o)).collect()
                };
                Some((left, chosen.len() as u32 >= *min))
            }
            _ => None,
        }
    }

    /// Pay what a gathering part chose: the part is paid.
    fn finish_gather(&mut self, mut f: Box<PayFrame>, i: u32, chosen: Vec<ObjectId>) -> Next {
        let Some((_, part)) = f.parts.iter().find(|(j, _)| *j == i).cloned() else { return Next::Keep(Frame::Pay(f)) };
        f.parts.retain(|(j, _)| *j != i);
        let exile = |o: ObjectId| Event::Move {
            object: o,
            card: None,
            from: Zone::Exile,
            to: Zone::Exile,
            position: Position::Top,
            tapped: false,
            controller: None,
            new: None,
        };
        let mut events: Vec<Event> = Vec::new();
        match part {
            CostPart::TapPower { bind, .. } => {
                if bind != tcg_ir::Bind::NONE {
                    events.extend(Self::bind_paid(&mut f, bind.0, Value::Objects(chosen.clone())));
                }
                events.extend(chosen.iter().map(|&object| Event::Tap { object }));
            }
            // 701.59a: exiled; paying it is collecting evidence.
            CostPart::CollectEvidence(_) => {
                f.linking.extend(chosen.iter().copied());
                events.extend(chosen.iter().map(|&o| exile(o)));
                let player = f.player;
                events.push(Event::KeywordAction {
                    player,
                    action: "collect-evidence".into(),
                    object: None,
                    with: None,
                });
            }
            // 702.167a: exiled; the binding follows them into exile (400.7j).
            CostPart::Materials { bind, .. } => {
                if bind != tcg_ir::Bind::NONE {
                    events.extend(Self::bind_paid(&mut f, bind.0, Value::Objects(chosen.clone())));
                    if bind != tcg_ir::Bind::ALT {
                        f.rebind = Some((bind.0, chosen.clone(), true));
                    }
                }
                f.linking.extend(chosen.iter().copied());
                events.extend(chosen.iter().map(|&o| exile(o)));
            }
            _ => {}
        }
        Next::Call(Frame::Pay(f), propose(Cause::Cost, events))
    }

    /// 118.3: the permanents the next counter of a remove-from part can come from.
    fn remove_among(
        &self,
        f: &PayFrame,
        i: u32,
        from: &tcg_ir::Expr,
        left: u32,
        one: bool,
        chosen: &[ObjectId],
    ) -> Vec<ObjectId> {
        self.eval(f.ctx, f.env_of(i), from)
            .objects()
            .into_iter()
            .filter(|&o| {
                let have = self.state.object(o).filter(|x| x.zone == Zone::Battlefield);
                let have = have.map_or(0, |x| x.counters.iter().map(|c| c.1).sum::<u32>());
                have >= if one { left } else { 1 } && (!one || chosen.iter().all(|c| *c == o))
            })
            .collect()
    }

    /// 122.1: the kinds of counters on a permanent, in the order their choice is numbered.
    pub(crate) fn counter_kinds_on(&self, o: ObjectId) -> Vec<alloc::string::String> {
        let mut kinds: Vec<_> = self
            .state
            .object(o)
            .map(|x| x.counters.iter().filter(|c| c.1 > 0).map(|c| c.0.clone()).collect())
            .unwrap_or_default();
        kinds.sort();
        kinds
    }

    /// 118.3: remove one counter of the permanent's kind `k` as part of a cost.
    fn remove_for_cost(&mut self, f: Box<PayFrame>, object: ObjectId, k: usize) -> Next {
        let Some(kind) = self.counter_kinds_on(object).into_iter().nth(k) else { return self.finish_pay(&f, false) };
        Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![Event::RemoveCounters { object, kind, amount: 1 }]))
    }

    pub(super) fn part_payable(&self, f: &PayFrame, i: u32, part: &CostPart) -> bool {
        // A pending mana part is added to the mana owed, not paid as a part; the parts fixed
        // before a payment begins (601.2b, 601.2f: computed generic mana, "exile X", a choice of
        // costs, a whole cost given by an expression) aren't paid as parts either: offered, the
        // answer would have no way to pay them.
        if matches!(
            part,
            CostPart::Mana(_)
                | CostPart::GenericMana(_)
                | CostPart::ExileX { .. }
                | CostPart::OneOf(_)
                | CostPart::Given(_)
        ) {
            return false;
        }
        // 107.4f, 119.4: paying a Phyrexian symbol as a part is paying 2 life (its mana is
        // spent like any other).
        if matches!(part, CostPart::Phyrexian(_)) {
            // 119.8: not while the player's life total can't change.
            return self.state.player(f.player).life >= 2 && !self.cant_pay_life(f.player, f.spell_or_ability);
        }
        let cost = Cost { mana: None, parts: vec![part.clone()] };
        self.afford_env(f.player, f.ctx, f.env_of(i), &cost, Some(f.ctx.this), f.spell_or_ability) != Afford::Unpayable
    }

    pub(crate) fn step_pay(&mut self, mut f: Box<PayFrame>) -> Next {
        let player = f.player;
        // 800.4f: a cost a player who left would pay (or choose whether to pay) isn't paid.
        if self.state.player(player).lost.is_some() {
            return self.finish_pay(&f, false);
        }
        // 607.2a, 607.2q: the cards a part just exiled, as the cards they became in exile, are linked to
        // the object the cost is paid for (a spell's links pass to the permanent it becomes).
        if !f.linking.is_empty() {
            let source = f.ctx.this;
            let links: Vec<_> = core::mem::take(&mut f.linking)
                .into_iter()
                .filter_map(|o| self.state.follow(o, crate::invariants::Why::CostMoved))
                .filter(|n| self.state.object(*n).is_some_and(|x| x.zone == Zone::Exile))
                .map(|object| (Cause::Procedure, Event::Link { source, object, auto: false }, None))
                .collect();
            if !links.is_empty() {
                self.apply_events(links);
            }
        }
        // 400.7j: the cards a cost moved to a public zone, as the objects they became.
        if let Some((slot, old, many)) = f.rebind.take() {
            let new: Vec<ObjectId> = old
                .iter()
                .filter_map(|&o| {
                    self.state
                        .follow(o, crate::invariants::Why::CostMoved)
                        .filter(|n| self.state.object(*n).is_some_and(|x| x.zone.is_public()))
                })
                .collect();
            if new.len() == old.len() {
                let value = if many { Value::Objects(new) } else { Value::Object(new[0]) };
                return match Self::bind_paid(&mut f, slot, value) {
                    Some(e) => Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![e])),
                    None => Next::Keep(Frame::Pay(f)),
                };
            }
        }
        // A mana cost that depends on what another part chose ("pay its mana cost"): added to
        // the mana owed once it can be read (the bindings are the spell's or ability's).
        // (Computed generic mana still a part, read in the payment's own context, joins it too.)
        if f.parts.iter().any(|(_, p)| matches!(p, CostPart::Mana(_) | CostPart::GenericMana(_))) {
            if let Some(o) = f.object
                && let Some(d) = self.state.stack_data(o)
            {
                f.env = d.env.clone();
            }
            let ctx = f.ctx;
            let env = f.env.clone();
            let mut added = tcg_ir::ManaCost::default();
            let mut any = false;
            f.parts.retain(|(_, p)| match p {
                CostPart::GenericMana(e) => {
                    added.generic += self.eval(ctx, &env, e).int().clamp(0, i64::from(u32::MAX)) as u32;
                    any = true;
                    false
                }
                CostPart::Mana(e) => match self.eval(ctx, &env, e) {
                    Value::Mana(c) => {
                        added.add(&c);
                        any = true;
                        false
                    }
                    _ => true,
                },
                _ => true,
            });
            if any {
                f.generic += added.generic;
                // 107.4h: with {S} in the cost, every symbol is matched (`hybrid_masks`): those
                // owed already join the hybrid ones too.
                if added.snow > 0 || f.hybrid.iter().any(|&h| h & 0xc0 == 0x40) {
                    let mut plain = added.colored;
                    for (k, n) in plain.iter_mut().enumerate() {
                        *n += f.colored[k];
                    }
                    let (colorless, snow) = (f.colorless + added.colorless, added.snow);
                    f.colored = [0; 5];
                    f.colorless = 0;
                    let mut only_hybrid = added;
                    (only_hybrid.colored, only_hybrid.colorless, only_hybrid.snow) = ([0; 5], 0, 0);
                    f.hybrid.extend(hybrid_masks(&only_hybrid));
                    f.hybrid.extend(super::plain_masks(plain, colorless, snow));
                } else {
                    f.colorless += added.colorless;
                    for k in 0..5 {
                        f.colored[k] += added.colored[k];
                    }
                    f.hybrid.extend(hybrid_masks(&added));
                }
                // 107.4f: its Phyrexian symbols become parts of their own.
                let mut next = f.parts.iter().map(|(j, _)| j + 1).max().unwrap_or(0).max(1000);
                for c in 0..5u8 {
                    for _ in 0..added.phyrexian[c as usize] {
                        f.parts.push((next, CostPart::Phyrexian(c)));
                        next += 1;
                    }
                }
                f.abilities_phase = added.mana_value() > 0;
            }
        }
        if f.abilities_phase {
            if self.mana_abilities(player).is_empty() {
                let mut f = f;
                f.abilities_phase = false;
                return Next::Keep(Frame::Pay(f));
            }
            return Next::Ask(Frame::Pay(f), player, DecisionKind::ManaAbilities);
        }
        if let Some((i, chosen)) = &f.choosing {
            let (i, chosen) = (*i, chosen.clone());
            // 118.3: one counter at a time; which permanent, then which kind.
            if let CostPart::RemoveFrom { from, n, one } = &f.parts.iter().find(|(j, _)| *j == i).expect("part").1 {
                let n = self.eval(f.ctx, f.env_of(i), n).int().max(0) as u32;
                let left = n.saturating_sub(chosen.len() as u32);
                if left == 0 {
                    f.parts.retain(|(j, _)| *j != i);
                    f.choosing = None;
                    return Next::Keep(Frame::Pay(f));
                }
                let among = self.remove_among(&f, i, from, left, *one, &chosen);
                let one = *one;
                return Next::Ask(
                    Frame::Pay(f),
                    player,
                    DecisionKind::ChooseObject {
                        reason: Reason::CounterCost { one },
                        from: among,
                        remaining: left,
                        can_stop: false,
                    },
                );
            }
            // 702.122a, 701.59a, 702.167a: one object at a time; once they are enough, the player may stop.
            let part = &f.parts.iter().find(|(j, _)| *j == i).expect("part").1;
            if let Some((left, enough)) = self.gather(&f, i, part, &chosen) {
                if enough && left.is_empty() {
                    f.choosing = None;
                    return self.finish_gather(f, i, chosen);
                }
                return Next::Ask(
                    Frame::Pay(f),
                    player,
                    DecisionKind::ChooseObject {
                        reason: Reason::Cost,
                        from: left,
                        remaining: u32::from(!enough),
                        can_stop: enough,
                    },
                );
            }
            let (from, count) = match &f.parts.iter().find(|(j, _)| *j == i).expect("part").1 {
                // 118.3: what a rule forbids sacrificing for costs isn't offered.
                CostPart::Sacrifice { from, count, .. } => (
                    self.eval(f.ctx, f.env_of(i), from)
                        .objects()
                        .into_iter()
                        .filter(|&o| !self.sac_forbidden(f.player, o, f.spell_or_ability))
                        .collect(),
                    *count,
                ),
                CostPart::Discard { from, count, .. }
                | CostPart::ExileFrom { from, count, .. }
                | CostPart::ReturnToHand { from, count, .. } => (self.eval(f.ctx, f.env_of(i), from).objects(), *count),
                // 701.4a: the one card revealed or permanent chosen.
                CostPart::Behold { from, .. } => (self.eval(f.ctx, f.env_of(i), from).objects(), 1),
                // 701.68a: the one creature that gets the counters.
                // 701.68b: not one that can't have them.
                CostPart::Blight { from, .. } => (
                    self.eval(f.ctx, f.env_of(i), from)
                        .objects()
                        .into_iter()
                        .filter(|&o| !self.counters_barred(o, "-1/-1", f.player))
                        .collect(),
                    1,
                ),
                CostPart::TapUntapped { from, count, .. } => (
                    self.eval(f.ctx, f.env_of(i), from)
                        .objects()
                        .into_iter()
                        .filter(|&o| self.state.object(o).is_some_and(|x| !x.tapped))
                        .collect(),
                    *count,
                ),
                // (`handle_pay` chooses only for the parts above.)
                _ => {
                    f.choosing = None;
                    return Next::Keep(Frame::Pay(f));
                }
            };
            let left: Vec<ObjectId> = from.into_iter().filter(|o| !chosen.contains(o)).collect();
            let remaining = count - chosen.len() as u32;
            return Next::Ask(
                Frame::Pay(f),
                player,
                DecisionKind::ChooseObject { reason: Reason::Cost, from: left, remaining, can_stop: false },
            );
        }
        if Self::mana_paid(&f) && f.parts.is_empty() {
            return self.finish_pay(&f, true);
        }
        let can_spend =
            !self.spendable(&f).is_empty() || !self.convokable(&f).is_empty() || !self.delvable(&f).is_empty();
        let can_part = f.parts.iter().any(|(i, p)| self.part_payable(&f, *i, p));
        if !can_spend && !can_part && !f.cancellable {
            return self.finish_pay(&f, false);
        }
        if !can_spend && !can_part {
            // Only Cancel remains: the payment can't be completed (118.3).
            let ((generic, colored), parts) = (f.owed(), f.parts.len() as u32);
            return Next::Ask(Frame::Pay(f), player, DecisionKind::Pay { generic, colored, parts });
        }
        let ((generic, colored), parts) = (f.owed(), f.parts.len() as u32);
        Next::Ask(Frame::Pay(f), player, DecisionKind::Pay { generic, colored, parts })
    }

    pub(crate) fn handle_pay(&mut self, mut f: Box<PayFrame>, r: Response) -> Next {
        match r {
            Response::ActivateMana { source, ability } => {
                let player = f.player;
                Next::Call(Frame::Pay(f), Frame::ManaAbility { player, source, ability, stage: 0 })
            }
            // Ending a tap-power choice whose power is enough (702.122a "any number"). (Done
            // during the mana abilities ends those, even while a part's choice is under way: a
            // mana cost read from what that choice took.)
            Response::Done if f.choosing.is_some() && !f.abilities_phase => {
                let (i, chosen) = f.choosing.clone().expect("choosing");
                let enough = f
                    .parts
                    .iter()
                    .find(|(j, _)| *j == i)
                    .and_then(|(_, p)| self.gather(&f, i, p, &chosen))
                    .is_some_and(|(_, enough)| enough);
                if enough {
                    f.choosing = None;
                    return self.finish_gather(f, i, chosen);
                }
                // (Not offered: the choice goes on.)
                Next::Keep(Frame::Pay(f))
            }
            Response::Done => {
                f.abilities_phase = false;
                Next::Keep(Frame::Pay(f))
            }
            Response::Cancel => self.finish_pay(&f, false),
            // 702.66a: exile a card from the graveyard instead of paying one generic mana.
            Response::Delve(card) => {
                f.generic -= 1;
                // 607.2q: exiled while paying the spell's cost.
                f.linking.push(card);
                Next::Call(
                    Frame::Pay(f),
                    propose(
                        Cause::Cost,
                        vec![Event::Move {
                            object: card,
                            card: None,
                            from: Zone::Graveyard,
                            to: Zone::Exile,
                            position: Position::Top,
                            tapped: false,
                            controller: None,
                            new: None,
                        }],
                    ),
                )
            }
            // 702.51a: tap a creature instead of paying one mana.
            Response::Convoke { creature, color } => {
                // 701.67b: a tap that neither convoke nor improvise allows pays the waterbend's mana.
                if color.is_none() && f.waterbend > 0 {
                    let ch = self.chars(creature);
                    let improvised = f.improvise && ch.as_ref().is_some_and(|c| c.is(CardType::Artifact));
                    let convoked = f.convoke && ch.as_ref().is_some_and(|c| c.is(CardType::Creature));
                    if !improvised && !convoked {
                        f.waterbend -= 1;
                    }
                }
                match color {
                    Some(k) if f.colored[k as usize] > 0 => f.colored[k as usize] -= 1,
                    // 107.4e: toward the generic and hybrid symbols.
                    Some(k) if !f.hybrid.is_empty() => f.spent.push(k),
                    None if !f.hybrid.is_empty() => f.spent.push(5),
                    _ => f.generic -= 1,
                }
                Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![Event::Tap { object: creature }]))
            }
            Response::Spend(s) => {
                let player = f.player;
                // A color: its first unrestricted unit; 6 + i: unit i.
                let mana = &self.state.player(player).mana;
                let unit = if s >= 6 {
                    usize::from(s - 6)
                } else {
                    let only_from = f.subject.and_then(|x| self.spend_only_from(x));
                    mana.iter()
                        .position(|u| {
                            u.color == s && u.only.is_none() && only_from.as_ref().is_none_or(|from| unit_from(u, from))
                        })
                        .expect("spendable")
                };
                let (c, event) = (mana[unit].color, Event::SpendMana { player, unit: unit as u32 });
                let source = mana[unit].source.clone();
                let rider = mana[unit].only.as_ref().and_then(|r| r.rider.clone().map(|x| (x, r.this, r.you)));
                let when_spent =
                    mana[unit].only.as_ref().and_then(|r| r.when_spent.clone().map(|x| (x, r.this, r.you)));
                // Colored first, then a Phyrexian symbol of that color (only its color or life
                // pays it, so this is never worse than paying generic), then generic.
                let phyrexian = f.parts.iter().position(|(_, p)| match p {
                    CostPart::Phyrexian(k) => c == *k || f.wild > 0,
                    _ => false,
                });
                if c < 5 && f.colored[c as usize] > 0 {
                    f.colored[c as usize] -= 1;
                } else if c == 5 && f.colorless > 0 {
                    // 107.4c: colorless mana pays {C} first (only it can).
                    f.colorless -= 1;
                } else if f.wild > 0 && f.colored != [0; 5] {
                    // 609.4b: as though it were of a color still owed.
                    let k = f.colored.iter().position(|&n| n > 0).expect("owed");
                    f.colored[k] -= 1;
                } else if f.wild > 1 && f.colorless > 0 {
                    f.colorless -= 1;
                } else if let Some(k) = phyrexian {
                    f.parts.remove(k);
                } else if !f.hybrid.is_empty() {
                    // 107.4e: toward the generic and hybrid symbols (107.4h: and {S}, which asks
                    // whether a snow source made it).
                    f.spent.push(super::unit_code(if f.wild > 0 { 6 } else { c }, source.as_ref()));
                } else {
                    f.generic -= 1;
                }
                // 601.2h: mana spent to cast a spell is recorded on it (by color).
                let mut events = vec![event];
                if let Some(spell) = f.object
                    && self.state.stack_data(spell).is_none_or(|d| d.ability.is_none())
                    && self
                        .state
                        .object(spell)
                        .is_some_and(|o| o.zone == Zone::Stack && o.instance != crate::state::NO_INSTANCE)
                {
                    events.push(Event::ManaSpentOn { object: spell, color: c, source });
                    // 106.6: "… and that spell can't be countered": for as long as it's that spell.
                    if let Some(((when, mods), this, you)) = rider
                        && self.matches(Ctx { this, you, it: None }, &[], spell, &when)
                    {
                        events.push(Event::CreateEffect {
                            source: this,
                            card: None,
                            controller: you,
                            duration: tcg_ir::Duration::Forever,
                            // (The set names the spell, bound: a rule effect's set is read again, 611.2c.)
                            rules: alloc::vec![tcg_ir::Rule::Affect { set: tcg_ir::Expr::Var(tcg_ir::Bind(0)), mods }],
                            sets: alloc::vec![alloc::vec![spell]],
                            players: alloc::vec![Vec::new()],
                            env: alloc::vec![Value::Object(spell)],
                            x: 0,
                            grant_args: Vec::new(),
                            follows: None,
                            id: None,
                            copied: None,
                        });
                    }
                    // 603.7a: "when that mana is spent to cast [PRED] spell": its ability triggers, with the spell.
                    if let Some(((w, env), this, you)) = when_spent
                        && self.matches(Ctx { this, you, it: None }, &env, spell, &w.spells)
                    {
                        let mut env = env;
                        env.resize(w.program.binds.len().max(env.len()), Value::None);
                        env[w.spell.0 as usize] = Value::Object(spell);
                        let card = self
                            .state
                            .object(this)
                            .map(|o| o.card)
                            .or_else(|| self.state.lki(this).map(|l| l.card))
                            .unwrap_or(crate::db::CardId(0));
                        events.push(Event::AbilityTriggered {
                            created: 0,
                            source: this,
                            card,
                            ability: u16::MAX,
                            controller: you,
                            env,
                            program: Some(w.program.clone()),
                            origin: None,
                            instance: u32::MAX,
                            among: Vec::new(),
                        });
                    }
                }
                Next::Call(Frame::Pay(f), propose(Cause::Cost, events))
            }
            Response::PayPart(i) => {
                let part = f.parts.iter().find(|(j, _)| *j == i).expect("part").1.clone();
                match part {
                    CostPart::Tap => {
                        f.parts.retain(|(j, _)| *j != i);
                        let object = f.ctx.this;
                        // 106.12: a mana ability with {T} in its cost taps its permanent for mana
                        // (Golden Egg's "{1}, {T}, Sacrifice": Kinnan, Wild Growth see it).
                        let cause = if f.for_mana { Cause::TapForMana } else { Cause::Cost };
                        Next::Call(Frame::Pay(f), propose(cause, vec![Event::Tap { object }]))
                    }
                    // 701.43a: "Exert this": the source.
                    CostPart::Exert => {
                        f.parts.retain(|(j, _)| *j != i);
                        let events = self.exert_events(f.ctx.this, f.player);
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, events))
                    }
                    // 701.17a: the top N cards into the graveyard.
                    CostPart::Mill(n) => {
                        f.parts.retain(|(j, _)| *j != i);
                        let lib = self.state.player(f.player).library.clone();
                        let top: Vec<ObjectId> = lib.iter().rev().take(n as usize).copied().collect();
                        let mut events: Vec<Event> =
                            top.iter().map(|&o| crate::frames::move_to(o, Zone::Graveyard, Position::Top)).collect();
                        // Each card milled is the keyword action `mill` (as the prelude's `mill` raises it),
                        // naming the card it was: matched as the card it became in this batch.
                        events.extend(top.iter().map(|&o| Event::KeywordAction {
                            player: f.player,
                            action: "mill".into(),
                            object: Some(o),
                            with: None,
                        }));
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, events))
                    }
                    // 107.4f: a Phyrexian symbol paid with 2 life.
                    CostPart::Phyrexian(_) => {
                        f.parts.retain(|(j, _)| *j != i);
                        let player = f.player;
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![Event::LifeLoss { player, amount: 2 }]))
                    }
                    CostPart::PayLife(n) => {
                        f.parts.retain(|(j, _)| *j != i);
                        let player = f.player;
                        // 119.4: paying life is losing it.
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, vec![Event::LifeLoss { player, amount: n }]))
                    }
                    CostPart::PayLifeExpr(e) => {
                        let amount = self.eval(f.ctx, f.env_of(i), &e).int().clamp(0, i64::from(u32::MAX)) as u32;
                        f.parts.retain(|(j, _)| *j != i);
                        let player = f.player;
                        let events = if amount > 0 { vec![Event::LifeLoss { player, amount }] } else { Vec::new() };
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, events))
                    }
                    // 107.14: paying {E} removes energy counters from the payer.
                    CostPart::PayEnergy(e) => {
                        let amount = self.eval(f.ctx, f.env_of(i), &e).int().clamp(0, i64::from(u32::MAX)) as u32;
                        f.parts.retain(|(j, _)| *j != i);
                        let player = f.player;
                        let kind = alloc::string::String::from("energy");
                        let events = if amount > 0 {
                            vec![Event::RemovePlayerCounters { player, kind, amount }]
                        } else {
                            Vec::new()
                        };
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, events))
                    }
                    // 606.4: loyalty counters as the cost (and 606.3's once per turn).
                    CostPart::Loyalty(_) | CostPart::LoyaltyMinusX => {
                        let n = match part {
                            CostPart::Loyalty(n) => n,
                            // The announced X (601.2b, 107.3a).
                            _ => -(self.eval(f.ctx, f.env_of(i), &tcg_ir::Expr::X).int().clamp(0, 0x7fff_ffff) as i32),
                        };
                        f.parts.retain(|(j, _)| *j != i);
                        let object = f.ctx.this;
                        let kind = alloc::string::String::from("loyalty");
                        let mut events = vec![Event::LoyaltyActivated { object }];
                        match n {
                            1.. => {
                                events.push(Event::PutCounters { object, kind, amount: n as u32, by: Some(f.player) })
                            }
                            ..0 => events.push(Event::RemoveCounters { object, kind, amount: n.unsigned_abs() }),
                            0 => {}
                        }
                        Next::Call(Frame::Pay(f), propose(Cause::Cost, events))
                    }
                    CostPart::RemoveCounters { kind, n } => {
                        f.parts.retain(|(j, _)| *j != i);
                        let object = f.ctx.this;
                        Next::Call(
                            Frame::Pay(f),
                            propose(Cause::Cost, vec![Event::RemoveCounters { object, kind, amount: n }]),
                        )
                    }
                    // The parts paid by choosing objects, one at a time.
                    CostPart::Sacrifice { .. }
                    | CostPart::Discard { .. }
                    | CostPart::ExileFrom { .. }
                    | CostPart::ReturnToHand { .. }
                    | CostPart::TapUntapped { .. }
                    | CostPart::TapPower { .. }
                    | CostPart::CollectEvidence(_)
                    | CostPart::Materials { .. }
                    | CostPart::Behold { .. }
                    | CostPart::Blight { .. }
                    | CostPart::RemoveFrom { .. } => {
                        f.choosing = Some((i, Vec::new()));
                        Next::Keep(Frame::Pay(f))
                    }
                    // Not paid as a part (`part_payable` never offers it): nothing is paid, the
                    // payment is asked for again.
                    CostPart::Mana(_)
                    | CostPart::GenericMana(_)
                    | CostPart::ExileX { .. }
                    | CostPart::OneOf(_)
                    | CostPart::Waterbend(_)
                    | CostPart::Given(_) => Next::Keep(Frame::Pay(f)),
                }
            }
            // 118.3: the kind of the counter removed.
            Response::Number(n) if f.kind_on.is_some() => {
                let o = f.kind_on.take().expect("a permanent");
                self.remove_for_cost(f, o, n as usize)
            }
            Response::Object(o) => {
                let (i, mut chosen) = f.choosing.take().expect("choosing");
                chosen.push(o);
                let part = f.parts.iter().find(|(j, _)| *j == i).expect("part").1.clone();
                if let CostPart::RemoveFrom { .. } = part {
                    f.choosing = Some((i, chosen));
                    let kinds = self.counter_kinds_on(o).len();
                    if kinds > 1 {
                        f.kind_on = Some(o);
                        let player = f.player;
                        return Next::Ask(
                            Frame::Pay(f),
                            player,
                            DecisionKind::ChooseNumber {
                                reason: Reason::CounterKind { kinds: self.counter_kinds_on(o) },
                                min: 0,
                                max: kinds as u32 - 1,
                            },
                        );
                    }
                    return self.remove_for_cost(f, o, 0);
                }
                // 702.122a, 701.59a, 702.167a: keep choosing (step_pay asks again, or ends it when none is left).
                if let CostPart::TapPower { .. } | CostPart::CollectEvidence(_) | CostPart::Materials { .. } = part {
                    f.choosing = Some((i, chosen));
                    return Next::Keep(Frame::Pay(f));
                }
                // 701.4a: a card from the hand is revealed (a permanent is only chosen); "and exile it": exiled.
                if let CostPart::Behold { exile, .. } = part {
                    f.parts.retain(|(j, _)| *j != i);
                    let mut events: Vec<Event> = Vec::new();
                    if self.state.object(o).is_some_and(|x| x.zone == Zone::Hand) {
                        let to = crate::ids::PlayerSet::all(self.state.players());
                        events.push(Event::Reveal { objects: vec![o], to });
                    }
                    if exile {
                        f.linking.push(o);
                        events.push(Event::Move {
                            object: o,
                            card: None,
                            from: Zone::Exile,
                            to: Zone::Exile,
                            position: Position::Top,
                            tapped: false,
                            controller: None,
                            new: None,
                        });
                    }
                    if events.is_empty() {
                        return Next::Keep(Frame::Pay(f));
                    }
                    return Next::Call(Frame::Pay(f), propose(Cause::Cost, events));
                }
                // 701.68a, c, d: N -1/-1 counters on the creature chosen, then the player has blighted.
                if let CostPart::Blight { bind, n, .. } = part {
                    f.parts.retain(|(j, _)| *j != i);
                    let mut events: Vec<Event> = Vec::new();
                    if bind != tcg_ir::Bind::NONE {
                        events.extend(Self::bind_paid(&mut f, bind.0, Value::Object(o)));
                    }
                    let player = f.player;
                    if n > 0 {
                        events.push(Event::PutCounters {
                            object: o,
                            kind: "-1/-1".into(),
                            amount: n,
                            by: Some(player),
                        });
                    }
                    events.push(Event::KeywordAction { player, action: "blight".into(), object: None, with: Some(o) });
                    return Next::Call(Frame::Pay(f), propose(Cause::Cost, events));
                }
                if let CostPart::TapUntapped { bind, count, .. } = part {
                    if (chosen.len() as u32) < count {
                        f.choosing = Some((i, chosen));
                        return Next::Keep(Frame::Pay(f));
                    }
                    f.parts.retain(|(j, _)| *j != i);
                    let mut events: Vec<Event> = Vec::new();
                    if bind != tcg_ir::Bind::NONE {
                        let value = if count == 1 { Value::Object(chosen[0]) } else { Value::Objects(chosen.clone()) };
                        events.extend(Self::bind_paid(&mut f, bind.0, value));
                    }
                    events.extend(chosen.iter().map(|&object| Event::Tap { object }));
                    return Next::Call(Frame::Pay(f), propose(Cause::Cost, events));
                }
                let (bind, count, to, cause) = match part {
                    CostPart::Sacrifice { bind, count, .. } => (bind, count, Zone::Graveyard, Cause::Sacrifice),
                    CostPart::Discard { bind, count, .. } => (bind, count, Zone::Graveyard, Cause::Discard),
                    CostPart::ExileFrom { bind, count, .. } => (bind, count, Zone::Exile, Cause::Exile),
                    CostPart::ReturnToHand { bind, count, .. } => (bind, count, Zone::Hand, Cause::Effect),
                    // (`handle_pay` chooses only for the parts above: nothing is paid.)
                    _ => return Next::Keep(Frame::Pay(f)),
                };
                if (chosen.len() as u32) < count {
                    f.choosing = Some((i, chosen));
                    return Next::Keep(Frame::Pay(f));
                }
                f.parts.retain(|(j, _)| *j != i);
                // 607.2a, 607.2q: exiled to pay the cost.
                if to == Zone::Exile {
                    f.linking.extend(chosen.iter().copied());
                }
                let mut events: Vec<Event> = Vec::new();
                // The binding is Live: the objects as they were (608.2h reads their LKI).
                if bind != tcg_ir::Bind::NONE {
                    let value = if count == 1 { Value::Object(chosen[0]) } else { Value::Objects(chosen.clone()) };
                    events.extend(Self::bind_paid(&mut f, bind.0, value));
                    if cause != Cause::Sacrifice && bind != tcg_ir::Bind::ALT {
                        f.rebind = Some((bind.0, chosen.clone(), count != 1));
                    }
                }
                events.extend(chosen.iter().map(|&o| Event::Move {
                    object: o,
                    card: None,
                    from: to,
                    to,
                    position: Position::Top,
                    tapped: false,
                    controller: None,
                    new: None,
                }));
                // 701.21a: sacrificing as a cost is sacrificing ("whenever you sacrifice"); 701.9a:
                // discarding as a cost is discarding ("if you've discarded a card this turn",
                // madness). Exiling as a cost keeps the Cost cause.
                let cause = match cause {
                    Cause::Sacrifice => Cause::Sacrifice,
                    Cause::Discard => Cause::DiscardCost,
                    _ => Cause::Cost,
                };
                // 702.29a: a discard paying a cycling ability's cost is cycling the card.
                let cycling = cause == Cause::DiscardCost
                    && f.object.and_then(|o| self.state.object(o)).is_some_and(|o| self.db.is_cycling_holder(o.card));
                let cause = if cycling { Cause::Cycle } else { cause };
                Next::Call(Frame::Pay(f), propose(cause, events))
            }
            other => unreachable!("pay response {other:?}"),
        }
    }

    pub(crate) fn legal_pay(&self, f: &PayFrame, out: &mut Vec<Response>) {
        if f.abilities_phase {
            // Not the mana ability of a source whose own {T} is still to be paid, here or in a
            // payment this one is part of: tapping it now would leave that cost unpayable (a
            // "{1}, {T}: Add {R}{G}" land paying its own {1}; census r1, Mossfire Valley).
            let tapping: Vec<ObjectId> = core::iter::once(f)
                .chain(self.frames.iter().filter_map(|x| match x {
                    Frame::Pay(p) => Some(p.as_ref()),
                    _ => None,
                }))
                .filter(|p| p.parts.iter().any(|(_, c)| matches!(c, CostPart::Tap)))
                .map(|p| p.ctx.this)
                .collect();
            out.extend(
                self.mana_abilities(f.player)
                    .into_iter()
                    .filter(|(source, _)| !tapping.contains(source))
                    .map(|(source, ability)| Response::ActivateMana { source, ability }),
            );
            out.push(Response::Done);
        } else if let Some((i, chosen)) = &f.choosing
            && let Some((left, enough)) =
                self.gather(f, *i, &f.parts.iter().find(|(j, _)| j == i).expect("part").1, chosen)
        {
            out.extend(left.into_iter().map(Response::Object));
            if enough {
                out.push(Response::Done);
            }
        } else if let Some((i, chosen)) = &f.choosing
            && let CostPart::RemoveFrom { from, n, one } = &f.parts.iter().find(|(j, _)| j == i).expect("part").1
        {
            let left = (self.eval(f.ctx, f.env_of(*i), n).int().max(0) as u32).saturating_sub(chosen.len() as u32);
            out.extend(self.remove_among(f, *i, from, left, *one, chosen).into_iter().map(Response::Object));
        } else if let Some((i, chosen)) = &f.choosing {
            let waiting = self.source_still_needed(f);
            let env = f.env_of(*i);
            let from = match &f.parts.iter().find(|(j, _)| j == i).expect("part").1 {
                CostPart::Sacrifice { from, .. } => self
                    .eval(f.ctx, env, from)
                    .objects()
                    .into_iter()
                    .filter(|&o| !self.sac_forbidden(f.player, o, f.spell_or_ability))
                    .collect(),
                CostPart::Discard { from, .. }
                | CostPart::ExileFrom { from, .. }
                | CostPart::Blight { from, .. }
                | CostPart::Behold { from, .. }
                | CostPart::ReturnToHand { from, .. } => self.eval(f.ctx, env, from).objects(),
                CostPart::TapUntapped { from, .. } => self
                    .eval(f.ctx, env, from)
                    .objects()
                    .into_iter()
                    .filter(|&o| self.state.object(o).is_some_and(|x| !x.tapped))
                    .collect(),
                _ => Vec::new(),
            };
            out.extend(
                from.into_iter()
                    .filter(|o| !chosen.contains(o) && !(waiting && *o == f.ctx.this))
                    .map(Response::Object),
            );
        } else {
            out.extend(self.spendable(f).into_iter().map(Response::Spend));
            out.extend(self.convokable(f));
            out.extend(self.delvable(f));
            out.extend(
                f.parts
                    .iter()
                    .filter(|(i, p)| self.part_payable(f, *i, p) && self.part_keeps_payment_possible(f, *i, p))
                    .map(|(i, _)| Response::PayPart(*i)),
            );
        }
        if f.cancellable {
            out.push(Response::Cancel);
        }
    }
}
