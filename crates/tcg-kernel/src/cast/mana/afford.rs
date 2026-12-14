//! Finding a payment for a cost (601.2g-h, 118.3): the auto-payer's search over mana sources and
//! the other cost parts.

use super::*;

impl Game {
    /// arch: engine.mana.afford: whether `p` can pay `cost`. Exact (Hall's condition over the five colors)
    /// while every mana source gives one unit of one of a set of colors; `Unknown` otherwise.
    /// `spell_or_ability`: the cost is a spell's or an activated ability's, which rules forbidding
    /// costs restrict (118.3; `cant_pay_life`), not a special action's or one
    /// paid while something resolves (118.12).
    pub(crate) fn afford(
        &self,
        p: PlayerId,
        ctx: Ctx,
        cost: &Cost,
        source: Option<ObjectId>,
        spell_or_ability: bool,
    ) -> Afford {
        self.afford_env(p, ctx, &[], cost, source, spell_or_ability)
    }

    /// `afford`, with the bindings the cost reads (an ability instance's arguments).
    pub(crate) fn afford_env(
        &self,
        p: PlayerId,
        ctx: Ctx,
        env: &[Value],
        cost: &Cost,
        source: Option<ObjectId>,
        spell_or_ability: bool,
    ) -> Afford {
        // A whole cost given by a keyword's cost parameter: that cost, from the payer's point of
        // view (CostPart::Given).
        if let [CostPart::Given(e)] = cost.parts.as_slice() {
            return match self.eval(ctx, env, e) {
                Value::Cost(c) => self.afford_env(p, Ctx { you: p, ..ctx }, &[], &c, source, spell_or_ability),
                _ => Afford::Unpayable,
            };
        }
        // 601.2b: whichever of the costs could be paid.
        if let Some(i) = cost.parts.iter().position(|p| matches!(p, CostPart::OneOf(_))) {
            let mut best = Afford::Unpayable;
            for c in one_of_ways(cost, i) {
                match self.afford_env(p, ctx, env, &c, source, spell_or_ability) {
                    Afford::Payable => return Afford::Payable,
                    Afford::Unknown => best = Afford::Unknown,
                    Afford::Unpayable => {}
                }
            }
            return best;
        }
        // Mana replacement effects and triggered mana abilities (Mana Reflection, Overgrowth)
        // can make more mana than the sources show: their total isn't known in advance.
        let grows = self.mana_can_grow();
        let mut unknown = grows;
        // Bounded for the upper bound below (`None`: it can't be).
        let growth = if grows { self.mana_growth() } else { Some(0) };
        // Non-mana components.
        let mut reserved: Vec<ObjectId> = Vec::new();
        let mut extra_mana = tcg_ir::ManaCost::default();
        // 701.67a: generic mana the payer may pay by tapping artifacts and creatures instead.
        let mut waterbend = 0u32;
        // 702.167a: each group of a craft ability's materials, its candidates and how many it takes.
        let mut materials: Vec<(Vec<ObjectId>, u32)> = Vec::new();
        for part in &cost.parts {
            match part {
                // 701.68b: a creature to put the counters on (it may still tap for mana: counters take nothing).
                CostPart::Blight { from, .. } => {
                    if self.cost_candidates(ctx, env, part, from, spell_or_ability).is_empty() {
                        return Afford::Unpayable;
                    }
                }
                // 701.59b: cards in the graveyard with total mana value N or greater (an X not yet announced
                // may be 0).
                CostPart::CollectEvidence(e) => {
                    let need = if *e == tcg_ir::Expr::X { 0 } else { self.eval(ctx, env, e).int() };
                    let have: i64 = self
                        .state
                        .player(p)
                        .graveyard
                        .iter()
                        .filter(|&&o| self.casting_probe.get() != Some(o))
                        .map(|&o| i64::from(self.chars(o).map_or(0, |c| c.mana_value)))
                        .sum();
                    if have < need {
                        return Afford::Unpayable;
                    }
                }
                // 701.4a: a card to reveal or a permanent to choose; one exiled may be a mana source.
                CostPart::Behold { from, exile } => {
                    let c = self.cost_candidates(ctx, env, part, from, spell_or_ability);
                    if c.is_empty() {
                        return Afford::Unpayable;
                    }
                    if *exile {
                        reserved.extend(c);
                    }
                }
                // 702.167a: enough materials (some may be mana sources).
                CostPart::Materials { from, min, .. } => {
                    let c = self.cost_candidates(ctx, env, part, from, spell_or_ability);
                    if (c.len() as u32) < *min {
                        return Afford::Unpayable;
                    }
                    materials.push((c.clone(), *min));
                    reserved.extend(c);
                }
                // (An X not yet announced may be 0.)
                CostPart::Waterbend(e) => {
                    if *e != tcg_ir::Expr::X {
                        waterbend += self.eval(ctx, env, e).int().max(0) as u32;
                    }
                }
                CostPart::Tap => {
                    // A source that left (e.g. sacrificed as another part of this cost) can't tap.
                    let ok = source.is_some_and(|s| {
                        let Some(o) = self.state.object(s) else { return false };
                        let ch = self.chars(s);
                        let creature = ch.as_ref().is_some_and(|c| c.is(CardType::Creature));
                        let controller = ch.as_ref().map_or(o.controller, |c| c.controller);
                        !(o.tapped
                            || creature
                                && self.state.summoning_sick(s, controller)
                                && !ch.as_ref().is_some_and(|c| c.has("haste")))
                    });
                    if !ok {
                        return Afford::Unpayable;
                    }
                    reserved.extend(source);
                }
                // 701.43c: only a permanent on the battlefield can be exerted (it may be tapped,
                // or exerted already, 701.43b).
                CostPart::Exert => {
                    if !source.is_some_and(|s| self.state.battlefield().contains(&s)) {
                        return Afford::Unpayable;
                    }
                }
                // 701.17b, 118.3: milling N as a cost needs N cards.
                CostPart::Mill(n) => {
                    if (self.state.player(p).library.len() as u32) < *n {
                        return Afford::Unpayable;
                    }
                }
                CostPart::PayLife(n) => {
                    // 119.4; 119.8: not while the player's life total can't change (audit S8).
                    if self.state.player(p).life < i64::from(*n) || (*n > 0 && self.cant_pay_life(p, spell_or_ability))
                    {
                        return Afford::Unpayable;
                    }
                }
                // 119.4: any amount (0 always; negative is 0, 107.1b).
                CostPart::PayLifeExpr(e) => {
                    let n = self.eval(ctx, env, e).int().max(0);
                    if n > 0 && (self.state.player(p).life < n || self.cant_pay_life(p, spell_or_ability)) {
                        return Afford::Unpayable;
                    }
                }
                // 107.14, 118.3: the energy counters to remove must be there.
                CostPart::PayEnergy(e) => {
                    let n = self.eval(ctx, env, e).int().max(0);
                    if n > 0 && i64::from(self.player_counters(p, "energy")) < n {
                        return Afford::Unpayable;
                    }
                }
                // 107.4f: 2 life, or else one mana of its color.
                CostPart::Phyrexian(c) => {
                    if self.state.player(p).life < 2 || self.cant_pay_life(p, spell_or_ability) {
                        extra_mana.colored[*c as usize] += 1;
                    }
                }
                // 606.4, 118.3: counters to remove must be there.
                CostPart::Loyalty(n) if *n < 0 => {
                    if source.is_none_or(|s| self.counters_on(s, "loyalty") < n.unsigned_abs()) {
                        return Afford::Unpayable;
                    }
                }
                CostPart::Loyalty(_) => {}
                // 606.4: X may be 0 until it is announced (it is at most the counters there are).
                CostPart::LoyaltyMinusX => {}
                CostPart::RemoveCounters { kind, n } => {
                    if source.is_none_or(|s| self.counters_on(s, kind) < *n) {
                        return Afford::Unpayable;
                    }
                }
                // 118.3 (X may be 0, announced later).
                CostPart::RemoveFrom { from, n, one } => {
                    let n = if **n == tcg_ir::Expr::X { 0 } else { self.eval(ctx, env, n).int().max(0) as u32 };
                    if n > self.removable_counters(ctx, env, from, *one) {
                        return Afford::Unpayable;
                    }
                }
                CostPart::OneOf(_) => unreachable!("chosen above"),
                CostPart::TapUntapped { from, count, .. } => {
                    let c: Vec<ObjectId> = self
                        .eval(ctx, env, from)
                        .objects()
                        .into_iter()
                        .filter(|&o| self.state.object(o).is_some_and(|x| !x.tapped && x.zone == Zone::Battlefield))
                        // 118.3: not the source itself, tapped for the {T} of the same cost.
                        .filter(|&o| source != Some(o) || !cost.parts.contains(&CostPart::Tap))
                        .collect();
                    if (c.len() as u32) < *count {
                        return Afford::Unpayable;
                    }
                }
                // 702.122a: enough total power among the untapped ones (negative power adds nothing:
                // that creature needn't be tapped).
                CostPart::TapPower { from, power, .. } => {
                    let need = self.eval(ctx, env, power).int();
                    let have: i64 = self
                        .eval(ctx, env, from)
                        .objects()
                        .into_iter()
                        .filter(|&o| self.state.object(o).is_some_and(|x| !x.tapped && x.zone == Zone::Battlefield))
                        .map(|o| i64::from(self.chars(o).and_then(|c| c.power).unwrap_or(0).max(0)))
                        .sum();
                    if have < need {
                        return Afford::Unpayable;
                    }
                }
                CostPart::GenericMana(_) => unknown = true,
                // Alone in its cost (handled above); with other parts it isn't compiled.
                CostPart::Given(_) => unknown = true,
                // X may be 0 (announced later, 601.2b).
                CostPart::ExileX { .. } => {}
                // A mana cost given by an expression: part of the mana to pay (none: unpayable).
                // (X in a mana cost paid this way is 0.)
                CostPart::Mana(e) => match self.eval(ctx, env, e) {
                    Value::Mana(c) => extra_mana.add(&c),
                    // It depends on a choice made while paying ("pay its mana cost"): unknown.
                    _ => unknown = true,
                },
                CostPart::Sacrifice { from, count, .. }
                | CostPart::Discard { from, count, .. }
                | CostPart::ExileFrom { from, count, .. }
                | CostPart::ReturnToHand { from, count, .. } => {
                    let c = self.cost_candidates(ctx, env, part, from, spell_or_ability);
                    if (c.len() as u32) < *count {
                        // 601.2b: "with mana value X": some X there can be announced has them.
                        let some_x = crate::cast::activate::part_filter_reads_x(part)
                            && crate::cast::activate::MOST_FILTER_X
                                .into_iter()
                                .any(|x| self.filter_x_payable(ctx, core::slice::from_ref(part), x, spell_or_ability));
                        if !some_x {
                            return Afford::Unpayable;
                        }
                        unknown = true;
                    }
                    reserved.extend(c);
                }
            }
        }
        // 702.167a: groups of materials ("a Dinosaur, a Merfolk, …") take different objects: too few
        // between them can't pay; one object that could go to two groups makes it a matter of choice.
        if materials.len() > 1 {
            let mut all: Vec<ObjectId> = materials.iter().flat_map(|(c, _)| c.iter().copied()).collect();
            let listed = all.len();
            all.sort_unstable();
            all.dedup();
            if (all.len() as u32) < materials.iter().map(|(_, n)| n).sum::<u32>() {
                return Afford::Unpayable;
            }
            unknown |= all.len() < listed;
        }
        let mut m = cost.mana.unwrap_or_default();
        m.add(&extra_mana);
        // 701.67a, b: each untapped artifact or creature the payer controls pays one generic mana of the
        // waterbend, up to its amount (not the source tapped by the same cost). One that could also make
        // mana or pay another part: either use, so the answer is Unknown.
        if waterbend > 0 && m.generic > 0 {
            let taps_source = cost.parts.contains(&CostPart::Tap);
            let tappable: Vec<ObjectId> = self
                .state
                .battlefield()
                .iter()
                .copied()
                .filter(|&o| !(taps_source && source == Some(o)))
                .filter(|&o| {
                    self.state.object(o).is_some_and(|x| !x.tapped)
                        && self.chars(o).is_some_and(|c| {
                            c.controller == p && (c.is(CardType::Artifact) || c.is(CardType::Creature))
                        })
                })
                .collect();
            let n = waterbend.min(tappable.len() as u32).min(m.generic);
            if n > 0 {
                m.generic -= n;
                let makers: Vec<ObjectId> = self.mana_abilities(p).into_iter().map(|(o, _)| o).collect();
                let spare = tappable.iter().filter(|o| !makers.contains(o) && !reserved.contains(o)).count();
                if (spare as u32) < n {
                    unknown = true;
                }
            }
        }
        // 107.4f, 119.4: Phyrexian symbols are paid with 2 life each while the life lasts, else
        // with mana of their color. Life for some but not all: which ones is a choice (Unknown).
        let phyrexian: u32 = m.phyrexian.iter().sum();
        if phyrexian > 0 {
            // 119.8, 118.3: no life can be paid at all where it can't (all with mana).
            let life = if self.cant_pay_life(p, spell_or_ability) { 0 } else { self.state.player(p).life };
            if life < 2 {
                for k in 0..5 {
                    m.colored[k] += m.phyrexian[k];
                }
            } else if life < 2 * i64::from(phyrexian) {
                unknown = true;
            }
            m.phyrexian = [0; 5];
        }
        if m.mana_value() == 0 {
            return if unknown { Afford::Unknown } else { Afford::Payable };
        }
        // Supply: pool units, then sources (a source reserved by another component, e.g. a
        // creature that might be sacrificed, makes the answer Unknown).
        // 106.3: "spend only mana produced by …" on what's being paid for.
        let only_from = self.spend_only_from(ctx.this);
        let pool = self.state.player(p).pool();
        // 609.4b: each unit of mana may pay more symbols than its color's.
        let wild = self.wild_mana(p, Some(ctx.this));
        // 107.4h: with {S} to pay, bit 6 of a unit says a snow source made it (kept by `widen`: 609.4b
        // is about colors, not sources).
        let snow = m.snow > 0;
        let widen = |mask: u8| {
            (mask & 0x40)
                | match wild {
                    0 => mask & 0x3f,
                    1 => mask & 0x3f | 0x1f,
                    _ => 0x3f,
                }
        };
        let snowy = |s: Option<&crate::state::ManaSource>| {
            snow && s.is_some_and(|s| s.supertypes.contains(&tcg_ir::Supertype::Snow))
        };
        let unit_mask =
            |u: &crate::state::ManaUnit| widen(1u8 << u.color | if snowy(u.source.as_ref()) { 0x40 } else { 0 });
        let mut units: Vec<u8> = Vec::new();
        match &only_from {
            None if !snow => {
                for (c, n) in pool.iter().enumerate() {
                    units.extend(core::iter::repeat_n(widen(1u8 << c), *n as usize));
                }
            }
            from => {
                for u in self.state.player(p).mana.iter().filter(|u| u.only.is_none()) {
                    if from.as_ref().is_none_or(|from| unit_from(u, from)) {
                        units.push(unit_mask(u));
                    }
                }
            }
        }
        // 106.6: restricted mana counts when it may pay for this (the spell, or the ability's
        // source: `ctx.this`).
        for u in &self.state.player(p).mana {
            if let Some(r) = &u.only
                && only_from.as_ref().is_none_or(|from| unit_from(u, from))
                && self.matches(Ctx { this: r.this, you: r.you, it: None }, &[], ctx.this, &r.only)
            {
                units.push(unit_mask(u));
            }
        }
        // 106.6: mana (or a source of it) that can't pay for this, but could for a filter's cost: its
        // restriction admits one of the filters (mana for creature spells pays no land's {1}).
        let filters = core::cell::OnceCell::new();
        let filters = || filters.get_or_init(|| self.filter_sources(p)).as_slice();
        let mut elsewhere = self
            .state
            .player(p)
            .mana
            .iter()
            .any(|u| u.only.as_ref().is_some_and(|r| self.may_pay_a_filter(filters(), r.this, r.you, &r.only)));
        // A source's {T} abilities share one tap: they're one supply (the union of their
        // colors). An ability that also costs mana (a filter, "{1}, {T}: Add one mana of any
        // color") is an alternative use of the tap whose mana cost joins the demand.
        // Per source: (free colors, free units, filters: (colors, units, its mana cost)).
        let mut tapped: Vec<Tapped> = Vec::new();
        let mut over = false;
        let pool_units = units.clone();
        for (o, a) in self.mana_abilities(p) {
            let (mask, n) = self.produces(o, a);
            // Mana added only inside an `if` (Thriving Heath: the branch of its chosen color, "{W} or
            // red"): `produces` reads none of it, and the source was unknown, so offered (the auto-pay
            // audit's Gaea's Embrace). The bound reads the branch taken now: exact when it is one unit
            // or one color.
            let (mask, n) = match self.mana_bound(o, a) {
                (m, Some(k))
                    if n == 0
                        && k > 0
                        && !self.only_adds_mana(a)
                        && self.adds_only_mana_nested(a)
                        && (k == 1 || (m & 0x3f).count_ones() == 1) =>
                {
                    (m, k)
                }
                _ => (mask, n),
            };
            // 107.4h: what a snow source makes may pay {S} (its mana carries what it is now, 106.3).
            let mask = if snowy(self.mana_source(o).as_ref()) { mask | 0x40 } else { mask };
            // 903.4f: an identity mana ability without a commander makes nothing (known exactly).
            if n == 0 && self.identity_only(o, a) {
                continue;
            }
            if let Some(only) = self.restricted_producer(o, a)
                && !self.matches(Ctx { this: o, you: p, it: None }, &[], ctx.this, &only)
            {
                // (Its mana may still pay for a filter.)
                elsewhere |= self.may_pay_a_filter(filters(), o, p, &only);
                continue;
            }
            // "Add {C} for each charge counter on it", of what its cost sacrifices: not known before
            // it's paid.
            unknown |= self.amount_reads_cost(a);
            // 106.3: the mana this source would make carries what it is now.
            if let Some(from) = &only_from
                && !self.mana_source(o).is_some_and(|s| source_from(&s, from))
            {
                continue;
            }
            if reserved.contains(&o) {
                unknown = true;
                continue;
            }
            // Several units of one color ({C}{C}) are exact; mixed or chosen colors aren't. Taking
            // each unit as any of the colors ({R}{G}) is an upper bound, if the ability makes
            // nothing more than it shows.
            // (None of a fixed kind: no type to choose, 106.5; nothing to add.)
            // (Nor "{R} for each …" with none: Alena, found by XMage.)
            if n == 0 && self.only_adds_mana(a) && !self.amount_reads_cost(a) {
                continue;
            }
            // (Its colors: the snow bit is where the mana came from, not a choice.)
            let mixed = n != 1 && (mask & 0x3f).count_ones() != 1;
            // Fixed mixed mana ({U}{R}) is exact as its units, when it is a tap's only free use.
            let exact = if mixed { self.exact_units(a) } else { None };
            if mixed && exact.is_none() {
                if n > 0 && self.fixed_mana(a) {
                    over = true;
                } else {
                    unknown = true;
                }
            }
            let cost = self.mana_ability_cost(o, a);
            // (Without a tap, the bound as before; a tap's free use and its filters keep their exact units.)
            if exact.is_some() && !cost.parts.contains(&CostPart::Tap) {
                over = true;
            }
            if !cost.parts.contains(&CostPart::Tap) {
                // It can be activated as long as its cost can be paid (605.3a; Urza taps each
                // artifact): how often isn't known, unless it sacrifices itself.
                let once = cost.parts.iter().any(|part| {
                    matches!(part, CostPart::Sacrifice { from, .. }
                        if self.eval(Ctx { this: o, you: p, it: None }, &[], from).objects() == [o])
                });
                if cost.mana.is_some() || !once {
                    unknown = true;
                }
                units.extend(core::iter::repeat_n(widen(mask), n as usize));
                continue;
            }
            let i = tap_slot(&mut tapped, o);
            let t = &mut tapped[i];
            match cost.mana {
                Some(c) => {
                    // Fixed mixed mana ({1}, {T}: Add {G}{W}) as its units: one green and one white
                    // (the auto-pay audit's Skyward Spider: {W/U}{W/U} was offered with only this white).
                    let units = exact.as_ref().map(|ex| ex.iter().map(|&u| widen(u | (mask & 0x40))).collect());
                    t.3.push((widen(mask), n, c, true, units));
                    // (The filter's own cost isn't what is paid for: an upper bound.)
                    over |= wild > 0;
                }
                None => {
                    // One tap, either ability: the union of colors is exact when both make the
                    // same amount ({W} or {B}: Plains made a Swamp); with different amounts the
                    // union at the larger amount is an upper bound (it may say yes wrongly,
                    // never no).
                    if t.2 != 0 && t.2 != n {
                        over = true;
                    }
                    let fresh = t.1 == 0 && t.2 == 0 && t.4.is_none();
                    // A second free use of the tap: the union stands for both, an upper bound when either
                    // makes mixed mana.
                    if !fresh && (t.4.take().is_some() || mixed) {
                        over = true;
                    }
                    t.1 |= widen(mask);
                    t.2 = t.2.max(n);
                    if fresh {
                        t.4 = exact.map(|ex| ex.iter().map(|&u| widen(u | (mask & 0x40))).collect());
                    }
                }
            }
        }
        // 702.51a Convoke: each untapped creature you control is one more use of its tap: one
        // mana of one of its colors, or generic (colorless if it has none). Summoning sickness
        // doesn't matter (it isn't a {T} ability).
        if self.convoking.get() == Some(ctx.this) {
            for (o, c) in self.creatures() {
                if c.controller != p || self.state.object(o).is_none_or(|x| x.tapped) {
                    continue;
                }
                let mask = if c.colors & 0x1f == 0 { 1 << 5 } else { c.colors & 0x1f };
                match tapped.iter().position(|t| t.0 == o) {
                    // It also has a mana ability: one tap, either use (the union is an upper bound
                    // when the amounts differ).
                    Some(i) => {
                        // (Its exact mana no longer stands alone: the union.)
                        if tapped[i].2 != 1 || tapped[i].4.take().is_some() {
                            over = true;
                        }
                        tapped[i].1 |= mask;
                        tapped[i].2 = tapped[i].2.max(1);
                    }
                    None => tapped.push((o, mask, 1, Vec::new(), None)),
                }
            }
        }
        // 702.126a Improvise: each untapped artifact is one generic mana (counted as colorless, which a
        // {C} symbol would wrongly take: never no).
        if self.improvising.get() == Some(ctx.this) {
            for o in self.untapped_artifacts(p) {
                match tapped.iter().position(|t| t.0 == o) {
                    Some(i) => {
                        if tapped[i].2 != 1 || tapped[i].4.take().is_some() {
                            over = true;
                        }
                        tapped[i].1 |= 1 << 5;
                        tapped[i].2 = tapped[i].2.max(1);
                    }
                    None => tapped.push((o, 1 << 5, 1, Vec::new(), None)),
                }
            }
        }
        unknown |= elsewhere && tapped.iter().any(|t| !t.3.is_empty());
        let any_ok = match Self::pays(&units, &[], &tapped, &m) {
            Some(ok) => ok,
            None => {
                unknown = true;
                false
            }
        };
        // Unknown, but even the upper bound can't pay: with what triggered mana abilities could add
        // too (as often as needed); not when a replacement changes the mana added.
        if let Some(extra) = growth
            && unknown
            && !any_ok
            && self.bound_pays(p, ctx, &m, pool_units, extra, grows, &widen, only_from.as_ref()) == Some(false)
        {
            return Afford::Unpayable;
        }
        match (any_ok, unknown, over) {
            (_, true, _) => Afford::Unknown,
            (true, false, true) => Afford::Unknown,
            (true, false, false) => Afford::Payable,
            // Even the upper bound can't pay.
            (false, false, _) => Afford::Unpayable,
        }
    }

