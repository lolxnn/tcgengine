//! The projection's rule objects other than characteristics: legality (101.2), the counter rules,
//! cost changes of spells (601.2f), event rules, winning and losing.

use super::*;

impl Game {
    /// 601.2f, 702.51a: the keywords "[PRED] spells you cast have [keyword]" gives `card` as a spell `you` would
    /// cast, each with its arguments (`it` the card) and the rule's source. (Its predicate reads the card without
    /// them: judging it again inside is answered with none.)
    pub(crate) fn spells_have(
        &self,
        card: ObjectId,
        you: PlayerId,
    ) -> Vec<(alloc::string::String, Vec<crate::value::Value>, ObjectId)> {
        if self.spells_have_guard.replace(true) {
            return Vec::new();
        }
        let mut out = Vec::new();
        for (m, ctx, env) in self.legal_mods_env(Subject::Player(you)) {
            if let Mod::SpellsHave(pred, a) = m
                && let Ability::Keyword(k, es) = *a
                && self.matches(ctx, &env, card, &pred)
            {
                let at = Ctx { it: Some(card), ..ctx };
                out.push((k, es.iter().map(|e| self.eval(at, &env, e)).collect(), ctx.this));
            }
        }
        self.spells_have_guard.set(false);
        out
    }

    /// 122.1c, 122.1h: the effects shield and finality counters create: one of each kind for a permanent,
    /// however many counters. They are the rules', not abilities: a permanent that has lost all abilities
    /// is still protected.
    pub(super) fn counter_rules(&self, partial: &Partial) -> Vec<EventRule> {
        use alloc::{boxed::Box, sync::Arc, vec};
        use tcg_ir::{Bind, BindKind, Change, EventPattern, Expr, Header, PatCause, Place, Program, ReplaceAction};
        // The keys' ability part: past any index a card's abilities have (`AbilityInst::ident`).
        const COUNTER_RULE: u32 = 0x2000_0000;
        let mut out = Vec::new();
        for &id in self.state.battlefield() {
            let Some(o) = self.state.object(id) else { continue };
            if o.counters.is_empty() {
                continue;
            }
            let has = |kind: &str| o.counters.iter().any(|(k, n)| k == kind && *n > 0);
            let this = || Some(Pred::Is(Box::new(Expr::This)));
            let controller = partial.get(&id).map_or(o.controller, |c| c.controller);
            let mut push = |n: u32, pattern: EventPattern, action: ReplaceAction, binds: u16| {
                out.push(EventRule {
                    key: (0, (u64::from(id.0.slot) << 32) | u64::from(id.0.generation), COUNTER_RULE + n, 0),
                    ctx: Ctx { this: id, you: controller, it: None },
                    env: Vec::new(),
                    rule: Rule::Replace { pattern, cond: None, optional: None, action, binds },
                });
            };
            if has("shield") {
                let remove = |binds: Vec<BindKind>| {
                    let objs = Expr::This;
                    let verb = tcg_ir::Verb::RemoveCounters { objs, kind: "shield".into(), n: Expr::Int(1) };
                    Arc::new(Program { header: Header::default(), body: vec![tcg_ir::Stmt::Verb(verb)], binds })
                };
                let destroyed = EventPattern {
                    object_pred: this(),
                    cause: Some(PatCause::DestroyByEffect),
                    from: Some(ZoneName::Battlefield),
                    ..EventPattern::new(EventKind::Move)
                };
                push(0, destroyed, ReplaceAction::Instead(remove(Vec::new())), 0);
                let damaged = EventPattern { object_pred: this(), ..EventPattern::new(EventKind::Damage) };
                let then = remove(vec![BindKind::Result]);
                push(1, damaged, ReplaceAction::PreventThen(None, then, Bind(0)), 1);
            }
            if has("finality") {
                let dies = EventPattern {
                    object_pred: this(),
                    from: Some(ZoneName::Battlefield),
                    to: Some(ZoneName::Graveyard),
                    ..EventPattern::new(EventKind::Move)
                };
                push(2, dies, ReplaceAction::Modify(vec![Change::To(ZoneName::Exile, Place::Top)]), 0);
            }
        }
        out
    }

    pub(crate) fn legal_mods(&self, s: Subject) -> Vec<(Mod, Ctx)> {
        self.with_projection(|p| p.legal.iter().filter(|l| l.subject == s).map(|l| (l.rule.clone(), l.ctx)).collect())
    }

