//! Applying one event to the state (arch: engine.events.writer: every write is an event): every event kind's effect on objects, zones, players
//! and the stack, within the limits (a limit reached ends the game in a draw).

use super::*;
use crate::invariants::{Batch, Why};

/// A card's move as `to` sees it: everyone else sees a move without the card.
fn without_card(event: &Event, to: PlayerSet) -> Visibility {
    let mut redacted = event.clone();
    if let Event::Move { card, .. } | Event::LeftGame { card, .. } = &mut redacted {
        *card = None;
    }
    Visibility::Private { to, redacted: alloc::boxed::Box::new(redacted) }
}

/// What the arms of every subfamily read: the visibility of the log entry and who sees a hidden move (set
/// by the arms), the magnitude limit, and the event's own batch. Each subfamily opens with it (the names
/// passed in: a macro's own would be hidden from the arms).
macro_rules! apply_kit {
    ($self:ident, $env:ident => $visibility:ident, $hidden_move:ident, $max:ident, $same_batch:ident) => {
        #[allow(unused_variables, unused_mut)]
        let mut $visibility = Visibility::Public;
        // Who sees which card moved, when not everyone does (its owner, between hidden zones).
        #[allow(unused_variables, unused_mut)]
        let mut $hidden_move: Option<PlayerSet> = None;
        #[allow(unused_variables, unused_mut)]
        let $max = $self.limits.max_magnitude;
        // 122.6: an event that names an object moved earlier in its own batch acts on what it
        // became (the move's companions: counters, attachment, face, Room door, attack).
        #[allow(unused_variables, unused_mut)]
        let $same_batch = Why::SameBatch(Batch::Id($env.batch));
    };
}

/// What a subfamily returns: the log entry's visibility and who sees a hidden move, or `None` when
/// the event leaves no entry.
type Applied = Result<Option<(Visibility, Option<PlayerSet>)>, Limit>;

mod combat;
mod control;
mod counters;
mod damage;
mod designations;
mod effects;
mod faces;
mod game;
mod mana;
mod stack;
mod tokens;
mod turn;
mod zones;

impl State {
    /// Counts a batch against `max_batches_per_turn`. Returns the limit if it is reached.
    pub fn count_batch(&mut self) -> Option<Limit> {
        self.core.batches_this_turn += 1;
        (self.core.batches_this_turn > self.limits.max_batches_per_turn).then_some(Limit::BatchesPerTurn)
    }

    /// 506.4: no longer an attacker or a blocker; an attacker it blocked stays blocked (509.1h).
    fn remove_from_combat(&mut self, object: ObjectId) {
        if let Some(c) = self.core.combat.as_mut() {
            // 802.2a: it keeps referring to the player it was attacking.
            if let Some(&a) = c.attackers.iter().find(|a| a.0 == object) {
                c.removed.push(a);
            }
            c.attackers.retain(|a| a.0 != object);
            c.blocks.retain(|b| b.0 != object && b.1 != object);
            if c.at_planeswalker.iter().any(|a| a.1 == object) {
                c.lost_targets.push(object);
            }
        }
    }

