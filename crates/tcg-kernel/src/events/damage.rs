//! The results of damage (120.3): the events a damage event adds to its batch.

use crate::events::{DamageTarget, Event};
use crate::game::Game;
use alloc::vec::Vec;

impl Game {
    /// 120.3: the results of a damage event, as events of the same batch.
    pub(super) fn damage_results(&self, e: &Event) -> Vec<Event> {
        let Event::Damage { source, to, amount, combat, wither, infect, deathtouch, .. } = e else { return Vec::new() };
        let mut out = Vec::new();
        // 120.10: excess damage: beyond lethal damage to a creature (120.6, 702.2c: any from a
        // deathtouch source), beyond loyalty or defense; the greatest of those that apply.
        if let DamageTarget::Object(o) = to
            && let Some(c) = self.chars(*o)
            && let Some(obj) = self.state.object(*o)
        {
            let mut excess = 0u32;
            if c.is(tcg_ir::CardType::Creature) {
                let mut lethal = (i64::from(c.toughness.unwrap_or(0)) - i64::from(obj.damage)).max(0) as u32;
                if *deathtouch && lethal > 0 {
                    lethal = 1;
                }
                excess = excess.max(amount.saturating_sub(lethal));
            }
            if c.is(tcg_ir::CardType::Planeswalker) {
                excess = excess.max(amount.saturating_sub(self.counters_on(*o, "loyalty")));
            }
            if c.is(tcg_ir::CardType::Battle) {
                excess = excess.max(amount.saturating_sub(self.counters_on(*o, "defense")));
            }
            if excess > 0 {
                out.push(Event::ExcessDamage { object: *o, amount: excess });
            }
        }
        // 120.3b, d, g: the source's controller puts the counters.
        let dealer = self.chars_or_lki(*source).map(|c| c.controller);
        // 120.3a; 120.3b, 702.90b: from a source with infect, poison counters instead of life loss.
        if let DamageTarget::Player(p) = to {
            out.push(if *infect {
                Event::PutPlayerCounters {
                    player: *p,
                    kind: alloc::string::String::from("poison"),
                    amount: *amount,
                    by: dealer,
                }
            } else {
                Event::LifeLoss { player: *p, amount: *amount }
            });
        }
        // 120.3g, 702.164c: combat damage to a player by a creature with toxic: also poison counters
        // equal to its total toxic value (702.164b).
        if let DamageTarget::Player(p) = to
            && *combat
        {
            let toxic: i64 = self
                .legal_mods_env(crate::chars::Subject::Object(*source))
                .iter()
                .map(|(m, ctx, env)| match m {
                    tcg_ir::Mod::Toxic(n) => self.eval(*ctx, env, n).int().max(0),
                    _ => 0,
                })
                .sum();
            if toxic > 0 {
                out.push(Event::PutPlayerCounters {
                    player: *p,
                    kind: alloc::string::String::from("poison"),
                    amount: toxic as u32,
                    by: dealer,
                });
            }
        }
        // 120.3d, 702.90c: to a creature, from a source with wither or infect: -1/-1 counters.
        if let DamageTarget::Object(o) = to
            && (*wither || *infect)
            && self.chars(*o).is_some_and(|c| c.is(tcg_ir::CardType::Creature))
        {
            out.push(Event::PutCounters {
                object: *o,
                kind: alloc::string::String::from("-1/-1"),
                amount: *amount,
                by: dealer,
            });
        }
        // 120.3c: damage to a planeswalker removes that many loyalty counters.
        if let DamageTarget::Object(o) = to
            && self.chars(*o).is_some_and(|c| c.is(tcg_ir::CardType::Planeswalker))
        {
            out.push(Event::RemoveCounters {
                object: *o,
                kind: alloc::string::String::from("loyalty"),
                amount: *amount,
            });
        }
        // (Lifelink's gain, 120.3f: `step_propose`, once for the batch.)
        out
    }
}