    /// For a cost `afford_env` found Unknown: whether an upper bound on the supply pays it (`None`: too
    /// many combinations to try). The same model as the exact count (one tap per source; filters paid
    /// in order, from mana made before them), each ability making its `mana_bound`, as often as
    /// needed when that isn't known (no {T}, or `grows`: a trigger may untap it), sources another
    /// part of the cost might take included, mana that may pay only for a filter's cost, and `extra`:
    /// the colors triggered mana abilities could add. (Without it, one source of an unusual kind on
    /// the battlefield, an Urza's Mine or a Lotus Field, made every spell "unknown", and unknown is
    /// offered: the computer started spells no source could pay, a {U} spell without an untapped
    /// blue source. Built only here: building it for every cost cost the bench 17%.)
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bound_pays(
        &self,
        p: PlayerId,
        ctx: Ctx,
        m: &tcg_ir::ManaCost,
        mut free: Vec<u8>,
        extra: u8,
        grows: bool,
        widen: &dyn Fn(u8) -> u8,
        only_from: Option<&tcg_ir::Pred>,
    ) -> Option<bool> {
        let plenty = m.mana_value().max(1);
        let mut tapped: Vec<Tapped> = Vec::new();
        // 106.6: restricted mana counts toward a filter's cost only when its restriction admits one.
        let filters = self.filter_sources(p);
        let mut only: Vec<u8> = self
            .state
            .player(p)
            .mana
            .iter()
            .filter(|u| u.only.as_ref().is_some_and(|r| self.may_pay_a_filter(&filters, r.this, r.you, &r.only)))
            .map(|u| 1u8 << u.color)
            .collect();
        for (o, a) in self.mana_abilities(p) {
            let (mask, n) = self.produces(o, a);
            if n == 0 && self.identity_only(o, a) {
                continue;
            }
            let (bmask, bn) = self.mana_bound(o, a);
            let bmask = widen(bmask | mask);
            let cost = self.mana_ability_cost(o, a);
            let taps = cost.parts.contains(&CostPart::Tap);
            let bn = if grows || !taps { plenty } else { bn.map_or(plenty, |b| b.max(n).min(plenty)) };
            if let Some(r) = self.restricted_producer(o, a)
                && !self.matches(Ctx { this: o, you: p, it: None }, &[], ctx.this, &r)
            {
                // Mana that pays neither this nor any filter's cost: none of the supply.
                if !self.may_pay_a_filter(&filters, o, p, &r) {
                    continue;
                }
                // Another use of the source's tap when it taps (Eldrazi Temple's {C}{C} or its {C}).
                if taps && cost.mana.is_none() {
                    let i = tap_slot(&mut tapped, o);
                    tapped[i].3.push((bmask, bn, tcg_ir::ManaCost::default(), false, None));
                } else {
                    only.extend(core::iter::repeat_n(bmask, bn as usize));
                }
                continue;
            }
            if let Some(from) = only_from
                && !self.mana_source(o).is_some_and(|s| source_from(&s, from))
            {
                continue;
            }
            if !taps {
                free.extend(core::iter::repeat_n(bmask, bn as usize));
                continue;
            }
            let i = tap_slot(&mut tapped, o);
            let t = &mut tapped[i];
            match cost.mana {
                Some(c) => t.3.push((bmask, bn, c, true, None)),
                None => {
                    t.1 |= bmask;
                    t.2 = t.2.max(bn);
                }
            }
        }
        // Convoke and improvise: one more unit for each creature or artifact (as in `afford_env`).
        if self.convoking.get() == Some(ctx.this) {
            for (o, c) in self.creatures() {
                if c.controller == p && self.state.object(o).is_some_and(|x| !x.tapped) {
                    free.push(if c.colors & 0x1f == 0 { 1 << 5 } else { c.colors & 0x1f });
                }
            }
        }
        if self.improvising.get() == Some(ctx.this) {
            free.extend(self.untapped_artifacts(p).iter().map(|_| 1u8 << 5));
        }
        if extra != 0 {
            free.extend(core::iter::repeat_n(widen(extra), plenty as usize));
        }
        // 107.4h: an {S} counted as generic mana (the bound's units don't say which sources are snow):
        // still an upper bound, so it never says no wrongly.
        let mut m = *m;
        m.generic += m.snow;
        m.snow = 0;
        Self::pays(&free, &only, &tapped, &m)
    }

