//! The mana math (106, 605, 601.2g): which sources a player has, what each makes, and whether a
//! cost can be paid (three-valued: payable, unpayable, unknown), by Hall's condition.

use super::*;
use alloc::collections::BTreeMap;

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

    /// Whether some rule or ability changes how much mana is produced (v0.5 §5.8.3: Unknown).
    pub(super) fn mana_can_grow(&self) -> bool {
        let replaced = self.with_projection(|p| {
            p.events.iter().any(|r| matches!(&r.rule, tcg_ir::Rule::Replace { pattern, .. } if pattern.kind == tcg_ir::EventKind::AddMana))
        });
        replaced
            || self.state.battlefield().iter().any(|&id| {
                self.card_abilities(id).iter().any(|&(card, i)| {
                    matches!(self.db.def(card).abilities[i as usize].unhidden(), Ability::Triggered { pattern, .. }
                        if matches!(pattern.kind, tcg_ir::EventKind::Tap | tcg_ir::EventKind::AddMana))
                })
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
    fn mana_on_hand(&self, p: PlayerId, except: ObjectId) -> u32 {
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
    fn colors_on_hand(&self, p: PlayerId, except: ObjectId) -> u8 {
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
                    sources.push((cost.mana.and_then(|_| self.ability_cost(q, cost).mana), made));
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
    fn symbols_in(m: &tcg_ir::ManaCost, mask: u8) -> bool {
        (0..5).all(|c| m.colored[c] == 0 || mask & (1 << c) != 0)
            && (m.generic == 0 || mask != 0)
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
                    && cost.mana.and_then(|_| self.ability_cost(o, cost).mana).is_none_or(|m| {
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
                        || self.afford(p, crate::interp::Ctx { this: o, you: p, it: None }, &Cost { mana: None, parts: cost.parts.clone() }, Some(o)) != Afford::Unpayable)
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
    pub(super) fn mana_ability_cost(&self, source: ObjectId, a: ManaAbility) -> Cost {
        match a {
            ManaAbility::Intrinsic(_) => Cost { mana: None, parts: alloc::vec![CostPart::Tap] },
            ManaAbility::Printed { card, ability } => {
                match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
                    Some(Ability::Activated { cost, .. }) => self.ability_cost(source, cost),
                    _ => Cost::default(),
                }
            }
        }
    }

    /// 106.6: the spending restriction of a mana ability's mana, if any.
    pub(super) fn restricted_producer(&self, source: ObjectId, a: ManaAbility) -> Option<tcg_ir::Pred> {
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

    fn types_of(&self, o: ObjectId, found: &mut BTreeMap<ObjectId, u8>) -> u8 {
        let Some(c) = self.chars(o) else { return 0 };
        let ctx = Ctx { this: o, you: c.controller, it: None };
        let mut mask = c.intrinsic_mana();
        for (card, i) in self.card_abilities(o) {
            if let Ability::Activated { program, .. } = self.db.def(card).abilities[i as usize].unhidden() {
                mask |= self.types_added(ctx, &program.body, found);
            }
        }
        mask
    }

    fn types_added(&self, ctx: Ctx, body: &[Stmt], found: &mut BTreeMap<ObjectId, u8>) -> u8 {
        body.iter().fold(0, |m, s| {
            m | match s {
                Stmt::Verb(Verb::AddMana { mana, times, .. }) => {
                    // "For each …" with none adds nothing. (An amount that reads what a cost took isn't
                    // known: costs aren't considered.)
                    let none = times.as_ref().is_some_and(|t| {
                        !alloc::format!("{t:?}").contains("Var(") && self.eval(ctx, &[], t).int() <= 0
                    });
                    match mana {
                        _ if none => 0,
                        ManaSpec::OneOf(cs) => cs.iter().fold(0, |m, c| m | 1 << c),
                        ManaSpec::Identity(who) => self.commander_identity(&self.eval(ctx, &[], who).players()),
                        ManaSpec::TappedFor(_) => 0,
                        ManaSpec::Colors(args) => self.colors_mask(ctx, args),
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
                    let unknown = alloc::format!("{cond:?}").contains("Var(");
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
    fn identity_only(&self, _source: ObjectId, a: ManaAbility) -> bool {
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
    fn amount_reads_cost(&self, a: ManaAbility) -> bool {
        let ManaAbility::Printed { card, ability } = a else { return false };
        match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
            Some(Ability::Activated { program, .. }) => program.body.iter().any(|s| {
                matches!(s, Stmt::Verb(Verb::AddMana { times: Some(t), .. })
                    if alloc::format!("{t:?}").contains("Var("))
            }),
            _ => false,
        }
    }

    /// Whether a mana ability's statements all add mana: `produces` then reads all it makes.
    fn only_adds_mana(&self, a: ManaAbility) -> bool {
        let ManaAbility::Printed { card, ability } = a else { return true };
        match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
            Some(Ability::Activated { program, .. }) => {
                program.body.iter().all(|s| matches!(s, Stmt::Verb(Verb::AddMana { .. })))
            }
            _ => false,
        }
    }

    /// Whether a mana ability does nothing but add fixed amounts of mana: `produces` is then no
    /// less than what it makes.
    fn fixed_mana(&self, a: ManaAbility) -> bool {
        let ManaAbility::Printed { card, ability } = a else { return true };
        match self.db.def(card).abilities.get(ability as usize).map(Ability::unhidden) {
            Some(Ability::Activated { program, .. }) => {
                program.body.iter().all(|s| matches!(s, Stmt::Verb(Verb::AddMana { times: None, .. })))
            }
            _ => false,
        }
    }

    /// The colors one activation of a mana ability can produce, and how many units.
    pub(super) fn produces(&self, source: ObjectId, a: ManaAbility) -> (u8, u32) {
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

    /// v0.5 §5.8.3: whether `p` can pay `cost`. Exact (Hall's condition over the five colors)
    /// while every mana source gives one unit of one of a set of colors; `Unknown` otherwise.
    pub(crate) fn afford(&self, p: PlayerId, ctx: Ctx, cost: &Cost, source: Option<ObjectId>) -> Afford {
        self.afford_env(p, ctx, &[], cost, source)
    }

    /// `afford`, with the bindings the cost reads (an ability instance's arguments).
    pub(crate) fn afford_env(
        &self,
        p: PlayerId,
        ctx: Ctx,
        env: &[Value],
        cost: &Cost,
        source: Option<ObjectId>,
    ) -> Afford {
        // A whole cost given by a keyword's cost parameter: that cost, from the payer's point of
        // view (CostPart::Given).
        if let [CostPart::Given(e)] = cost.parts.as_slice() {
            return match self.eval(ctx, env, e) {
                Value::Cost(c) => self.afford_env(p, Ctx { you: p, ..ctx }, &[], &c, source),
                _ => Afford::Unpayable,
            };
        }
        // 601.2b: whichever of the costs could be paid.
        if let Some(i) = cost.parts.iter().position(|p| matches!(p, CostPart::OneOf(_))) {
            let mut best = Afford::Unpayable;
            for c in one_of_ways(cost, i) {
                match self.afford_env(p, ctx, env, &c, source) {
                    Afford::Payable => return Afford::Payable,
                    Afford::Unknown => best = Afford::Unknown,
                    Afford::Unpayable => {}
                }
            }
            return best;
        }
        // Mana replacement effects and triggered mana abilities (Mana Reflection, Overgrowth)
        // can make more mana than the sources show: their total isn't known in advance.
        let mut unknown = self.mana_can_grow();
        // Non-mana components.
        let mut reserved: Vec<ObjectId> = Vec::new();
        let mut extra_mana = tcg_ir::ManaCost::default();
        for part in &cost.parts {
            match part {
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
                    if self.state.player(p).life < i64::from(*n) || (*n > 0 && self.cant_pay_life(p)) {
                        return Afford::Unpayable;
                    }
                }
                // 119.4: any amount (0 always; negative is 0, 107.1b).
                CostPart::PayLifeExpr(e) => {
                    let n = self.eval(ctx, env, e).int().max(0);
                    if n > 0 && (self.state.player(p).life < n || self.cant_pay_life(p)) {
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
                    if self.state.player(p).life < 2 || self.cant_pay_life(p) {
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
                    let sacrifice = matches!(part, CostPart::Sacrifice { .. });
                    let c: Vec<ObjectId> = self
                        .eval(ctx, env, from)
                        .objects()
                        .into_iter()
                        .filter(|&o| !(sacrifice && self.sac_forbidden(p, o)))
                        // 601.2a: the card being cast is on the stack when its costs are paid.
                        .filter(|&o| self.casting_probe.get() != Some(o))
                        .collect();
                    if (c.len() as u32) < *count {
                        return Afford::Unpayable;
                    }
                    reserved.extend(c);
                }
            }
        }
        let mut m = cost.mana.unwrap_or_default();
        m.add(&extra_mana);
        // 107.4f, 119.4: Phyrexian symbols are paid with 2 life each while the life lasts, else
        // with mana of their color. Life for some but not all: which ones is a choice (Unknown).
        let phyrexian: u32 = m.phyrexian.iter().sum();
        if phyrexian > 0 {
            // 119.8, 118.3: no life can be paid at all where it can't (all with mana).
            let life = if self.cant_pay_life(p) { 0 } else { self.state.player(p).life };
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
        let widen = |mask: u8| match wild {
            0 => mask,
            1 => mask | 0x1f,
            _ => 0x3f,
        };
        let mut units: Vec<u8> = Vec::new();
        match &only_from {
            None => {
                for (c, n) in pool.iter().enumerate() {
                    units.extend(core::iter::repeat_n(widen(1u8 << c), *n as usize));
                }
            }
            Some(from) => {
                for u in self.state.player(p).mana.iter().filter(|u| u.only.is_none()) {
                    if unit_from(u, from) {
                        units.push(widen(1u8 << u.color));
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
                units.push(widen(1u8 << u.color));
            }
        }
        // 106.6: mana (or a source of it) that can't pay for this, but could for a filter's cost.
        let mut elsewhere = self.state.player(p).mana.iter().any(|u| u.only.is_some());
        // A source's {T} abilities share one tap: they're one supply (the union of their
        // colors). An ability that also costs mana (a filter, "{1}, {T}: Add one mana of any
        // color") is an alternative use of the tap whose mana cost joins the demand.
        // Per source: (free colors, free units, filters: (colors, units, its mana cost)).
        type Filters = Vec<(u8, u32, tcg_ir::ManaCost)>;
        let mut tapped: Vec<(ObjectId, u8, u32, Filters)> = Vec::new();
        let mut over = false;
        for (o, a) in self.mana_abilities(p) {
            let (mask, n) = self.produces(o, a);
            // 903.4f: an identity mana ability without a commander makes nothing (known exactly).
            if n == 0 && self.identity_only(o, a) {
                continue;
            }
            if let Some(only) = self.restricted_producer(o, a)
                && !self.matches(Ctx { this: o, you: p, it: None }, &[], ctx.this, &only)
            {
                // (Its mana may still pay for a filter.)
                elsewhere = true;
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
            if n != 1 && mask.count_ones() != 1 {
                if n > 0 && self.fixed_mana(a) {
                    over = true;
                } else {
                    unknown = true;
                }
            }
            let cost = self.mana_ability_cost(o, a);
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
            let i = match tapped.iter().position(|t| t.0 == o) {
                Some(i) => i,
                None => {
                    tapped.push((o, 0, 0, Vec::new()));
                    tapped.len() - 1
                }
            };
            let t = &mut tapped[i];
            match cost.mana {
                Some(c) => {
                    t.3.push((widen(mask), n, c));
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
                    t.1 |= widen(mask);
                    t.2 = t.2.max(n);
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
                        if tapped[i].2 != 1 {
                            over = true;
                        }
                        tapped[i].1 |= mask;
                        tapped[i].2 = tapped[i].2.max(1);
                    }
                    None => tapped.push((o, mask, 1, Vec::new())),
                }
            }
        }
        // 702.126a Improvise: each untapped artifact is one generic mana (counted as colorless, which a
        // {C} symbol would wrongly take: never no).
        if self.improvising.get() == Some(ctx.this) {
            for o in self.untapped_artifacts(p) {
                match tapped.iter().position(|t| t.0 == o) {
                    Some(i) => {
                        if tapped[i].2 != 1 {
                            over = true;
                        }
                        tapped[i].1 |= 1 << 5;
                        tapped[i].2 = tapped[i].2.max(1);
                    }
                    None => tapped.push((o, 1 << 5, 1, Vec::new())),
                }
            }
        }
        unknown |= elsewhere && tapped.iter().any(|t| !t.3.is_empty());
        // Which filters are used: every combination (few sources have one), each source making its
        // free mana or using one of its filters.
        let combos = tapped.iter().try_fold(1u32, |n, t| n.checked_mul(t.3.len() as u32 + 1)).filter(|&n| n <= 64);
        if combos.is_none() {
            unknown = true;
        }
        let mut any_ok = false;
        for combo in 0..combos.unwrap_or(1) {
            let mut units = units.clone();
            let mut m = m;
            let mut rest = combo;
            for t in &tapped {
                let ways = t.3.len() as u32 + 1;
                let used = rest % ways;
                rest /= ways;
                match used.checked_sub(1).and_then(|k| t.3.get(k as usize)) {
                    Some((mask, n, c)) => {
                        units.extend(core::iter::repeat_n(*mask, *n as usize));
                        m.add(c);
                    }
                    None => units.extend(core::iter::repeat_n(t.1, t.2 as usize)),
                }
            }
            if Self::hall(&units, &m) {
                any_ok = true;
                break;
            }
        }
        match (any_ok, unknown, over) {
            (_, true, _) => Afford::Unknown,
            (true, false, true) => Afford::Unknown,
            (true, false, false) => Afford::Payable,
            // Even the upper bound can't pay.
            (false, false, _) => Afford::Unpayable,
        }
    }

    /// Whether these mana units (each a set of colors) can pay `m`: enough units, and Hall's
    /// condition over subsets of the five colors.
    /// 107.4e: a hybrid symbol is a demand for either of its colors (in a subset when both
    /// are); each {2/c} is tried both ways (one mana of its color, or two generic).
    pub(super) fn hall(units: &[u8], m: &tcg_ir::ManaCost) -> bool {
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
            // 107.4c: {C} is a demand for colorless mana (bit 5), like a sixth color.
            (units.len() as u32) >= total
                && (1u8..64).all(|subset| {
                    let mut demand: u32 = (0..5).filter(|c| subset & (1 << c) != 0).map(|c| colored[c]).sum();
                    if subset & (1 << 5) != 0 {
                        demand += m.colorless;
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
}

impl Game {
    /// The colors `(color-mana ARG…)` could add (W U B R G C as bits 0..5).
    fn colors_mask(&self, ctx: Ctx, args: &[tcg_ir::Expr]) -> u8 {
        args.iter().fold(0u8, |m, a| match self.eval(ctx, &[], a) {
            crate::value::Value::Int(i) if (0..6).contains(&i) => m | 1 << i,
            crate::value::Value::Mana(c) => {
                let colored = (0..5).filter(|&k| c.colored[k] > 0).fold(0u8, |x, k| x | 1 << k);
                m | colored | if colored == 0 && (c.generic > 0 || c.colorless > 0) { 1 << 5 } else { 0 }
            }
            _ => m,
        })
    }
}
