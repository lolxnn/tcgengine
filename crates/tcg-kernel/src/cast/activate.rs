//! Whether an activated ability can be activated (602.2, 602.5): its restrictions and the
//! candidates for its cost.

use super::*;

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
impl Game {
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