    /// Apply one event (P6). Fills in what only applying reveals (the drawn card, the new object
    /// of a move), appends it to the log, and returns `Err(limit)` if a limit was reached.
    pub fn apply(&mut self, db: &CardDb, mut env: EventEnv) -> Result<(), Limit> {
        let applied = match &env.event {
            Event::Shuffle { .. }
            | Event::Draw { .. }
            | Event::Move { .. }
            | Event::Mulligan { .. }
            | Event::Reveal { .. }
            | Event::CeaseToExist { .. }
            | Event::LeftGame { .. }
            | Event::PhaseOut { .. }
            | Event::PhaseIn { .. }
            | Event::RandomObjects { .. } => self.apply_zones(db, &mut env)?,
            Event::AddMana { .. }
            | Event::SpendMana { .. }
            | Event::PoolEmptied { .. }
            | Event::ManaSpentOn { .. }
            | Event::ManaActivated { .. } => self.apply_mana(&mut env)?,
            Event::Tap { .. }
            | Event::Untap { .. }
            | Event::TurnFace { .. }
            | Event::Transform { .. }
            | Event::Prepare { .. }
            | Event::Unprepare { .. }
            | Event::Unlock { .. }
            | Event::Half { .. }
            | Event::WillEnterTransformed { .. }
            | Event::Adventure { .. }
            | Event::Bestowed { .. }
            | Event::Prototyped { .. } => self.apply_faces(db, &mut env)?,
            Event::PutCounters { .. }
            | Event::RemoveCounters { .. }
            | Event::PutPlayerCounters { .. }
            | Event::RemovePlayerCounters { .. } => self.apply_counters(&mut env)?,
            Event::AbilityOnStack { .. }
            | Event::AbilityRemoved { .. }
            | Event::CopySpell { .. }
            | Event::BecameTarget { .. }
            | Event::Bound { .. }
            | Event::ChooseX { .. }
            | Event::LoyaltyActivated { .. }
            | Event::Flashback { .. }
            | Event::ModesChosen { .. }
            | Event::CastVia { .. }
            | Event::CastUnder { .. }
            | Event::OptionalCost { .. }
            | Event::Kicked { .. }
            | Event::Cast { .. }
            | Event::RolledBack
            | Event::WatchFailed { .. }
            | Event::Activated { .. }
            | Event::PermissionUsed { .. } => self.apply_stack(&mut env)?,
            Event::CreateTokens { .. } | Event::CreateEmblem { .. } | Event::CopyCard { .. } => {
                self.apply_tokens(&mut env)?
            }
            Event::Damage { .. } | Event::LifeLoss { .. } | Event::LifeGain { .. } | Event::DamageRemoved { .. } => {
                self.apply_damage(&mut env)?
            }
            Event::ControlPlayer { .. }
            | Event::ControlChanged { .. }
            | Event::Attach { .. }
            | Event::AttachPlayer { .. }
            | Event::Unattach { .. }
            | Event::Pair { .. }
            | Event::Unpair { .. } => self.apply_control(&mut env)?,
            Event::Designate { .. }
            | Event::Saddle { .. }
            | Event::Plot { .. }
            | Event::Warp { .. }
            | Event::Foretell { .. }
            | Event::Encode { .. }
            | Event::Link { .. }
            | Event::Remember { .. }
            | Event::Voted { .. }
            | Event::CityBlessing { .. }
            | Event::BecameMonarch { .. }
            | Event::DayNight { .. }
            | Event::WillBeCrafted { .. }
            | Event::CommanderStays { .. } => self.apply_designations(&mut env)?,
            Event::TurnBegan { .. }
            | Event::StepBegan { .. }
            | Event::AddPhases { .. }
            | Event::SkipCombat { .. }
            | Event::EndTurn
            | Event::ExtraTurn { .. } => self.apply_turn(&mut env)?,
            Event::AttackerDeclared { .. }
            | Event::AttackerBlocked { .. }
            | Event::AttackerUnblocked { .. }
            | Event::Blocks { .. }
            | Event::BlockerDeclared { .. }
            | Event::CombatEnded
            | Event::RemovedFromCombat { .. }
            | Event::CombatDamageStep { .. }
            | Event::JoinCombat { .. } => self.apply_combat(&mut env)?,
            Event::CreateEffect { .. }
            | Event::EndEffect { .. }
            | Event::ShieldUsed { .. }
            | Event::Ignore { .. }
            | Event::EffectStarted { .. }
            | Event::AbilityTriggered { .. }
            | Event::TriggerEventChosen { .. }
            | Event::CreateDelayed { .. }
            | Event::EndDelayed { .. }
            | Event::TriggerStacked { .. } => self.apply_effects(&mut env)?,
            Event::ChooserDetermined { .. }
            | Event::StartingPlayer { .. }
            | Event::CoinFlip { .. }
            | Event::DieRoll { .. }
            | Event::RandomPlayer { .. }
            | Event::LoseGame { .. }
            | Event::GameOver { .. }
            | Event::PlayerLeft { .. }
            | Event::KeywordAction { .. }
            | Event::ExcessDamage { .. } => self.apply_game(&mut env)?,
        };
        let Some((visibility, hidden_move)) = applied else { return Ok(()) };
        let mut visibility = visibility;
        if let Some(to) = hidden_move {
            visibility = without_card(&env.event, to);
        }
        self.log.push(LogEntry { env, visibility, undone: false });
        Ok(())
    }

    /// Kernel bookkeeping outside events: the game ended on a limit.
    pub fn end_on_limit(&mut self, limit: Limit) {
        if self.core.outcome.is_none() {
            let outcome = Outcome::LimitDraw { limit, turn: self.core.turn_number };
            self.core.outcome = Some(outcome);
            let batch = self.new_batch();
            let env = self.envelope(batch, Cause::Procedure, Event::GameOver { outcome });
            self.log.push(LogEntry { env, visibility: Visibility::Public, undone: false });
        }
    }

