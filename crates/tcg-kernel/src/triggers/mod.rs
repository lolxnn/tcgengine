//! Triggered abilities (arch: engine.triggers.model; 603).
//!
//! - Listeners are the triggered abilities in the *projected* abilities of permanents (a removed
//!   ability doesn't listen; a granted one does).
//! - After a batch is applied, each event is matched against the listeners: leaves-the-battlefield
//!   events against the listeners and characteristics from before the batch (look-back, 603.10a),
//!   every other event against those after it.
//! - Granularity: once per matching event (603.2c), or once per batch for "one or more" (arch: engine.triggers.model).
//! - Trigger modifiers (603.2d, S1): suppression first, then each instance triggers 1 + Σ
//!   additional times. Each instance is an `AbilityTriggered` event (S13), recorded in the turn
//!   history ("only once each turn").
//! - Pending triggers go on the stack the next time a player would receive priority (603.3), in
//!   APNAP order, each player choosing the order of their own (603.3b); targets are chosen then,
//!   and an ability with no legal target is removed (603.3d).

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;

use tcg_ir::{Ability, EventKind, EventPattern, PatCause, Rule, StepName, TriggerAction, TriggerOpts};

use crate::chars::Chars;
use crate::db::CardId;
use crate::events::{Cause, DamageTarget, Event};
use crate::frames::{Frame, Next};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::interp::Ctx;
use crate::invariants::{Batch, Why};
use crate::protocol::{DecisionKind, Reason};
use crate::state::{Step, Zone};
use crate::value::Value;

mod collect;
mod history;
mod listen;
mod matching;
mod stack;

pub(crate) use {collect::*, listen::*, matching::*, stack::*};

/// 726.2: the source of an ability that has none (the monarch's inherent abilities): no object
/// has this id.
pub(crate) const NO_SOURCE: ObjectId = ObjectId(tcg_base::Id { slot: u32::MAX, generation: u32::MAX });