    /// `hall`, when some of the supply comes from filters ("{1}, {T}: Add {W}{B}"): a filter's cost is
    /// paid when it is activated, from mana made before it, never its own (605.3a, 601.2g). Some order
    /// of the filters in which each one's cost, and then `m`, is matched to units made earlier (each
    /// symbol a set of colors, each unit too; a bipartite matching). `None`: too many filters to try
    /// every order. (Without the order, Desolate Mire's {W}{B} paid its own {1}: Goblin Piker, {1}{R},
    /// was offered with that and one land, and abandoned every turn.)
    /// `only`: mana that may pay a filter's cost but not `m` (106.6: Eldrazi Temple's {C}{C} pays
    /// Desolate Mire's {1}, not a non-Eldrazi spell).
    pub(super) fn hall_with_filters(
        free: &[u8],
        only: &[u8],
        filters: &[Filter],
        m: &tcg_ir::ManaCost,
    ) -> Option<bool> {
        if filters.len() > 4 {
            return None;
        }
        // The symbols of a cost as sets of colors (bit 5: colorless), `{2/c}` each way by `way`.
        fn symbols(m: &tcg_ir::ManaCost, way: u32) -> Vec<u8> {
            let mut s = Vec::new();
            for c in 0..5 {
                s.extend(core::iter::repeat_n(1u8 << c, (m.colored[c] + m.phyrexian[c]) as usize));
            }
            s.extend(core::iter::repeat_n(1u8 << 5, m.colorless as usize));
            // 107.4h: {S}, mana from a snow source (bit 6).
            s.extend(core::iter::repeat_n(1u8 << 6, m.snow as usize));
            s.extend(core::iter::repeat_n(0x7fu8, m.generic as usize));
            for (k, &(a, b)) in tcg_ir::HYBRID_PAIRS.iter().enumerate() {
                s.extend(core::iter::repeat_n(1u8 << a | 1 << b, usize::from(m.hybrid[k])));
            }
            let mut k = 0;
            for (c, &n) in m.twobrid.iter().enumerate() {
                for _ in 0..n {
                    if way & (1 << k.min(31)) != 0 {
                        s.extend([0x3f, 0x3f]);
                    } else {
                        s.push(1 << c);
                    }
                    k += 1;
                }
            }
            s
        }
        // Kuhn's augmenting paths: demand i (colors, level, for `m`) takes a unit (colors, level, may
        // pay `m`) of a lower level.
        type Unit = (u8, usize, bool);
        fn matches(demand: &[Unit], units: &[Unit]) -> bool {
            fn take(i: usize, d: &[Unit], u: &[Unit], seen: &mut [bool], owner: &mut [usize]) -> bool {
                for j in 0..u.len() {
                    if seen[j] || u[j].0 & d[i].0 == 0 || u[j].1 >= d[i].1 || d[i].2 && !u[j].2 {
                        continue;
                    }
                    seen[j] = true;
                    if owner[j] == usize::MAX || take(owner[j], d, u, seen, owner) {
                        owner[j] = i;
                        return true;
                    }
                }
                false
            }
            if demand.len() > units.len() {
                return false;
            }
            let mut owner = alloc::vec![usize::MAX; units.len()];
            (0..demand.len()).all(|i| take(i, demand, units, &mut alloc::vec![false; units.len()], &mut owner))
        }
        let twobrids = |m: &tcg_ir::ManaCost| m.twobrid.iter().map(|&n| u32::from(n)).sum::<u32>().min(6);
        let mut order: Vec<usize> = (0..filters.len()).collect();
        // Every order (Heap's algorithm would do; 4! at most).
        let mut orders = Vec::new();
        fn permute(k: usize, a: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
            if k == a.len() {
                out.push(a.clone());
                return;
            }
            for i in k..a.len() {
                a.swap(k, i);
                permute(k + 1, a, out);
                a.swap(k, i);
            }
        }
        permute(0, &mut order, &mut orders);
        let last = filters.len() + 1;
        Some(orders.iter().any(|order| {
            // Level 0: the free units; filter number `n` in this order makes level n + 1 and pays at
            // level n + 1 (from levels up to n); `m` pays at the last level, from everything.
            let mut units: Vec<Unit> = free.iter().map(|&u| (u, 0, true)).collect();
            units.extend(only.iter().map(|&u| (u, 0, false)));
            for (n, &f) in order.iter().enumerate() {
                match &filters[f].4 {
                    Some(exact) => units.extend(exact.iter().map(|&u| (u, n + 1, filters[f].3))),
                    None => {
                        units.extend(core::iter::repeat_n((filters[f].0, n + 1, filters[f].3), filters[f].1 as usize))
                    }
                }
            }
            (0..1u32 << twobrids(m)).any(|way| {
                let mut demand: Vec<Unit> = symbols(m, way).into_iter().map(|s| (s, last, true)).collect();
                for (n, &f) in order.iter().enumerate() {
                    demand.extend(symbols(&filters[f].2, 0).into_iter().map(|s| (s, n + 1, false)));
                }
                matches(&demand, &units)
            })
        }))
    }