    /// The players' rules about their library's top card and ascend (401.5, 702.131b), each once.
    pub(crate) fn top_and_ascend(&self) -> Vec<(PlayerId, Mod)> {
        self.with_projection(|p| {
            let mut out: Vec<(PlayerId, Mod)> = Vec::new();
            for l in &p.legal {
                let Subject::Player(q) = l.subject else { continue };
                if matches!(l.rule, Mod::Ascends | Mod::LookAtTop | Mod::RevealTop | Mod::PlayFromTop(_))
                    && !out.iter().any(|(x, m)| *x == q && *m == l.rule)
                {
                    out.push((q, l.rule.clone()));
                }
            }
            out
        })
    }

    /// 401.5: whether `p` may play lands from the top of their library.
    pub(crate) fn lands_from_top(&self, p: PlayerId) -> bool {
        self.with_projection(|x| x.legal.iter().any(|l| l.subject == Subject::Player(p) && l.rule == Mod::LandsFromTop))
    }

    /// `legal_mods`, with each rule's bindings.
    pub(crate) fn legal_mods_env(&self, s: Subject) -> Vec<(Mod, Ctx, Vec<crate::value::Value>)> {
        self.with_projection(|p| {
            p.legal.iter().filter(|l| l.subject == s).map(|l| (l.rule.clone(), l.ctx, l.env.clone())).collect()
        })
    }

    /// 601.2f: the change to the generic mana for casting this card (increases minus reductions).
    pub(crate) fn cost_change(&self, card: ObjectId) -> i32 {
        let incs = self.with_projection(|p| p.cost_increases.clone());
        incs.iter().map(|(pred, n, ctx, env)| self.cost_change_of(*ctx, env, card, pred, n)).sum()
    }

    /// 601.2f: the additional costs that apply to casting this spell (Terror of the Peaks's "cost
    /// an additional 3 life"), read once its targets are chosen.
    pub(crate) fn cost_additions(&self, spell: ObjectId) -> Vec<tcg_ir::Cost> {
        let adds = self.with_projection(|p| p.cost_additions.clone());
        adds.into_iter()
            .filter(|(pred, _, ctx, env)| self.matches(*ctx, env, spell, pred))
            .map(|(_, c, ..)| c)
            .collect()
    }

    /// 601.2f: what one cost change adds to a spell's generic mana (0 if it doesn't apply). While
    /// pricing a card for the best targets it could have, a reduction that depends on targets
    /// applies if it could; an increase only if it does.
    pub(crate) fn cost_change_of(
        &self,
        ctx: Ctx,
        env: &[crate::value::Value],
        card: ObjectId,
        pred: &tcg_ir::Pred,
        n: &tcg_ir::Expr,
    ) -> i32 {
        if self.matches(ctx, env, card, pred) {
            return self.cost_delta(ctx, env, n);
        }
        if self.target_pricing.get().is_none() {
            return 0;
        }
        self.target_probe.set(true);
        let could = self.matches(ctx, env, card, pred);
        self.target_probe.set(false);
        if could { self.cost_delta(ctx, env, n).min(0) } else { 0 }
    }

    /// The amount of a cost change: a reduction is compiled as `0 - N`. A negative N is zero
    /// (107.1b: "costs {X} less, where X is this creature's power" of a creature with power -1).
    pub(super) fn cost_delta(&self, ctx: Ctx, env: &[crate::value::Value], n: &tcg_ir::Expr) -> i32 {
        match n {
            tcg_ir::Expr::Sub(zero, less) if **zero == tcg_ir::Expr::Int(0) => {
                -(self.eval(ctx, env, less).int().max(0) as i32)
            }
            _ => self.eval(ctx, env, n).int().max(0) as i32,
        }
    }

    /// `Forbid` and replacement rules from the projection.
    pub(crate) fn event_rules(&self) -> Vec<EventRule> {
        self.with_projection(|p| p.events.clone())
    }

    pub(crate) fn cant_lose(&self, p: PlayerId) -> bool {
        self.with_projection(|x| x.cant_lose.contains(&p))
    }

    pub(crate) fn cant_win(&self, p: PlayerId) -> bool {
        self.with_projection(|x| x.cant_win.contains(&p))
    }
}
