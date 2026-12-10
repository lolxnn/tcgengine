//! Mana abilities (605.3b: they resolve immediately, no stack) and ignoring a static effect
//! where allowed (116.2d).

use super::*;

impl Game {
    pub(crate) fn step_mana_ability(
        &mut self,
        player: PlayerId,
        source: ObjectId,
        ability: ManaAbility,
        stage: u8,
    ) -> Next {
        match (ability, stage) {
            // 305.6: "{T}: Add [mana]": the cost and the mana in one action.
            (ManaAbility::Intrinsic(c), _) => Next::Then(propose(
                Cause::TapForMana,
                vec![
                    Event::Tap { object: source },
                    Event::AddMana {
                        player,
                        color: c,
                        amount: 1,
                        source: self.mana_source(source),
                        only: None,
                        until: None,
                    },
                ],
            )),
            (ManaAbility::Printed { card, ability: i }, 0) => {
                // 605.4a: what it triggers resolves once it has (stage 4).
                self.mana_activations += 1;
                let cost = self.mana_ability_cost(source, ability);
                // 602.5b: "only once each turn" is remembered before its cost is paid (it can't pay
                // for itself), in the payment's scope (a cancelled one is undone).
                let once = matches!(self.db.def(card).abilities.get(i as usize).map(Ability::unhidden),
                    Some(Ability::Activated { opts, .. }) if opts.once_each_turn);
                let used = Event::ManaActivated { source, ability: i };
                if cost.mana.is_none() && cost.parts == [CostPart::Tap] {
                    let mut events = vec![Event::Tap { object: source }];
                    if once {
                        events.push(used);
                    }
                    return Next::Call(
                        Frame::ManaAbility { player, source, ability, stage: 1 },
                        propose(Cause::TapForMana, events),
                    );
                }
                // 605.3: any other cost is paid like a cost, in its own scope (a failed payment
                // is rolled back); then the ability's effect.
                self.state.open_scope();
                if once {
                    return Next::Call(
                        Frame::ManaAbility { player, source, ability, stage: 3 },
                        propose(Cause::Procedure, vec![used]),
                    );
                }
                self.step_mana_ability(player, source, ability, 3)
            }
            (ManaAbility::Printed { .. }, 3) => {
                let cost = self.mana_ability_cost(source, ability);
                let mut pay =
                    PayFrame::new(player, None, Ctx { this: source, you: player, it: None }, &cost, true, true);
                pay.subject = Some(source);
                pay.for_mana = true;
                pay.spell_or_ability = true;
                pay.wild = self.wild_mana(player, Some(source));
                self.last_pay = None;
                Next::Call(Frame::ManaAbility { player, source, ability, stage: 2 }, Frame::Pay(Box::new(pay)))
            }
            (ManaAbility::Printed { .. }, 2) if self.last_pay.take() != Some(true) => {
                self.mana_activations = self.mana_activations.saturating_sub(1);
                Next::Pop
            }
            // 605.4a: it has resolved: the triggered mana abilities it triggered resolve now.
            (ManaAbility::Printed { .. }, 4) => {
                if self.mana_activations == 1 && !self.immediate.is_empty() && self.state.outcome().is_none() {
                    let pf = self.immediate.remove(0);
                    return Next::Call(
                        Frame::ManaAbility { player, source, ability, stage: 4 },
                        Frame::Program(Box::new(pf)),
                    );
                }
                self.mana_activations = self.mana_activations.saturating_sub(1);
                Next::Pop
            }
            (ManaAbility::Printed { card, ability: i }, _) => {
                // 106.12: a {T} in its cost, paid alone (stage 1) or with others (stage 2).
                let tapped_for_mana = stage == 1
                    || (stage == 2 && self.mana_ability_cost(source, ability).parts.contains(&CostPart::Tap));
                // 113.7a: the ability exists independently of its source: a Treasure sacrificed
                // to pay for it still adds its mana (it was dropped when the source was gone).
                let key = ProgKey { card, ability: i };
                let mut pf = ProgFrame::new(
                    key,
                    Ctx { this: source, you: player, it: None },
                    vec![Value::None; program_of(self, key).binds.len()],
                );
                // What its cost bound ("sacrifice a creature: add … its mana value").
                if stage == 2 {
                    for (slot, v) in core::mem::take(&mut self.last_bound) {
                        if let Some(x) = pf.env.get_mut(usize::from(slot)) {
                            *x = v;
                        }
                    }
                }
                // 106.12: a {T} mana ability taps its permanent for mana.
                if tapped_for_mana {
                    pf.mana_cause = Some(Cause::TapForMana);
                }
                Next::Call(Frame::ManaAbility { player, source, ability, stage: 4 }, Frame::Program(Box::new(pf)))
            }
        }
    }

    /// 116.2d: static abilities whose effect applies to `p`, that `p` may pay to ignore now.
    pub(crate) fn ignorable(&self, p: PlayerId) -> Vec<(ObjectId, u16)> {
        let mods = self.legal_mods(crate::chars::Subject::Player(p));
        let mut out = Vec::new();
        for &o in self.state.battlefield() {
            if !mods.iter().any(|(_, ctx)| ctx.this == o) {
                continue;
            }
            for (card, i) in self.card_abilities(o) {
                if let Ability::Static { opts, .. } = self.db.def(card).abilities[i as usize].unhidden()
                    && let Some(cost) = &opts.ignore
                    && !self.state.ignores(p, o, u32::from(i))
                    && self.afford(p, Ctx { this: o, you: p, it: None }, cost, None, false) != Afford::Unpayable
                {
                    out.push((o, i));
                }
            }
        }
        out
    }

    pub(crate) fn step_ignore(&mut self, player: PlayerId, source: ObjectId, ability: u16, stage: u8) -> Next {
        match stage {
            0 => {
                let cost = self
                    .chars(source)
                    .and_then(|c| match self.db.def(c.card).abilities.get(ability as usize).map(Ability::unhidden) {
                        Some(Ability::Static { opts, .. }) => opts.ignore.clone(),
                        _ => None,
                    })
                    .unwrap_or_default();
                self.state.open_scope();
                let mut pay =
                    PayFrame::new(player, None, Ctx { this: source, you: player, it: None }, &cost, true, true);
                pay.wild = self.wild_mana(player, None);
                self.last_pay = None;
                Next::Call(Frame::Ignore { player, source, ability, stage: 1 }, Frame::Pay(Box::new(pay)))
            }
            _ if self.last_pay.take() == Some(true) => Next::Then(propose(
                Cause::Procedure,
                vec![Event::Ignore { player, source, ability: u32::from(ability) }],
            )),
            _ => Next::Pop,
        }
    }
}