    /// Whether the pool and these sources pay `m` (`Tapped`: each source tapped once, for its free
    /// mana or one of its filters; every combination tried, few sources have a filter). `only`: mana
    /// that may pay only a filter's cost. `None`: too many combinations or filters to try them all.
    pub(super) fn pays(free: &[u8], only: &[u8], tapped: &[Tapped], m: &tcg_ir::ManaCost) -> Option<bool> {
        let combos = tapped.iter().try_fold(1u32, |n, t| n.checked_mul(t.3.len() as u32 + 1)).filter(|&n| n <= 64)?;
        let mut unsure = false;
        for combo in 0..combos {
            let mut units = free.to_vec();
            let mut used = Vec::new();
            let mut rest = combo;
            for t in tapped {
                let ways = t.3.len() as u32 + 1;
                let k = rest % ways;
                rest /= ways;
                match k.checked_sub(1).and_then(|k| t.3.get(k as usize)) {
                    Some(f) => used.push(f.clone()),
                    None => match &t.4 {
                        Some(exact) => units.extend(exact.iter().copied()),
                        None => units.extend(core::iter::repeat_n(t.1, t.2 as usize)),
                    },
                }
            }
            let ok = if used.is_empty() {
                Some(Self::hall(&units, m))
            } else {
                Self::hall_with_filters(&units, only, &used, m)
            };
            match ok {
                Some(true) => return Some(true),
                Some(false) => {}
                None => unsure = true,
            }
        }
        if unsure { None } else { Some(false) }
    }

