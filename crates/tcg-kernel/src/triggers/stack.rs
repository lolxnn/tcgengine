//! Putting pending triggered abilities on the stack (603.3): APNAP order, each player ordering their
//! own (603.3b).

use super::*;

pub(crate) fn step_name(s: Step) -> StepName {
    match s {
        Step::Untap => StepName::Untap,
        Step::Upkeep => StepName::Upkeep,
        Step::Draw => StepName::Draw,
        Step::PrecombatMain => StepName::PrecombatMain,
        Step::BeginningOfCombat => StepName::BeginningOfCombat,
        Step::DeclareAttackers => StepName::DeclareAttackers,
        Step::DeclareBlockers => StepName::DeclareBlockers,
        Step::CombatDamage => StepName::CombatDamage,
        Step::EndOfCombat => StepName::EndOfCombat,
        Step::PostcombatMain => StepName::PostcombatMain,
        Step::End => StepName::End,
        Step::Cleanup => StepName::Cleanup,
    }
}
impl Game {
    /// The pending triggers of the first player in APNAP order who has any (603.3b).
    pub(super) fn next_triggers(&self) -> Vec<u32> {
        let ts = self.state.triggers();
        for p in self.state.turn_order_from(self.state.active()) {
            let mine: Vec<u32> =
                ts.iter().enumerate().filter(|(_, t)| t.controller == p).map(|(i, _)| i as u32).collect();
            if !mine.is_empty() {
                return mine;
            }
        }
        // Controllers no longer in the game: their abilities are removed (800.4a).
        (0..ts.len() as u32).collect()
    }

    pub(crate) fn step_triggers(&mut self) -> Next {
        let ts = self.state.triggers().to_vec();
        if ts.is_empty() {
            return Next::Pop;
        }
        let mine = self.next_triggers();
        let controller = ts[mine[0] as usize].controller;
        if self.state.player(controller).lost.is_some() {
            return Next::Call(Frame::Triggers { choices: None, event_of: None }, self.drop_trigger(mine[0]));
        }
        if mine.len() > 1 {
            let sources = mine.iter().map(|&i| ts[i as usize].source).collect();
            let abilities = mine
                .iter()
                .map(|&i| (ts[i as usize].card, ts[i as usize].ability, ts[i as usize].origin.clone()))
                .collect();
            let max = mine.len() as u32 - 1;
            let kind = DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { sources, abilities }, min: 0, max };
            return Next::Ask(Frame::Triggers { choices: Some(mine), event_of: None }, controller, kind);
        }
        self.put_trigger(mine[0])
    }

    /// The pending trigger chosen to go on the stack next.
    pub(crate) fn put_trigger(&mut self, index: u32) -> Next {
        let t = self.state.triggers()[index as usize].clone();
        // 603.7b: which of simultaneous events a delayed ability triggered for.
        if !t.among.is_empty() {
            let objects =
                core::iter::once(&t.env).chain(&t.among).map(|env| t.event_object(env).unwrap_or(t.source)).collect();
            let max = t.among.len() as u32;
            let kind = DecisionKind::ChooseNumber { reason: Reason::TriggerEvent { objects }, min: 0, max };
            return Next::Ask(Frame::Triggers { choices: None, event_of: Some(index) }, t.controller, kind);
        }
        let cast = self.begin_trigger(t, index);
        Next::Call(Frame::Triggers { choices: None, event_of: None }, cast)
    }

    /// 603.7b: the event chosen for a delayed ability; it then goes on the stack.
    pub(crate) fn choose_trigger_event(&mut self, index: u32, which: u32) -> Next {
        self.apply_events(alloc::vec![(Cause::Procedure, Event::TriggerEventChosen { index, which }, None)]);
        self.put_trigger(index)
    }

    pub(super) fn drop_trigger(&self, index: u32) -> Frame {
        crate::events::propose(Cause::Procedure, alloc::vec![Event::TriggerStacked { index }])
    }
}
