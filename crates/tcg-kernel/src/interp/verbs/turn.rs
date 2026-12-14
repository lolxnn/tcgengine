//! Verbs (arch: engine.interp.verbs), turns, phases and combat (500, 506).

use super::*;

impl Game {
    /// The events of a verb of this subfamily (see `verb`), proposed or collected by `verb_events`.
    pub(super) fn verb_turn(&mut self, f: &mut Box<ProgFrame>, v: &Verb, capture: Option<u16>) -> Option<Next> {
        verb_kit!(f => ctx, env, ev, live, player, mv, on, aura);
        let (cause, events, kind): (Cause, Vec<Event>, Capture) = match v {
            // 500.7: an extra turn, after this one (taken before the turn order resumes).
            Verb::ExtraTurn(p) => (
                Cause::Effect,
                player(self, p)
                    .filter(|p| self.state.player(*p).lost.is_none())
                    .map(|player| Event::ExtraTurn { player })
                    .into_iter()
                    .collect(),
                Capture::Moved,
            ),
            Verb::BecomeSaddled(x, by) => {
                let by: Vec<ObjectId> = by.as_ref().map(|c| live(self, c)).unwrap_or_default();
                (
                    Cause::Effect,
                    live(self, x)
                        .into_iter()
                        .filter(|&o| on(self, o, Zone::Battlefield))
                        .map(|object| Event::Saddle { object, by: by.clone() })
                        .collect(),
                    Capture::Moved,
                )
            }
            // 725.1: exile every object on the stack, remove creatures from combat, then skip to
            // the cleanup step.
            Verb::EndTurn => {
                let mut e: Vec<Event> = self
                    .state
                    .stack()
                    .iter()
                    .rev()
                    .map(|&o| match self.state.stack_data(o).and_then(|d| d.ability) {
                        Some(_) => Event::AbilityRemoved { object: o },
                        None => mv(o, Zone::Exile, Place::Top, false, None),
                    })
                    .collect();
                if self.state.combat().is_some() {
                    e.push(Event::CombatEnded);
                }
                e.push(Event::EndTurn);
                (Cause::Effect, e, Capture::Moved)
            }
            // 500.8
            Verb::AddPhases(phases) => {
                (Cause::Effect, vec![Event::AddPhases { phases: phases.clone(), first: None }], Capture::Phase)
            }
            // 500.11
            Verb::SkipNextCombat(who) => (
                Cause::Effect,
                player(self, who).map(|p| Event::SkipCombat { player: p }).into_iter().collect(),
                Capture::Moved,
            ),
            Verb::RemoveFromCombat(x) => (
                Cause::Effect,
                live(self, x).into_iter().map(|object| Event::RemovedFromCombat { object }).collect(),
                Capture::Moved,
            ),
            _ => unreachable!("not a verb of turn"),
        };
        self.verb_events(f, capture, cause, events, kind)
    }
}