    /// Whether these mana units (each a set of colors) can pay `m`: enough units, and Hall's
    /// condition over subsets of the five colors.
    /// 107.4e: a hybrid symbol is a demand for either of its colors (in a subset when both
    /// are); each {2/c} is tried both ways (one mana of its color, or two generic).
    pub(in crate::cast) fn hall(units: &[u8], m: &tcg_ir::ManaCost) -> bool {
        let twobrid: Vec<usize> = (0..5).flat_map(|c| core::iter::repeat_n(c, usize::from(m.twobrid[c]))).collect();
        let ways = 1u32 << twobrid.len().min(8);
        (0..ways).any(|way| {
            let mut colored = m.colored;
            let mut total = m.mana_value() - 2 * twobrid.len() as u32;
            for (k, &c) in twobrid.iter().enumerate() {
                if way & (1 << k) != 0 {
                    total += 2;
                } else {
                    colored[c] += 1;
                    total += 1;
                }
            }
            // 107.4c: {C} is a demand for colorless mana (bit 5), like a sixth color; 107.4h: {S} for
            // mana from a snow source (bit 6), which a unit has besides its color.
            (units.len() as u32) >= total
                && (1u8..128).all(|subset| {
                    let mut demand: u32 = (0..5).filter(|c| subset & (1 << c) != 0).map(|c| colored[c]).sum();
                    if subset & (1 << 5) != 0 {
                        demand += m.colorless;
                    }
                    if subset & (1 << 6) != 0 {
                        demand += m.snow;
                    }
                    for (k, &(a, b)) in tcg_ir::HYBRID_PAIRS.iter().enumerate() {
                        if subset & (1 << a) != 0 && subset & (1 << b) != 0 {
                            demand += u32::from(m.hybrid[k]);
                        }
                    }
                    demand <= units.iter().filter(|&&u| u & subset != 0).count() as u32
                })
        })
    }
}

