//! An object's ability instances and the costs of its activated abilities (602.2b, 601.2f).

use super::*;

impl Game {
    /// 602.2b, 601.2f: an activated ability's cost with the changes to its source's abilities
    /// applied to the generic part (not below {0}; with a min-one change, the mana not below one).
    pub(crate) fn ability_cost(&self, source: ObjectId, act: Option<Activation>, cost: &tcg_ir::Cost) -> tcg_ir::Cost {
        let mut c = cost.clone();
        let (n, min_one) = self.ability_cost_change(source, act);
        if n != 0
            && let Some(m) = c.mana.as_mut()
        {
            // (107.4h: a change to the generic part never touches {S}.)
            let others = m.colored.iter().sum::<u32>()
                + m.colorless
                + m.snow
                + m.phyrexian.iter().sum::<u32>()
                + m.hybrid.iter().chain(&m.twobrid).map(|&k| u32::from(k)).sum::<u32>();
            let before = m.generic + others;
            m.generic = m.generic.saturating_add_signed(n);
            if min_one && before >= 1 && m.generic + others == 0 {
                m.generic = 1;
            }
        }
        // 601.2b: whichever cost is chosen.
        for p in c.parts.iter_mut() {
            if let tcg_ir::CostPart::OneOf(ways) = p {
                for w in ways.iter_mut() {
                    *w = self.ability_cost(source, act, w);
                }
            }
        }
        c
    }

    /// 702.193a: a power-up ability's cost, reduced by its permanent's mana cost (what it is now; none
    /// for a token without one) if the permanent entered this turn (702.193b, 118.7).
    pub(crate) fn power_up_cost(&self, source: ObjectId, cost: &tcg_ir::Cost) -> tcg_ir::Cost {
        let mut c = cost.clone();
        let entered = tcg_ir::Pred::ArrivedThisTurn { from: None, discarded: false };
        let Some(ch) = self.chars(source) else { return c };
        if let (Some(m), Some(by)) = (c.mana.as_mut(), ch.mana_cost)
            && self.matches(crate::interp::Ctx { this: source, you: ch.controller, it: None }, &[], source, &entered)
        {
            *m = m.reduced_by(&by);
        }
        c
    }

    /// 702.193a: the designation that remembers a power-up ability was activated: "only once", by this
    /// object (a new object after a zone change, 400.7, may again).
    pub(crate) fn powered_up(&self, source: ObjectId, ability: u16) -> bool {
        self.state.designation(source, &power_up_name(ability)).is_some()
    }

    /// 702.177a: whether this object has activated its exhaust ability (by its index) already.
    pub(crate) fn exhausted(&self, source: ObjectId, ability: u16) -> bool {
        self.state.designation(source, &exhaust_name(ability)).is_some()
    }

    /// The change to the generic part of the activation costs of `source`'s abilities, and whether it
    /// can't take the mana below one.
    pub(crate) fn ability_cost_change(&self, source: ObjectId, act: Option<Activation>) -> (i32, bool) {
        let changes = self.with_projection(|p| p.ability_cost_changes.clone());
        let mut n = 0i32;
        let mut min_one = false;
        for r in &changes {
            if !self.matches(r.ctx, &r.env, source, &r.sources) {
                continue;
            }
            // Only that keyword's abilities: an ability not known to be one isn't. Power-up and exhaust
            // (702.193a, 702.177a) mark the ability itself.
            if let Some(k) = &r.kind
                && !act.is_some_and(|a| {
                    let opts = a.ability.and_then(|i| match self.db.def(a.card).abilities.get(i as usize) {
                        Some(x) => match x.unhidden() {
                            tcg_ir::Ability::Activated { opts, .. } => Some(opts),
                            _ => None,
                        },
                        None => None,
                    });
                    match k.as_str() {
                        "power-up" => opts.is_some_and(|o| o.power_up),
                        "exhaust" => opts.is_some_and(|o| o.exhaust),
                        _ => self.db.holds_keyword_kind(a.card, k),
                    }
                })
            {
                continue;
            }
            // 601.2c: the targets chosen; none chosen yet (an offer): the best ones.
            if let Some(t) = &r.targeting
                && let Some(o) = act.and_then(|a| a.object)
            {
                let targets = self.state.stack_data(o).map(|d| d.targets.clone()).unwrap_or_default();
                let any = targets.iter().flatten().any(|c| match c {
                    crate::protocol::TargetChoice::Object(x) => self.matches(r.ctx, &r.env, *x, t),
                    crate::protocol::TargetChoice::Player(_) => false,
                });
                if !any {
                    continue;
                }
            }
            n += self.cost_delta(r.ctx, &r.env, &r.generic);
            min_one |= r.min_one;
        }
        (n, min_one)
    }

