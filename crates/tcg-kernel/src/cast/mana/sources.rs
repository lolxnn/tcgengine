//! What mana can be made (106, 605): mana abilities and their sources, what each can produce, and
//! the bounds used to judge an ability's output without running it.

use super::*;

impl Game {
    /// Whether any card in the game has a rule about where mana came from (cheap: a flag per
    /// card). Only then can the source of a unit of mana matter.
    pub(crate) fn sources_matter(&self) -> bool {
        self.state.all_objects().any(|o| self.db.has_spend_rule(o.card))
    }

    /// 106.3: "spend only mana produced by …" on the spell or ability being paid for.
    pub(crate) fn spend_only_from(&self, subject: ObjectId) -> Option<tcg_ir::Pred> {
        if !self.sources_matter() {
            return None;
        }
        self.legal_mods(Subject::Object(subject)).into_iter().find_map(|(m, _)| match m {
            Mod::SpendOnlyFrom(p) => Some(p),
            _ => None,
        })
    }

    /// Whether some rule or ability changes how much mana is produced (arch: engine.mana.afford: Unknown): a
    /// replacement of adding mana, or a trigger on tapping or adding mana whose effect can add mana or
    /// untap something (Overgrowth, Dionus's Elves). Not one that does neither: City of Brass's "deals 1
    /// damage to you" made every source usable again and again in the bound, on either side of the
    /// table, and every spell was offered (156 offers in the auto-pay audit no payment covered).
    pub(in crate::cast) fn mana_can_grow(&self) -> bool {
        let replaced = self.with_projection(|p| {
            p.events.iter().any(|r| matches!(&r.rule, tcg_ir::Rule::Replace { pattern, .. } if pattern.kind == tcg_ir::EventKind::AddMana))
        });
        replaced
            || self.state.battlefield().iter().any(|&id| {
                // (Each ability's answer is fixed with the card database: `trigger_grows_mana`.)
                self.card_abilities(id).iter().any(|&(card, i)| self.db.trigger_grows_mana(card, i))
            })
    }