/// 601.2b: the costs a cost whose part `i` is `OneOf` can be.
pub(crate) fn one_of_ways(cost: &Cost, i: usize) -> Vec<Cost> {
    let CostPart::OneOf(ways) = &cost.parts[i] else { return Vec::new() };
    ways.iter()
        .map(|w| {
            let mut c = cost.clone();
            c.parts.remove(i);
            if let Some(m) = &w.mana {
                let mut total = c.mana.unwrap_or_default();
                total.add(m);
                c.mana = Some(total);
            }
            c.parts.extend(w.parts.iter().cloned());
            c
        })
        .collect()
}
impl Game {
    /// 118.3: how many counters there are to remove from among these permanents (from one, the most).
    pub(crate) fn removable_counters(&self, ctx: Ctx, env: &[Value], from: &tcg_ir::Expr, one: bool) -> u32 {
        let on = self
            .eval(ctx, env, from)
            .objects()
            .into_iter()
            .filter_map(|o| self.state.object(o).filter(|x| x.zone == Zone::Battlefield))
            .map(|o| o.counters.iter().map(|c| c.1).sum::<u32>());
        if one { on.max().unwrap_or(0) } else { on.sum() }
    }

    /// The colors `(color-mana ARG…)` could add (W U B R G C as bits 0..5).
    pub(super) fn colors_mask(&self, ctx: Ctx, args: &[tcg_ir::Expr]) -> u8 {
        args.iter().fold(0u8, |m, a| match self.eval(ctx, &[], a) {
            crate::value::Value::Int(i) if (0..6).contains(&i) => m | 1 << i,
            crate::value::Value::Mana(c) => {
                let colored = (0..5).filter(|&k| c.colored[k] > 0).fold(0u8, |x, k| x | 1 << k);
                m | colored | if colored == 0 && (c.generic > 0 || c.colorless > 0) { 1 << 5 } else { 0 }
            }
            _ => m,
        })
    }