    pub(super) fn object_mut(&mut self, id: ObjectId) -> &mut Object {
        self.core.objects.get_mut(id.0).expect("event on a live object")
    }

    pub(super) fn stack_data_mut(&mut self, id: ObjectId) -> &mut StackData {
        let at = match self.core.stack_data.iter().position(|(o, _)| *o == id) {
            Some(at) => at,
            None => {
                self.core.stack_data.push((id, StackData::default()));
                self.core.stack_data.len() - 1
            }
        };
        &mut self.core.stack_data[at].1
    }

    /// 400.7: the object leaves its zone and a new object enters `to`.
    pub(super) fn relocate(
        &mut self,
        id: ObjectId,
        to: Zone,
        position: Position,
        tapped: bool,
        controller: Option<PlayerId>,
    ) -> Result<ObjectId, Limit> {
        let old = self.core.objects.remove(id.0).expect("relocate a live object");
        let via = self.stack_data(id).and_then(|d| d.via.clone());
        let mut optional = self.stack_data(id).map(|d| d.optional.clone()).unwrap_or_default();
        // 601.3: the named permission it was cast under is known of the permanent in the same way.
        optional.extend(self.stack_data(id).and_then(|d| d.under.clone()));
        let spent = self.stack_data(id).map(|d| d.spent).unwrap_or_default();
        let spent_from = self.stack_data(id).map(|d| d.spent_from.clone()).unwrap_or_default();
        let paid_with = self.stack_data(id).map(|d| d.paid_with.clone()).unwrap_or_default();
        self.core.stack_data.retain(|(x, _)| *x != id);
        let list = match old.zone {
            Zone::Library => &mut self.core.players[old.owner.0 as usize].library,
            Zone::Hand => &mut self.core.players[old.owner.0 as usize].hand,
            Zone::Graveyard => &mut self.core.players[old.owner.0 as usize].graveyard,
            Zone::Battlefield => &mut self.core.battlefield,
            Zone::Exile => &mut self.core.exile,
            Zone::Stack => &mut self.core.stack,
            Zone::Command => &mut self.core.command,
            Zone::Staging => &mut self.core.staging,
        };
        list.retain(|&x| x != id);
        let ts = self.timestamp();
        let all = PlayerSet::all(self.players());
        // 708.4, 708.3: a card turned face down to be cast or put onto the battlefield face down
        // stays face down onto the stack and the battlefield, known to whom it was; anywhere else
        // it is revealed (708.9). A card exiled face down (406.3) is another status: cast or put
        // onto the battlefield from exile, it is face up (Praetor's Grasp).
        // Turned face down to be put onto the battlefield (708.3, manifest), it enters so from exile too.
        let stays_down = old.face_down
            && (old.zone != Zone::Exile || (to == Zone::Battlefield && old.down_as.entering()))
            && matches!(to, Zone::Stack | Zone::Battlefield);
        let known_to = match to {
            _ if stays_down => old.known_to,
            z if z.is_public() => all,
            Zone::Hand => PlayerSet::only(old.owner),
            _ => PlayerSet::EMPTY,
        };
        if to.is_public() && !stays_down && !self.scopes.is_empty() {
            self.revealed.push(old.instance);
        }
        // 110.2a: the player who puts it onto the battlefield (or casts it) controls it.
        let new = Object {
            card: old.card,
            instance: old.instance,
            owner: old.owner,
            controller: controller.unwrap_or(old.owner),
            zone: to,
            tapped: tapped && to == Zone::Battlefield,
            damage: 0,
            timestamp: ts,
            control_turn: self.core.turn_number,
            attached: None,
            counters: Vec::new(),
            token: old.token,
            emblem: false,
            deathtouched: false,
            face_down: stays_down,
            down_as: if stays_down { old.down_as } else { crate::state::FaceDown::Plain },
            // 712.8a, 712.3: a modal double-faced card cast or played back face up stays so onto the
            // stack and the battlefield, from whatever zone (exile, the command zone: cascade, "you may
            // play that card"); anywhere else it is front face up. 712.8a, 712.10, 702.146b: so does a
            // nonmodal one cast transformed (disturb): outside the battlefield it is back face up only
            // as it is being cast.
            transformed: old.transformed
                && old.zone != Zone::Battlefield
                && matches!(to, Zone::Stack | Zone::Battlefield)
                // 707.8a: a token created with its back face up.
                || (old.transformed && old.zone == Zone::Staging),
            transformed_at: 0,
            // 719.3b, 719.4: a prototyped spell stays prototyped onto the battlefield; anywhere
            // else it has its normal characteristics.
            prototyped: old.prototyped && matches!(to, Zone::Stack | Zone::Battlefield),
            // 702.103b: the permanent a bestowed spell becomes is bestowed.
            bestowed: old.bestowed && (to == Zone::Stack || (old.zone == Zone::Stack && to == Zone::Battlefield)),
            // 111.3: a token entering from staging keeps the P/T the effect that created it gave.
            base_pt: if old.zone == Zone::Staging { old.base_pt } else { None },
            attached_player: None,
            known_to,
        };
        if self.core.objects.len() >= self.limits.max_objects {
            return Err(Limit::Objects);
        }
        let new_id = ObjectId(self.core.objects.insert(new).ok_or(Limit::Objects)?);
        // 707.9: a token's copy exceptions were recorded on it as it was created; they follow it
        // onto the battlefield. 400.7a: so do effects that changed a permanent spell's
        // characteristics or controller (Lifelace on a creature spell: the creature is green;
        // found by a conversion agent: a test had it the other way).
        let spell_to_permanent = old.zone == Zone::Stack && to == Zone::Battlefield;
        if old.zone == Zone::Staging || spell_to_permanent {
            self.verify_entering(old.zone, to, Why::Entering);
            for e in &mut self.core.effects {
                if spell_to_permanent && !e.rules.iter().all(|r| matches!(r, tcg_ir::Rule::Affect { .. })) {
                    continue;
                }
                for set in &mut e.sets {
                    for x in set.iter_mut() {
                        if *x == id {
                            *x = new_id;
                        }
                    }
                }
                // (And its grants' fixed arguments, per object: 400.7b's inherited grants.)
                for g in &mut e.grant_args {
                    if g.2 == id {
                        g.2 = new_id;
                    }
                }
            }
        }
        // 701.37b: designations end as the object leaves (400.7).
        self.core.designations.retain(|(x, ..)| *x != id);
        // 702.143c: a spell cast from a foretold card is a foretold spell; the card's entry goes.
        if old.zone == Zone::Exile
            && let Some(i) = self.core.foretold.iter().position(|(x, _)| *x == id)
        {
            let (_, t) = self.core.foretold.remove(i);
            if to == Zone::Stack {
                self.core.foretold.push((new_id, t));
            }
        }
        if old.zone == Zone::Stack {
            self.core.foretold.retain(|(x, _)| *x != id);
        }
        // 118.9: the named alternative cost it was cast with stays known on the permanent.
        if spell_to_permanent && let Some(l) = via {
            self.core.cast_via.push((new_id, l));
        }
        // 118.9: and what that cost was paid with.
        if spell_to_permanent {
            self.core.paid_with.extend(paid_with.into_iter().map(|p| (new_id, p)));
        }
        // 601.2b: and the optional additional costs paid ("if it was bargained", offspring).
        if spell_to_permanent {
            for l in optional {
                self.core.cast_via.push((new_id, l));
            }
        }
        // 601.2h: so does the mana spent to cast it.
        if spell_to_permanent && spent != [0; 6] {
            self.core.spent_perm.push((new_id, spent));
        }
        if spell_to_permanent && !spent_from.is_empty() {
            self.core.spent_from_perm.push((new_id, spent_from));
        }
        let owner = old.owner.0 as usize;
        let list = match to {
            Zone::Library => &mut self.core.players[owner].library,
            Zone::Hand => &mut self.core.players[owner].hand,
            Zone::Graveyard => &mut self.core.players[owner].graveyard,
            Zone::Battlefield => &mut self.core.battlefield,
            Zone::Exile => &mut self.core.exile,
            Zone::Stack => &mut self.core.stack,
            Zone::Command => &mut self.core.command,
            Zone::Staging => &mut self.core.staging,
        };
        match position {
            Position::Top => list.push(new_id),
            Position::Bottom => list.insert(0, new_id),
            // (The top is the end of the list.)
            Position::FromTop(n) => list.insert(list.len().saturating_sub(usize::from(n.max(1)) - 1), new_id),
        }
        Ok(new_id)
    }
}
