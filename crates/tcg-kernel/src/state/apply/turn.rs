//! Applying events: Turns, phases and steps.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_turn(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::TurnBegan { player, number } => {
                self.core.turn_number = *number;
                self.core.active = *player;
                self.core.added_phases.clear();
                // 724.1: control of a player starts with their next turn and ends with it.
                let n = *number;
                let p = *player;
                // 302.6: summoning sickness is measured from the controller's most recent turn.
                self.core.players[p.0 as usize].turn_began = n;
                self.core.player_control.retain(|(_, _, t)| t.is_none_or(|t| t == n));
                for c in &mut self.core.player_control {
                    if c.0 == p && c.2.is_none() {
                        c.2 = Some(n);
                    }
                }
                self.core.batches_this_turn = 0;
                // 608.2h: what an effect or a delayed trigger that outlives the turn refers to keeps
                // its last known information (Reflector Mage: "the same name as that creature").
                let mut kept: Vec<ObjectId> = Vec::new();
                for e in &self.core.effects {
                    kept.push(e.ctx.this);
                    kept.extend(e.env.iter().flat_map(Value::objects));
                }
                for d in &self.core.delayed {
                    kept.push(d.source);
                    kept.extend(d.env.iter().flat_map(Value::objects));
                }
                self.core.lki.retain(|(id, _)| kept.contains(id));
                self.core.entered_as.clear();
                // 608.2i: what is remembered of events reaches back through the last turn.
                let (_, this) = self.core.turn_marks;
                self.core.history.retain(|(e, _)| *e >= this);
                self.core.turn_marks = (this, env.id.0);
                self.core.drawn_this_turn.clear();
                self.core.triggered_this_turn.clear();
                self.core.ignoring.clear();
                self.core.successors.clear();
                self.core.damaged_players.clear();
                self.core.damage_history.clear();
                self.core.loyalty_used.clear();
                self.core.saddled.clear();
                self.core.saddlers.clear();
                self.core.activated.clear();
                for p in &mut self.core.players {
                    p.lands_played = 0;
                }
            }
            Event::StepBegan { step } => {
                self.core.step = Some(*step);
                if *step == Step::Cleanup {
                    self.core.ending = false;
                }
            }
            Event::AddPhases { phases, first } => {
                *first = Some(self.core.phases_added + 1);
                let group = phases.iter().map(|p| {
                    self.core.phases_added += 1;
                    (*p, self.core.phases_added)
                });
                let group: Vec<_> = group.collect();
                self.core.added_phases.push(group);
            }
            Event::SkipCombat { player } => self.core.skip_combat.push(*player),
            // 702.26b: treated as though it doesn't exist; no zone change.
            // 725.1a: abilities that triggered before the process began and aren't on the stack yet
            // cease to exist (those its own events trigger are found after this batch, 725.1f).
            Event::EndTurn => {
                self.core.triggers.clear();
                // 500.8: the phases added after this one don't happen either (725.1c).
                self.core.added_phases.clear();
                self.core.ending = true;
            }
            Event::ExtraTurn { player } => self.core.extra_turns.push(*player),
            _ => unreachable!("not an event of turn"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