    /// An upper bound on the mana `p` could have now: the pool plus one activation of each mana
    /// ability they can activate, counting what its `add-mana` statements add (106.4, 605).
    pub(crate) fn mana_potential(&self, p: PlayerId) -> u32 {
        fn added(g: &Game, ctx: crate::interp::Ctx, stmts: &[Stmt]) -> u32 {
            stmts
                .iter()
                .map(|s| match s {
                    Stmt::Verb(Verb::AddMana { mana, times, .. }) => {
                        let each = match mana {
                            tcg_ir::ManaSpec::Exactly(m) => m.generic + m.colored.iter().sum::<u32>(),
                            _ => 1,
                        };
                        let n = times.as_ref().map_or(1, |t| g.eval(ctx, &[], t).int().max(0) as u32);
                        each * n
                    }
                    Stmt::As { stmt, .. } => added(g, ctx, core::slice::from_ref(stmt)),
                    Stmt::May { body, .. } | Stmt::Together(body) => added(g, ctx, body),
                    // Once for each of them ("add three mana in any combination of colors").
                    Stmt::ForEach { over, body, .. } => {
                        let n = match g.eval(ctx, &[], over) {
                            Value::Int(n) => n.clamp(0, 1000) as u32,
                            Value::Players(v) => v.len() as u32,
                            Value::Objects(v) => v.len() as u32,
                            _ => 1,
                        };
                        added(g, ctx, body).saturating_mul(n)
                    }
                    Stmt::If { then, otherwise, .. } => added(g, ctx, then).max(added(g, ctx, otherwise)),
                    _ => 0,
                })
                .sum()
        }
        let pool = self.state.player(p).mana.len() as u32;
        let abilities: u32 = self
            .mana_abilities(p)
            .into_iter()
            .map(|(o, a)| match a {
                ManaAbility::Intrinsic(_) => 1,
                ManaAbility::Printed { card, ability } => {
                    match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
                        Some(Ability::Activated { program, .. }) => {
                            added(self, crate::interp::Ctx { this: o, you: p, it: None }, &program.body)
                        }
                        _ => 1,
                    }
                }
            })
            .sum();
        pool + abilities
    }

    /// 605: mana abilities `p` can activate now (sources untapped; creatures not summoning sick,
    /// 302.6).
    /// A bound on the mana `p` can produce without paying mana: the pool, and one for each other
    /// untapped permanent with a basic land type or a free {T} mana ability (not `except`).
    pub(super) fn mana_on_hand(&self, p: PlayerId, except: ObjectId) -> u32 {
        // 106.6: mana with a spending restriction counts only if it could pay for an ability of
        // `except` (Myr Reservoir's {C}{C} doesn't pay Mossfire Valley's {1}: found by the session
        // test, an unpayable mana ability offered and cancelled forever).
        let pool = self
            .state
            .player(p)
            .mana
            .iter()
            .filter(|u| match &u.only {
                None => true,
                Some(r) => self.matches(Ctx { this: r.this, you: r.you, it: None }, &[], except, &r.only),
            })
            .count() as u32;
        let sources = self
            .state
            .battlefield()
            .iter()
            .copied()
            .filter(|&q| q != except)
            .filter(|&q| self.state.object(q).is_some_and(|x| !x.tapped))
            .filter(|&q| {
                let Some(c) = self.chars(q) else { return false };
                if c.controller != p {
                    return false;
                }
                // 302.6: a summoning-sick creature can't pay {T}.
                if c.is(CardType::Creature) && self.state.summoning_sick(q, p) && !c.has("haste") {
                    return false;
                }
                let basic = c.intrinsic_mana() != 0;
                // 106.6: a source whose mana can be spent only on something else doesn't count.
                let spendable = |program: &tcg_ir::Program| {
                    program.body.iter().any(|st| match st {
                        tcg_ir::Stmt::Verb(tcg_ir::Verb::AddMana { only, .. }) => only
                            .as_ref()
                            .is_none_or(|r| self.matches(Ctx { this: q, you: p, it: None }, &[], except, r)),
                        _ => true,
                    })
                };
                basic
                    || self.card_abilities(q).into_iter().any(|(card, i)| {
                        matches!(self.db.def(card).abilities[i as usize].unhidden(),
                            Ability::Activated { cost, program, .. } if is_mana_ability(program)
                                && cost.mana.is_none()
                                && cost.parts.iter().all(|x| matches!(x, CostPart::Tap))
                                && spendable(program))
                    })
            })
            .count() as u32;
        pool + sources
    }

    /// An upper bound on the colors of mana (colorless is bit 5) `p` could have without `except`: the pool,
    /// what each other source's abilities add, those that cost mana only if their symbols can be paid with
    /// colors already found.
    pub(super) fn colors_on_hand(&self, p: PlayerId, except: ObjectId) -> u8 {
        let mut mask = self.state.player(p).mana.iter().fold(0u8, |m, u| m | 1 << u.color);
        let mut sources: Vec<(Option<tcg_ir::ManaCost>, u8)> = Vec::new();
        for &q in self.state.battlefield() {
            let Some(c) = self.chars(q) else { continue };
            if q == except || c.controller != p {
                continue;
            }
            let sick = c.is(CardType::Creature) && self.state.summoning_sick(q, p) && !c.has("haste");
            let can_tap = !sick && self.state.object(q).is_some_and(|x| !x.tapped);
            if can_tap {
                mask |= c.intrinsic_mana();
            }
            for (card, i) in self.card_abilities(q) {
                if let Ability::Activated { cost, program, .. } = self.db.def(card).abilities[i as usize].unhidden()
                    && is_mana_ability(program)
                    && (can_tap || !cost.parts.contains(&CostPart::Tap))
                {
                    // (Mana added under a condition isn't read by `produces`: any color.)
                    let made = match self.produces(q, ManaAbility::Printed { card, ability: i }).0 {
                        0 => 0x3f,
                        m => m,
                    };
                    let act = crate::chars::Activation { card, ability: Some(i), object: None };
                    sources.push((cost.mana.and_then(|_| self.ability_cost(q, Some(act), cost).mana), made));
                }
            }
        }
        loop {
            let before = mask;
            for (cost, made) in &sources {
                if cost.is_none_or(|m| Self::symbols_in(&m, mask)) {
                    mask |= made;
                }
            }
            if mask == before {
                return mask;
            }
        }
    }

    /// Whether each colored and hybrid symbol of a cost has a color among `mask` (107.4e).
    pub(super) fn symbols_in(m: &tcg_ir::ManaCost, mask: u8) -> bool {
        (0..5).all(|c| m.colored[c] == 0 || mask & (1 << c) != 0)
            // (107.4h: {S}, any type from a snow source: an upper bound, as generic.)
            && (m.generic + m.snow == 0 || mask != 0)
            && tcg_ir::HYBRID_PAIRS
                .iter()
                .enumerate()
                .all(|(k, &(a, b))| m.hybrid[k] == 0 || mask & (1 << a | 1 << b) != 0)
    }

    pub(crate) fn mana_abilities(&self, p: PlayerId) -> Vec<(ObjectId, ManaAbility)> {
        let st = &self.state;
        let mut out = Vec::new();
        for &o in st.battlefield() {
            let Some(c) = self.chars(o) else { continue };
            let obj = st.object(o).expect("permanent");
            if c.controller != p {
                continue;
            }
            // 302.6, 702.10c: a {T} cost needs an untapped permanent that isn't summoning sick.
            let sick = c.is(CardType::Creature) && st.summoning_sick(o, c.controller) && !c.has("haste");
            let can_tap = !obj.tapped && !sick;
            // 305.6, 602.5: a basic land type's mana ability is an activated ability like any
            // other (audit S4: it was offered before the "can't activate" check).
            if self.activation_forbidden(p, o, true) {
                continue;
            }
            if can_tap {
                // A land's own basic land types, or one lent by `abilities-of` (305.6).
                let basic = c.intrinsic_mana();
                for i in (0..5).filter(|i| basic & (1 << i) != 0) {
                    out.push((o, ManaAbility::Intrinsic(i)));
                }
            }
            if self.activation_forbidden(p, o, true) {
                continue;
            }
            for (card, i) in self.card_abilities(o) {
                // (A granted ability is one of the granting card's hidden ones.)
                if let Ability::Activated { cost, program, opts } =
                    self.db.def(card).abilities[i as usize].unhidden()
                    && is_mana_ability(program)
                    && !opts.loyalty
                    && (can_tap || !cost.parts.contains(&CostPart::Tap))
                    // 602.5b: "activate only during your turn", "only once each turn".
                    && !(opts.your_turn && p != st.active())
                    && !(opts.once_each_turn && st.activated_this_turn(o, i))
                    // 605.3a: its other costs must be payable (no mana: no recursion). A mana cost is
                    // bounded without recursion: the pool and the other untapped sources that cost no
                    // mana must cover its amount (Mossfire Valley's {1} with nothing to pay it:
                    // census r2, the simulator's session test).
                    && cost
                        .mana
                        .and_then(|_| {
                            self.ability_cost(o, Some(crate::chars::Activation { card, ability: Some(i), object: None }), cost).mana
                        })
                        .is_none_or(|m| {
                        let need = m.generic + m.colored.iter().sum::<u32>();
                        (need == 0 || self.mana_on_hand(p, o) >= need)
                            // 107.4e: a filter land's hybrid symbol takes mana of its colors (two
                            // filter lands and no such mana were offered and cancelled forever).
                            && (m.hybrid.iter().all(|&n| n == 0)
                                || self.wild_mana(p, Some(o)) > 0
                                || Self::symbols_in(&m, self.colors_on_hand(p, o)))
                    })
                    && (cost.mana.is_some()
                        || cost.parts.iter().all(|x| matches!(x, CostPart::Tap))
                        || self.afford(p, crate::interp::Ctx { this: o, you: p, it: None }, &Cost { mana: None, parts: cost.parts.clone() }, Some(o), true) != Afford::Unpayable)
                    // 602.1b (Mox Opal)
                    && opts.cond.as_ref().is_none_or(|c| {
                        self.eval(crate::interp::Ctx { this: o, you: p, it: None }, &[], c).truthy()
                    })
                {
                    out.push((o, ManaAbility::Printed { card, ability: i }));
                }
            }
        }
        out
    }

    /// A mana ability's cost (an intrinsic one is {T}, 305.6).
    pub(in crate::cast) fn mana_ability_cost(&self, source: ObjectId, a: ManaAbility) -> Cost {
        match a {
            ManaAbility::Intrinsic(_) => Cost { mana: None, parts: alloc::vec![CostPart::Tap] },
            ManaAbility::Printed { card, ability } => {
                match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
                    Some(Ability::Activated { cost, .. }) => self.ability_cost(
                        source,
                        Some(crate::chars::Activation { card, ability: Some(ability), object: None }),
                        cost,
                    ),
                    _ => Cost::default(),
                }
            }
        }
    }

    /// 106.6: the spending restriction of a mana ability's mana, if any.
    pub(in crate::cast) fn restricted_producer(&self, source: ObjectId, a: ManaAbility) -> Option<tcg_ir::Pred> {
        let _ = source;
        let ManaAbility::Printed { card, ability } = a else { return None };
        match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
            Some(Ability::Activated { program, .. }) => {
                // ("Two mana in any combination of colors" is in a loop: Gwenna, Eyes of Gaea.)
                let body = match program.body.as_slice() {
                    [Stmt::ForEach { body, .. }] => body,
                    body => body,
                };
                body.iter().find_map(|s| match s {
                    Stmt::Verb(Verb::AddMana { only: Some(p), .. }) => Some(p.clone()),
                    _ => None,
                })
            }
            _ => None,
        }
    }

    /// 106.6, 605.3a: the sources of `p`'s mana abilities whose own cost asks for mana (filters): what
    /// a filter's cost is paid for is that source (the payment's subject, `step_mana_ability`).
    pub(in crate::cast) fn filter_sources(&self, p: PlayerId) -> Vec<ObjectId> {
        let mut out: Vec<ObjectId> = self
            .mana_abilities(p)
            .into_iter()
            .filter(|&(o, a)| self.mana_ability_cost(o, a).mana.is_some_and(|m| m.mana_value() > 0))
            .map(|(o, _)| o)
            .collect();
        out.dedup();
        out
    }

    /// 106.6: whether mana with this spending restriction (read from `this` and `you`, its source and
    /// controller) may pay the cost of one of these filters.
    pub(in crate::cast) fn may_pay_a_filter(
        &self,
        filters: &[ObjectId],
        this: ObjectId,
        you: PlayerId,
        only: &tcg_ir::Pred,
    ) -> bool {
        filters.iter().any(|&f| self.matches(Ctx { this, you, it: None }, &[], f, only))
    }

    /// 106.7: the types of mana these permanents could produce, W U B R G C as bits (`colors`: without
    /// colorless): what their abilities would add if they resolved now, whatever they cost.
    pub(crate) fn could_produce(&self, of: &[ObjectId], colors: bool) -> u8 {
        // Permanents whose mana is of a type that others could produce ask about each other: the types
        // found so far are fed back until nothing is added (a circle of them has no type, 106.7).
        let mut found: BTreeMap<ObjectId, u8> = of.iter().map(|&o| (o, 0)).collect();
        loop {
            let before = found.clone();
            for &o in before.keys() {
                let mask = self.types_of(o, &mut found);
                found.insert(o, mask);
            }
            if found == before {
                break;
            }
        }
        let mask = of.iter().fold(0, |m, o| m | found[o]);
        if colors { mask & 0x1f } else { mask }
    }

    pub(super) fn types_of(&self, o: ObjectId, found: &mut BTreeMap<ObjectId, u8>) -> u8 {
        // 608.2h: a permanent that left the battlefield (sacrificed to pay for the ability asking) is
        // judged as it last existed there.
        let on_battlefield = self.state.object(o).is_some_and(|x| x.zone == crate::state::Zone::Battlefield);
        let c = match self.state.lki(o) {
            Some(l) if !on_battlefield => l.chars.clone(),
            _ => match self.chars(o) {
                Some(c) => c,
                None => return 0,
            },
        };
        let ctx = Ctx { this: o, you: c.controller, it: None };
        let mut mask = c.intrinsic_mana();
        let abilities = c.abilities.iter().filter_map(|a| match &a.def {
            crate::chars::AbilityRef::Card { card, index } => Some((*card, *index)),
            crate::chars::AbilityRef::Keyword(_) => None,
        });
        for (card, i) in abilities {
            if let Ability::Activated { program, .. } = self.db.def(card).abilities[i as usize].unhidden() {
                mask |= self.types_added(ctx, &program.body, found);
            }
        }
        mask
    }

    pub(super) fn types_added(&self, ctx: Ctx, body: &[Stmt], found: &mut BTreeMap<ObjectId, u8>) -> u8 {
        body.iter().fold(0, |m, s| {
            m | match s {
                Stmt::Verb(Verb::AddMana { mana, times, .. }) => {
                    // "For each …" with none adds nothing. (An amount that reads what a cost took isn't
                    // known: costs aren't considered.)
                    let none =
                        times.as_ref().is_some_and(|t| !tcg_ir::reads_binding(t) && self.eval(ctx, &[], t).int() <= 0);
                    match mana {
                        _ if none => 0,
                        ManaSpec::OneOf(cs) => cs.iter().fold(0, |m, c| m | 1 << c),
                        ManaSpec::Identity(who) => self.commander_identity(&self.eval(ctx, &[], who).players()),
                        ManaSpec::TappedFor(_) => 0,
                        ManaSpec::Colors(args) => self.colors_mask(ctx, args),
                        ManaSpec::ColorsOf(of) => self.colors_of_mask(ctx, &[], of),
                        ManaSpec::CouldProduce { of, colors } => {
                            let of = self.eval(ctx, &[], of).objects();
                            let mask = of.iter().fold(0, |m, &x| m | *found.entry(x).or_insert(0));
                            if *colors { mask & 0x1f } else { mask }
                        }
                        ManaSpec::Exactly(m) => {
                            let colored = (0..5).filter(|&c| m.colored[c] > 0).fold(0, |x, c| x | 1 << c);
                            colored | if m.generic > 0 { 1 << 5 } else { 0 }
                        }
                    }
                }
                Stmt::As { stmt, .. } => self.types_added(ctx, core::slice::from_ref(stmt), found),
                Stmt::May { body, .. } | Stmt::Together(body) | Stmt::ForEach { body, .. } => {
                    self.types_added(ctx, body, found)
                }
                // (A condition on a binding isn't known: either way.)
                Stmt::If { cond, then, otherwise } => {
                    let unknown = tcg_ir::reads_binding(cond);
                    let holds = !unknown && self.eval(ctx, &[], cond).truthy();
                    let a = if unknown || holds { self.types_added(ctx, then, found) } else { 0 };
                    let b = if unknown || !holds { self.types_added(ctx, otherwise, found) } else { 0 };
                    a | b
                }
                _ => 0,
            }
        })
    }

    /// Whether a mana ability's only mana is of its commanders' identity (ManaSpec::Identity).
    pub(super) fn identity_only(&self, _source: ObjectId, a: ManaAbility) -> bool {
        let ManaAbility::Printed { card, ability } = a else { return false };
        let Some(Ability::Activated { program, .. }) =
            self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden)
        else {
            return false;
        };
        let specs: Vec<&ManaSpec> = program
            .body
            .iter()
            .filter_map(|s| match s {
                Stmt::Verb(Verb::AddMana { mana, .. }) => Some(mana),
                _ => None,
            })
            .collect();
        !specs.is_empty() && specs.iter().all(|m| matches!(m, ManaSpec::Identity(_)))
    }

    /// Whether the amount a mana ability makes reads a binding (what its cost sacrifices).
    pub(super) fn amount_reads_cost(&self, a: ManaAbility) -> bool {
        let ManaAbility::Printed { card, ability } = a else { return false };
        match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
            Some(Ability::Activated { program, .. }) => program.body.iter().any(|s| {
                matches!(s, Stmt::Verb(Verb::AddMana { times: Some(t), .. })
                    if tcg_ir::reads_binding(t))
            }),
            _ => false,
        }
    }

    /// Whether a mana ability's statements all add mana: `produces` then reads all it makes.
    pub(super) fn only_adds_mana(&self, a: ManaAbility) -> bool {
        let ManaAbility::Printed { card, ability } = a else { return true };
        match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
            Some(Ability::Activated { program, .. }) => {
                program.body.iter().all(|s| matches!(s, Stmt::Verb(Verb::AddMana { .. })))
            }
            _ => false,
        }
    }

    /// Whether a mana ability's statements only add mana, in `if`, `for each`, `may` too (the free
    /// `only_adds_mana`): `mana_bound` then reads its conditions as they are now.
    pub(super) fn adds_only_mana_nested(&self, a: ManaAbility) -> bool {
        let ManaAbility::Printed { card, ability } = a else { return true };
        match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
            Some(Ability::Activated { program, .. }) => only_adds_mana(&program.body),
            _ => false,
        }
    }

    /// Whether a mana ability does nothing but add fixed amounts of mana: `produces` is then no
    /// less than what it makes.
    pub(super) fn fixed_mana(&self, a: ManaAbility) -> bool {
        let ManaAbility::Printed { card, ability } = a else { return true };
        match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
            Some(Ability::Activated { program, .. }) => {
                program.body.iter().all(|s| matches!(s, Stmt::Verb(Verb::AddMana { times: None, .. })))
            }
            _ => false,
        }
    }

    /// An upper bound on one activation of a mana ability, for a cost `afford` can't settle exactly
    /// (arch: engine.mana.afford): every color any of its `add-mana` statements could add, wherever they are (in an
    /// `if`, a `for each`, a `may`), and the most units it could add (`None`: not known before it
    /// is activated, as "{C} for each charge counter on the sacrificed artifact"). A color or amount
    /// that reads a binding (a color chosen while it resolves) is any color, any amount; a statement
    /// of another kind holding an `add-mana` too.
    pub(in crate::cast) fn mana_bound(&self, source: ObjectId, a: ManaAbility) -> (u8, Option<u32>) {
        let you = self.chars(source).map_or(PlayerId(0), |c| c.controller);
        match a {
            ManaAbility::Intrinsic(c) => (1 << c, Some(1)),
            ManaAbility::Printed { card, ability } => {
                match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
                    Some(Ability::Activated { program, .. }) => {
                        mana_bound_of(self, Ctx { this: source, you, it: None }, &program.body)
                    }
                    _ => ANY_MANA,
                }
            }
        }
    }

    /// `mana_can_grow`, bounded for `afford`: `None` when a replacement changes the mana added (its
    /// amount or its type: Mana Reflection, Contamination); else the colors that triggered abilities on
    /// tapping or adding mana could add (Overgrowth: {G}{G}), every source then counted as usable
    /// again and again (a trigger may untap it: Dionus's Elves).
    pub(super) fn mana_growth(&self) -> Option<u8> {
        let replaced = self.with_projection(|p| {
            p.events.iter().any(|r| matches!(&r.rule, tcg_ir::Rule::Replace { pattern, .. } if pattern.kind == tcg_ir::EventKind::AddMana))
        });
        if replaced {
            return None;
        }
        let mut mask = 0u8;
        for &id in self.state.battlefield() {
            for (card, i) in self.card_abilities(id) {
                if let Ability::Triggered { pattern, program, .. } = self.db.def(card).abilities[i as usize].unhidden()
                    && matches!(pattern.kind, tcg_ir::EventKind::Tap | tcg_ir::EventKind::AddMana)
                {
                    let you = self.chars(id).map_or(PlayerId(0), |c| c.controller);
                    mask |= mana_bound_of(self, Ctx { this: id, you, it: None }, &program.body).0;
                }
            }
        }
        Some(mask)
    }

    /// The units one activation makes, each its own color (W U B R G C as bits), when that is fixed:
    /// a basic land type's, or an ability that only adds fixed mana ({U}{R}: one blue and one red,
    /// where `produces` says two of blue-or-red, which can pay {U}{U}: Izzet Boilerworks offered a
    /// spell no payment covered, the auto-pay audit).
    pub(super) fn exact_units(&self, a: ManaAbility) -> Option<Vec<u8>> {
        let ManaAbility::Printed { card, ability } = a else {
            let ManaAbility::Intrinsic(c) = a else { return None };
            return Some(alloc::vec![1 << c]);
        };
        let Some(Ability::Activated { program, .. }) =
            self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden)
        else {
            return None;
        };
        let mut out = Vec::new();
        for s in &program.body {
            match s {
                Stmt::Verb(Verb::AddMana { mana: ManaSpec::Exactly(m), times: None, only: None, .. }) => {
                    for (c, &n) in m.colored.iter().enumerate() {
                        out.extend(core::iter::repeat_n(1u8 << c, n as usize));
                    }
                    out.extend(core::iter::repeat_n(1u8 << 5, (m.generic + m.colorless) as usize));
                }
                _ => return None,
            }
        }
        Some(out)
    }

    /// The colors one activation of a mana ability can produce, and how many units.
    pub(in crate::cast) fn produces(&self, source: ObjectId, a: ManaAbility) -> (u8, u32) {
        match a {
            ManaAbility::Intrinsic(c) => (1 << c, 1),
            ManaAbility::Printed { card, ability: i } => {
                let Ability::Activated { program, .. } = self.db.def(card).abilities[i as usize].unhidden() else {
                    return (0, 0);
                };
                let mut mask = 0u8;
                let mut units = 0u32;
                for s in &program.body {
                    if let Stmt::Verb(Verb::AddMana { mana, times, .. }) = s {
                        // "Add {G} for each …": that many times.
                        let k = times.as_ref().map_or(1, |t| {
                            let you = self.chars(source).map_or(PlayerId(0), |c| c.controller);
                            self.eval(Ctx { this: source, you, it: None }, &[], t).int().max(0) as u32
                        });
                        match mana {
                            ManaSpec::OneOf(cs) => {
                                cs.iter().for_each(|&c| mask |= 1 << c);
                                units += k;
                            }
                            ManaSpec::CouldProduce { of, colors } => {
                                let you = self.chars(source).map_or(PlayerId(0), |c| c.controller);
                                let of = self.eval(Ctx { this: source, you, it: None }, &[], of).objects();
                                let bits = self.could_produce(&of, *colors);
                                if bits != 0 {
                                    mask |= bits;
                                    units += k;
                                }
                            }
                            // (Only in a triggered mana ability: no activation produces it.)
                            ManaSpec::TappedFor(_) => {}
                            ManaSpec::ColorsOf(of) => {
                                let you = self.chars(source).map_or(PlayerId(0), |c| c.controller);
                                let bits = self.colors_of_mask(Ctx { this: source, you, it: None }, &[], of);
                                if bits != 0 {
                                    mask |= bits;
                                    units += k;
                                }
                            }
                            ManaSpec::Colors(args) => {
                                let you = self.chars(source).map_or(PlayerId(0), |c| c.controller);
                                let bits = self.colors_mask(Ctx { this: source, you, it: None }, args);
                                if bits != 0 {
                                    mask |= bits;
                                    units += k;
                                }
                            }
                            // 903.4f: none without a commander.
                            ManaSpec::Identity(who) => {
                                let you = self.chars(source).map_or(PlayerId(0), |c| c.controller);
                                let players = self.eval(Ctx { this: source, you, it: None }, &[], who).players();
                                let bits = self.commander_identity(&players);
                                if bits != 0 {
                                    mask |= bits;
                                    units += k;
                                }
                            }
                            ManaSpec::Exactly(m) => {
                                for (c, n) in m.colored.iter().enumerate() {
                                    if *n > 0 {
                                        mask |= 1 << c;
                                        units += n * k;
                                    }
                                }
                                if m.generic > 0 {
                                    mask |= 1 << 5;
                                    units += m.generic * k;
                                }
                            }
                        }
                    }
                }
                (mask, units)
            }
        }
    }

    /// 609.4b: what `p` may spend mana as, paying for `subject` (the spell, or the ability's source;
    /// none: another cost): 0 as it is, 1 as though of any color, 2 of any type.
    pub(crate) fn wild_mana(&self, p: PlayerId, subject: Option<ObjectId>) -> u8 {
        let any = self.with_projection(|x| x.legal.iter().any(|l| matches!(l.rule, Mod::SpendManaAs { .. })));
        if !any {
            return 0;
        }
        let of_player = self
            .legal_mods_env(Subject::Player(p))
            .iter()
            .filter_map(|(m, ctx, env)| match m {
                Mod::SpendManaAs { any_type, what }
                    if *what == tcg_ir::Pred::Any || subject.is_some_and(|s| self.matches(*ctx, env, s, what)) =>
                {
                    Some(1 + u8::from(*any_type))
                }
                _ => None,
            })
            .max()
            .unwrap_or(0);
        of_player.max(subject.map_or(0, |s| self.wild_for(p, s)))
    }

    /// 609.4b: the same from effects on the card or permanent itself, for the effects' controller.
    pub(crate) fn wild_for(&self, p: PlayerId, o: ObjectId) -> u8 {
        self.legal_mods_env(Subject::Object(o))
            .iter()
            .filter_map(|(m, ctx, env)| match m {
                Mod::SpendManaAs { any_type, what } if ctx.you == p && self.matches(*ctx, env, o, what) => {
                    Some(1 + u8::from(*any_type))
                }
                _ => None,
            })
            .max()
            .unwrap_or(0)
    }
}

