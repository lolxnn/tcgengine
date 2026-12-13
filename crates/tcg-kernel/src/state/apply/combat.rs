//! Applying events: Combat: attackers, blockers, the combat damage step.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_combat(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::AttackerDeclared { attacker, defender, planeswalker } => {
                let c = self.core.combat.get_or_insert_with(Combat::default);
                c.attackers.push((*attacker, *defender));
                if let Some(pw) = planeswalker {
                    c.at_planeswalker.push((*attacker, *pw));
                }
            }
            // 509.3c: a trigger point; the blocks themselves are recorded by BlockerDeclared.
            Event::AttackerBlocked { .. } | Event::AttackerUnblocked { .. } | Event::Blocks { .. } => {}
            Event::BlockerDeclared { blocker, attacker } => {
                let c = self.core.combat.get_or_insert_with(Combat::default);
                c.blocks.push((*blocker, *attacker));
                if !c.blocked.contains(attacker) {
                    c.blocked.push(*attacker);
                }
            }
            Event::CombatEnded => self.core.combat = None,
            Event::RemovedFromCombat { object } => self.remove_from_combat(*object),
            Event::CombatDamageStep { first, had } => {
                let c = self.core.combat.get_or_insert_with(Combat::default);
                if *first {
                    c.first_strike = Some(had.clone());
                } else {
                    c.second_step = true;
                }
            }
            // 508.4: the moved card (by its new id) attacks, if it's on the battlefield and a
            // combat is going on; never declared, so no "attacks" trigger.
            Event::JoinCombat { object, player, walker } => {
                // 508.4: during combat, also when no creature was declared as an attacker (the
                // combat record began only with a declaration, so the creature never attacked:
                // Meandering Towershell; found by XMage). Outside the combat phase it doesn't.
                if self.in_combat_phase()
                    && let Some(id) = self.follow(*object, same_batch).filter(|n| self.core.battlefield.contains(n))
                    && let Some(c) = Some(self.core.combat.get_or_insert_with(Combat::default))
                {
                    // (Once, whoever says it enters attacking.)
                    if !c.attackers.iter().any(|a| a.0 == id) {
                        c.attackers.push((id, *player));
                        if let Some(w) = walker {
                            c.at_planeswalker.push((id, *w));
                        }
                    }
                }
            }
            _ => unreachable!("not an event of combat"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
