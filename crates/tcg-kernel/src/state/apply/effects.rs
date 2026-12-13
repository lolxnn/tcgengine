//! Applying events: Effects and triggers: continuous effects, shields, triggered and delayed abilities.

use super::*;

impl State {
    /// Apply an event of this subfamily (see `apply`): the visibility of its log entry, or `None` for
    /// none.
    pub(super) fn apply_effects(&mut self, env: &mut EventEnv) -> Applied {
        apply_kit!(self, env => visibility, hidden_move, max, same_batch);
        match &mut env.event {
            Event::CreateEffect {
                source,
                card,
                controller,
                duration,
                rules,
                sets,
                players,
                env,
                x,
                grant_args,
                follows,
                id,
                copied,
            } => {
                let ts = self.timestamp();
                self.core.next_effect += 1;
                let eid = self.core.next_effect;
                *id = Some(eid);
                self.core.effects.push(RecordedEffect {
                    id: eid,
                    timestamp: ts,
                    ctx: Ctx { this: *source, you: *controller, it: None },
                    duration: duration.clone(),
                    rules: rules.clone(),
                    sets: sets.clone(),
                    players: players.clone(),
                    started: false,
                    used: 0,
                    env: env.clone(),
                    x: *x,
                    grant_args: grant_args.clone(),
                    follows: *follows,
                    copied: copied.clone(),
                    source_card: card
                        .or_else(|| self.core.objects.get(source.0).map(|o| o.card))
                        .or_else(|| self.lki(*source).map(|l| l.card)),
                });
            }
            Event::EndEffect { id } => self.core.effects.retain(|e| e.id != *id),
            Event::ShieldUsed { id, amount } => {
                if let Some(e) = self.core.effects.iter_mut().find(|e| e.id == *id) {
                    e.used = e.used.saturating_add(*amount);
                }
            }
            Event::Ignore { player, source, ability } => self.core.ignoring.push((*player, *source, *ability)),
            Event::EffectStarted { id } => {
                if let Some(e) = self.core.effects.iter_mut().find(|e| e.id == *id) {
                    e.started = true;
                }
            }
            Event::AbilityTriggered {
                source,
                card,
                ability,
                controller,
                env,
                program,
                origin,
                instance,
                among,
                created,
            } => {
                self.core.triggered_this_turn.push((*source, *instance));
                self.core.triggers.push(PendingTrigger {
                    source: *source,
                    card: *card,
                    ability: *ability,
                    controller: *controller,
                    env: env.clone(),
                    program: program.clone(),
                    origin: origin.clone(),
                    among: among.clone(),
                    created: *created,
                });
            }
            Event::TriggerEventChosen { index, which } => {
                if let Some(t) = self.core.triggers.get_mut(*index as usize) {
                    let among = core::mem::take(&mut t.among);
                    if let Some(env) = which.checked_sub(1).and_then(|i| among.get(i as usize)) {
                        t.env = env.clone();
                    }
                }
            }
            Event::CreateDelayed {
                source,
                controller,
                pattern,
                once,
                this_turn,
                only_turn,
                program,
                env,
                id,
                from,
            } => {
                self.core.next_delayed += 1;
                *id = Some(self.core.next_delayed);
                self.core.delayed.push(DelayedTrigger {
                    id: self.core.next_delayed,
                    source: *source,
                    controller: *controller,
                    pattern: pattern.clone(),
                    once: *once,
                    this_turn: *this_turn,
                    only_turn: *only_turn,
                    program: program.clone(),
                    env: env.clone(),
                    from: *from,
                    // (The next timestamp, not taken: creating it moves no later timestamp.)
                    created: self.core.next_timestamp,
                });
            }
            Event::EndDelayed { id } => self.core.delayed.retain(|d| d.id != *id),
            Event::TriggerStacked { index } => {
                self.core.triggers.remove(*index as usize);
            }
            _ => unreachable!("not an event of effects"),
        }
        Ok(Some((visibility, hidden_move)))
    }
}