/// Any color, any amount: what `mana_bound_of` says of what it can't read.
pub(super) const ANY_MANA: (u8, Option<u32>) = (0x3f, None);
/// Whether these statements only add mana (in `if`, `for each`, `may`…): nothing they do first changes
/// what an amount, a condition or a color reads. A choice of a value (a color, a type) changes nothing
/// in the game: Nykthos, Shrine to Nyx chooses a color, then adds the devotion to it, which reads as it
/// is now (each color's branch at its own amount; read as any amount, every spell was "unknown" with
/// Nykthos out, and unknown is offered: 85 offers in the auto-pay audit no payment covered).
pub(super) fn only_adds_mana(stmts: &[Stmt]) -> bool {
    stmts.iter().all(|s| match s {
        Stmt::Verb(Verb::AddMana { .. }) => true,
        Stmt::ChooseValue { .. } => true,
        Stmt::If { then, otherwise, .. } => only_adds_mana(then) && only_adds_mana(otherwise),
        Stmt::ForEach { body, .. } | Stmt::May { body, .. } | Stmt::Together(body) => only_adds_mana(body),
        Stmt::As { stmt, .. } => only_adds_mana(core::slice::from_ref(stmt)),
        _ => false,
    })
}
/// `Game::mana_bound` of these statements (a mana ability's, or a triggered mana ability's effect).
/// Amounts, conditions and colors are read as they are now only when the statements do nothing but
/// add mana: Empowered Autogenerator puts a charge counter on itself, then adds a mana for each (none
/// on it now, one by then: read now, the bound said it made nothing, and Lightning Bolt wasn't
/// offered; the XMage ratchet).
pub(super) fn mana_bound_of(g: &Game, ctx: Ctx, stmts: &[Stmt]) -> (u8, Option<u32>) {
    mana_bound_in(g, ctx, stmts, only_adds_mana(stmts))
}
pub(super) fn mana_bound_in(g: &Game, ctx: Ctx, stmts: &[Stmt], now: bool) -> (u8, Option<u32>) {
    let mana_bound_of = |g: &Game, ctx: Ctx, stmts: &[Stmt]| mana_bound_in(g, ctx, stmts, now);
    fn reads_now<T: tcg_ir::Visit + ?Sized>(now: bool, x: &T) -> bool {
        !now || tcg_ir::reads_binding(x)
    }
    let mut mask = 0u8;
    let mut units = Some(0u32);
    let mut add = |(m, n): (u8, Option<u32>)| {
        mask |= m;
        units = units.zip(n).map(|(a, b)| a.saturating_add(b));
    };
    // `(if (= c 0) …) (if (= c 1) …)`, the same chosen value against different constants: at most one
    // branch runs, so the run makes the most of one, not the sum (Nykthos, Shrine to Nyx's five
    // colors: the sum of every devotion offered {4} with a devotion of 3 at most).
    let exclusive = |s: &Stmt| match s {
        Stmt::If { cond: tcg_ir::Expr::Compare(tcg_ir::Cmp::Eq, a, b), otherwise, .. } if otherwise.is_empty() => {
            match (&**a, &**b) {
                (tcg_ir::Expr::Var(v), tcg_ir::Expr::Int(k)) => Some((*v, *k)),
                _ => None,
            }
        }
        _ => None,
    };
    let mut i = 0;
    while i < stmts.len() {
        if let Some((v, k0)) = exclusive(&stmts[i]) {
            let mut seen = alloc::vec![k0];
            let mut j = i + 1;
            while let Some((w, k)) = stmts.get(j).and_then(exclusive) {
                if w != v || seen.contains(&k) {
                    break;
                }
                seen.push(k);
                j += 1;
            }
            if j > i + 1 {
                let (mut m, mut most) = (0u8, Some(0u32));
                for s in &stmts[i..j] {
                    let Stmt::If { then, .. } = s else { continue };
                    let (bm, bn) = mana_bound_of(g, ctx, then);
                    m |= bm;
                    most = most.zip(bn).map(|(a, b)| a.max(b));
                }
                add((m, most));
                i = j;
                continue;
            }
        }
        let s = &stmts[i];
        i += 1;
        match s {
            Stmt::Verb(Verb::AddMana { mana, times, .. }) => {
                let (bits, each) = match mana {
                    ManaSpec::OneOf(cs) => (cs.iter().fold(0u8, |m, &c| m | 1 << c), 1),
                    ManaSpec::Exactly(m) => {
                        let colored = (0..5).filter(|&c| m.colored[c] > 0).fold(0u8, |x, c| x | 1 << c);
                        let colorless = if m.generic + m.colorless > 0 { 1 << 5 } else { 0 };
                        (colored | colorless, m.generic + m.colorless + m.colored.iter().sum::<u32>())
                    }
                    // (Only in a triggered mana ability: no activation produces it.)
                    ManaSpec::TappedFor(_) => (0, 0),
                    spec if reads_now(now, spec) => (0x3f, 1),
                    ManaSpec::CouldProduce { of, colors } => {
                        (g.could_produce(&g.eval(ctx, &[], of).objects(), *colors), 1)
                    }
                    ManaSpec::Colors(args) => (g.colors_mask(ctx, args), 1),
                    ManaSpec::ColorsOf(of) => (g.colors_of_mask(ctx, &[], of), 1),
                    ManaSpec::Identity(who) => (g.commander_identity(&g.eval(ctx, &[], who).players()), 1),
                };
                // No type to make, no mana (106.7: Exotic Orchard against Wastes); a unit of no color
                // still counted toward the total, and paid a generic cost in the bound.
                let each = if bits == 0 { 0 } else { each };
                let times = match times {
                    None => Some(1),
                    Some(t) if reads_now(now, t) => None,
                    Some(t) => Some(g.eval(ctx, &[], t).int().max(0) as u32),
                };
                let n = times.map(|k| k * each);
                // No mana of it at all (a devotion of 0): not a color it makes.
                add((if n == Some(0) { 0 } else { bits }, n));
            }
            // The branch its condition takes now, when it reads no binding (Thriving Moor: its chosen
            // color; the union of every branch made it any color); else either.
            Stmt::If { cond, then, otherwise } if !reads_now(now, cond) => {
                add(mana_bound_of(g, ctx, if g.eval(ctx, &[], cond).truthy() { then } else { otherwise }));
            }
            Stmt::If { then, otherwise, .. } => {
                let (a, b) = (mana_bound_of(g, ctx, then), mana_bound_of(g, ctx, otherwise));
                add((a.0 | b.0, a.1.zip(b.1).map(|(x, y)| x.max(y))));
            }
            Stmt::ForEach { over, body, .. } => {
                let n = if reads_now(now, over) {
                    None
                } else {
                    match g.eval(ctx, &[], over) {
                        Value::Int(n) => Some(n.max(0) as u32),
                        Value::Players(v) => Some(v.len() as u32),
                        Value::Objects(v) => Some(v.len() as u32),
                        _ => None,
                    }
                };
                let (m, k) = mana_bound_of(g, ctx, body);
                add((m, k.zip(n).map(|(k, n)| k.saturating_mul(n))));
            }
            Stmt::As { stmt, .. } => add(mana_bound_of(g, ctx, core::slice::from_ref(stmt))),
            Stmt::May { body, .. } | Stmt::Together(body) => add(mana_bound_of(g, ctx, body)),
            other if tcg_ir::any_verb(other, |v| matches!(v, Verb::AddMana { .. })) => add(ANY_MANA),
            _ => {}
        }
    }
    (mask, units)
}