    /// The colors `(one-of-colors OBJECTS)` could add: the colors those objects have, as they last
    /// existed when gone (W U B R G as bits 0..4; none for colorless objects).
    pub(crate) fn colors_of_mask(&self, ctx: Ctx, env: &[crate::value::Value], of: &tcg_ir::Expr) -> u8 {
        self.eval(ctx, env, of).objects().into_iter().fold(0u8, |m, x| {
            let colors = self.chars(x).map(|c| c.colors).or_else(|| self.state.lki(x).map(|l| l.chars.colors));
            m | (colors.unwrap_or(0) & 0x1f)
        })
    }
}

/// A source tapped for mana in `afford` (its {T} abilities share one tap): the source, the colors and
/// units of its free mana, its filters (colors, units, the filter's own mana cost), and the exact
/// units of its free mana when one ability alone makes it and it is fixed (`exact_units`), which then
/// stand for the colors-and-count bound.
pub(super) type Tapped = (ObjectId, u8, u32, Vec<Filter>, Option<Vec<u8>>);
/// Another use of a source's tap: a filter (colors, units, its own mana cost, paid first), or mana that
/// may pay only a filter's cost (no cost; `false`: not for what is being paid, 106.6); then its exact
/// units when it makes fixed mana (`{1}, {T}: Add {G}{W}`: one green and one white, not two of either).
pub(super) type Filter = (u8, u32, tcg_ir::ManaCost, bool, Option<Vec<u8>>);
/// The index of `o`'s entry in `tapped`, added when missing.
pub(super) fn tap_slot(tapped: &mut Vec<Tapped>, o: ObjectId) -> usize {
    match tapped.iter().position(|x| x.0 == o) {
        Some(i) => i,
        None => {
            tapped.push((o, 0, 0, Vec::new(), None));
            tapped.len() - 1
        }
    }
}