/// Whether a trigger pattern of this kind can trigger: `trigger_matches` has a case for it, or
/// (state triggers, 603.8) the kernel checks it itself. A kind that can't is refused by the
/// capability gate (db.rs), so a card naming it isn't playable instead of silently never
/// triggering (M1: `PutCounters` compiled and never matched). Exhaustive on purpose: a new kind
/// needs a decision here, and a sample event in the test below.
pub(crate) fn triggerable(k: EventKind) -> bool {
    match k {
        EventKind::Draw
        | EventKind::Move
        | EventKind::Damage
        | EventKind::LifeGain
        | EventKind::LifeLoss
        | EventKind::LoseGame
        | EventKind::StepBegan
        | EventKind::AttackerDeclared
        | EventKind::BlockerDeclared
        | EventKind::BlockedBy
        | EventKind::AttackerBlocked
        | EventKind::AttackerUnblocked
        | EventKind::Blocks
        | EventKind::State
        | EventKind::ControlLost
        | EventKind::Unattached
        | EventKind::Cast
        | EventKind::Activated
        | EventKind::SpellCopied
        | EventKind::Untap
        | EventKind::Tap
        | EventKind::AddMana
        | EventKind::ControlChanged
        | EventKind::PutCounters
        | EventKind::PutPlayerCounters
        | EventKind::RemoveCounters
        | EventKind::CreateTokens
        | EventKind::TurnedFaceUp
        | EventKind::DoorUnlocked
        | EventKind::Plotted
        | EventKind::KeywordAction
        | EventKind::BecomesTarget
        | EventKind::DayNight => true,
        // 104.3: winning ends the game; nothing would resolve. A forbid rule only (Platinum Angel).
        EventKind::WinGame => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Position;
    use crate::events::{DamageTarget, LossReason};
    use crate::protocol::TargetChoice;
    use crate::state::{Step, Zone};
    use alloc::sync::Arc;
    use tcg_ir::CardDef;
    use tcg_ir::CardType;

    /// Every kind a trigger can name matches a sample event of that kind with an otherwise
    /// unconstrained pattern. Catches a kind with no case in `trigger_matches`.
    #[test]
    fn every_triggerable_kind_can_match() {
        let forest = CardDef {
            name: "Forest".into(),
            oracle_id: None,
            mana_cost: None,
            supertypes: alloc::vec![tcg_ir::Supertype::Basic],
            types: alloc::vec![CardType::Land],
            subtypes: alloc::vec!["forest".into()],
            power: None,
            toughness: None,
            colors: Vec::new(),
            loyalty: None,
            abilities: Vec::new(),
            back: None,
            adventure: None,
            prototype: None,
            bestow: None,
            prepare: None,
            modal: false,
            halves: Vec::new(),
        };
        let db = Arc::new(crate::db::CardDb::new(alloc::vec![forest]).unwrap());
        let deck = alloc::vec![crate::db::CardId(0); 30];
        let side = || crate::setup::PlayerSetup {
            deck: deck.clone(),
            battlefield: alloc::vec![crate::db::CardId(0)],
            hand: Vec::new(),
            graveyard: Vec::new(),
            exile: Vec::new(),
            commanders: Vec::new(),
        };
        let setup = crate::setup::Setup {
            players: alloc::vec![side(), side()],
            seed: 3,
            limits: crate::setup::Limits::default(),
            options: crate::setup::Options::default(),
        };
        let g = Game::new(db, setup).unwrap();
        let o = g.state.player(PlayerId(0)).library[0];
        let q = g.state.player(PlayerId(1)).library[0];
        let p = PlayerId(0);
        // 122.6: counters are put on a permanent.
        let permanent = g.state.battlefield()[0];
        let all = [
            EventKind::Draw,
            EventKind::Move,
            EventKind::Damage,
            EventKind::LifeGain,
            EventKind::LifeLoss,
            EventKind::LoseGame,
            EventKind::WinGame,
            EventKind::StepBegan,
            EventKind::AttackerDeclared,
            EventKind::BlockerDeclared,
            EventKind::BlockedBy,
            EventKind::AttackerBlocked,
            EventKind::AttackerUnblocked,
            EventKind::Blocks,
            EventKind::State,
            EventKind::ControlLost,
            EventKind::Unattached,
            EventKind::Cast,
            EventKind::Activated,
            EventKind::SpellCopied,
            EventKind::Untap,
            EventKind::Tap,
            EventKind::AddMana,
            EventKind::ControlChanged,
            EventKind::PutCounters,
            EventKind::PutPlayerCounters,
            EventKind::RemoveCounters,
            EventKind::CreateTokens,
            EventKind::BecomesTarget,
            EventKind::DayNight,
        ];
        for k in all {
            let sample = match k {
                EventKind::Draw => Event::Draw { player: p, card: Some(o) },
                EventKind::Move => Event::Move {
                    object: o,
                    card: None,
                    from: Zone::Library,
                    to: Zone::Hand,
                    position: Position::Top,
                    tapped: false,
                    controller: None,
                    new: Some(q), // applied moves name the new object
                },
                EventKind::Damage => Event::Damage {
                    source: o,
                    to: DamageTarget::Player(p),
                    amount: 1,
                    combat: false,
                    deathtouch: false,
                    wither: false,
                    infect: false,
                    unpreventable: false,
                },
                EventKind::LifeGain => Event::LifeGain { player: p, amount: 1 },
                EventKind::LifeLoss => Event::LifeLoss { player: p, amount: 1 },
                EventKind::LoseGame => Event::LoseGame { player: p, reason: LossReason::Life },
                EventKind::StepBegan => Event::StepBegan { step: Step::Upkeep },
                EventKind::AttackerDeclared => Event::AttackerDeclared { attacker: o, defender: p, planeswalker: None },
                EventKind::BlockerDeclared | EventKind::BlockedBy => Event::BlockerDeclared { blocker: o, attacker: q },
                EventKind::AttackerBlocked => Event::AttackerBlocked { attacker: o },
                EventKind::AttackerUnblocked => Event::AttackerUnblocked { attacker: o },
                EventKind::Blocks => Event::Blocks { blocker: o },
                EventKind::ControlLost | EventKind::ControlChanged => {
                    Event::ControlChanged { object: o, from: p, to: PlayerId(1) }
                }
                EventKind::Unattached => Event::Unattach { object: o, from: q },
                EventKind::Cast => Event::Cast { spell: o },
                EventKind::SpellCopied => Event::CopySpell { original: q, controller: p, object: Some(o) },
                EventKind::Untap => Event::Untap { object: o },
                EventKind::DoorUnlocked => Event::Unlock { object: o, half: 0, door: crate::db::CardId(0) },
                EventKind::Plotted => Event::Plot { object: o },
                EventKind::DayNight => {
                    Event::DayNight { to: crate::state::DayNight::Night, from: Some(crate::state::DayNight::Day) }
                }
                EventKind::KeywordAction => {
                    Event::KeywordAction { player: p, action: "scry".into(), object: None, with: None }
                }
                EventKind::TurnedFaceUp => Event::TurnFace {
                    object: o,
                    down: false,
                    known: crate::ids::PlayerSet::all(2),
                    how: crate::state::FaceDown::Plain,
                },
                EventKind::Tap => Event::Tap { object: o },
                EventKind::AddMana => {
                    Event::AddMana { player: p, color: 0, amount: 1, source: None, only: None, until: None }
                }
                EventKind::PutCounters => {
                    Event::PutCounters { object: permanent, kind: "+1/+1".into(), amount: 1, by: Some(p) }
                }
                EventKind::PutPlayerCounters => {
                    Event::PutPlayerCounters { player: p, kind: "energy".into(), amount: 1, by: Some(p) }
                }
                EventKind::RemoveCounters => Event::RemoveCounters { object: o, kind: "time".into(), amount: 1 },
                EventKind::CreateTokens => Event::CreateTokens {
                    card: crate::db::CardId(0),
                    controller: p,
                    count: 1,
                    tapped: false,
                    attacking: Vec::new(),
                    pt: None,
                    counters: None,
                    created: Vec::new(),
                    copy: None,
                    plus: Vec::new(),
                },
                EventKind::BecomesTarget => Event::BecameTarget { object: q, slot: 0, target: TargetChoice::Object(o) },
                // Not matched against events: state triggers are checked by the kernel (603.8),
                // and a win can't trigger.
                EventKind::State | EventKind::WinGame => continue,
                // Needs an ability on the stack (its stack data names the source): matched in the
                // harness's `activates_*` tests instead.
                EventKind::Activated => {
                    assert!(triggerable(k));
                    continue;
                }
            };
            assert!(triggerable(k), "{k:?}");
            let ctx = Ctx { this: o, you: p, it: None };
            let mut env = Vec::new();
            assert!(
                g.trigger_matches(
                    &EventPattern::new(k),
                    ctx,
                    &mut env,
                    Cause::Effect,
                    &sample,
                    Seen::Live(&BTreeMap::new())
                ),
                "a {k:?} pattern never matches a {k:?} event"
            );
        }
    }
}