    /// The abilities of an object as (card, index) of its printed or copied card, for activation.
    /// The arguments of a grant to `subject`: a resolving effect's, as recorded when it
    /// began (611.2c); a static ability's, evaluated now (611.3a).
    pub(super) fn grant_values(
        &self,
        inst: &Inst,
        subject: ObjectId,
        mi: u32,
        es: &[tcg_ir::Expr],
        partial: &Partial,
    ) -> Vec<crate::value::Value> {
        if inst.key.0 == 1
            && inst.key.2 == 0
            && let Some(e) = self.state.effects().iter().find(|e| u64::from(e.id) == inst.key.1)
            && let Some(g) = e.grant_args.iter().find(|g| g.0 == inst.key.3 && g.1 == mi && g.2 == subject)
        {
            return g.3.clone();
        }
        let view = |o: ObjectId| partial.get(&o).cloned().or_else(|| self.base_chars(o).map(Arc::new));
        let ctx = Ctx { it: Some(subject), ..inst.ctx };
        es.iter()
            .map(|e| self.half_cost(subject, e).unwrap_or_else(|| self.eval_in(&view, ctx, &inst.env, e)))
            .collect()
    }

    /// 709.3a: "its mana cost" of a split card given as an ability's cost (Snapcaster Mage) is that of
    /// the half being cast: the card itself stands for it until the half is known (`fix_cost`).
    pub(crate) fn half_cost(&self, o: ObjectId, e: &tcg_ir::Expr) -> Option<crate::value::Value> {
        let card = self.state.object(o)?.card;
        (matches!(e, tcg_ir::Expr::ManaCostOf(x) if **x == tcg_ir::Expr::It) && self.db.halves_of(card).is_some())
            .then_some(crate::value::Value::Object(o))
    }

    /// An activated ability instance's cost as written, with a keyword's cost parameter fixed by the
    /// instance's arguments ("Equip {2}"), before any change to it; for naming the ability.
    pub fn instance_cost(&self, source: ObjectId, card: CardId, ability: u16, nth: u16) -> Option<tcg_ir::Cost> {
        let (_, _, _, args) =
            self.ability_instances(source).into_iter().find(|x| x.0 == card && x.1 == ability && x.2 == nth)?;
        let Ability::Activated { cost, program, .. } = self.db.def(card).abilities.get(ability as usize)?.unhidden()
        else {
            return None;
        };
        let controller = self.chars(source).map_or(self.state.object(source)?.owner, |c| c.controller);
        let mut env = args;
        env.resize(program.binds.len().max(env.len()), crate::value::Value::None);
        let ctx = crate::interp::Ctx { this: source, you: controller, it: None };
        Some(self.fix_cost(ctx, &env, cost.clone()))
    }

    /// An object's card-defined ability instances: (card, index, nth instance of that
    /// definition, arguments).
    pub(crate) fn ability_instances(&self, id: ObjectId) -> Vec<(CardId, u16, u16, Vec<crate::value::Value>)> {
        let mut out: Vec<(CardId, u16, u16, Vec<crate::value::Value>)> = Vec::new();
        for a in self.chars(id).map(|c| c.abilities.clone()).unwrap_or_default() {
            match &a.def {
                AbilityRef::Card { card, index } => {
                    let (card, index) = (*card, *index);
                    let nth = out.iter().filter(|x| x.0 == card && x.1 == index).count() as u16;
                    out.push((card, index, nth, a.args));
                }
                // A keyword's activated abilities (702.29a cycling), under its generated
                // definition; each instance of the keyword is its own ability (with its own
                // arguments: two cycling costs are two abilities).
                AbilityRef::Keyword(k) => {
                    let Some(h) = self.db.keyword_holder(k) else { continue };
                    for (j, ab) in self.db.def(h).abilities.iter().enumerate() {
                        if matches!(ab.unhidden(), Ability::Activated { .. }) {
                            let index = j as u16;
                            let nth = out.iter().filter(|x| x.0 == h && x.1 == index).count() as u16;
                            out.push((h, index, nth, a.args.clone()));
                        }
                    }
                }
            }
        }
        out
    }

    pub(crate) fn card_abilities(&self, id: ObjectId) -> Vec<(CardId, u16)> {
        self.chars(id)
            .map(|c| {
                c.abilities
                    .iter()
                    .filter_map(|a| match &a.def {
                        AbilityRef::Card { card, index } => Some((*card, *index)),
                        AbilityRef::Keyword(_) => None,
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// 702.193a: the designation of a power-up ability (by its index) that was activated.
pub(crate) fn power_up_name(ability: u16) -> alloc::string::String {
    alloc::format!("powered-up {ability}")
}

/// 702.177a: the designation of an exhaust ability (by its index) that was activated.
pub(crate) fn exhaust_name(ability: u16) -> alloc::string::String {
    alloc::format!("exhausted {ability}")
}
