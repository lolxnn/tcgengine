//! Applying one event to the state (v0.5 §5.3.4: every write is an event): every event kind's effect on objects, zones, players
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
        let mut visibility = Visibility::Public;
        // Who sees which card moved, when not everyone does (its owner, between hidden zones).
        let mut hidden_move: Option<PlayerSet> = None;
        let max = self.limits.max_magnitude;
        // 122.6: an event that names an object moved earlier in its own batch acts on what it
        // became (the move's companions: counters, attachment, face, Room door, attack).
        let same_batch = Why::SameBatch(Batch::Id(env.batch));
        match &mut env.event {
            // 103.1: the engine's agreed method is random.
            Event::ChooserDetermined { player } => {
                *player = PlayerId(self.core.rng.below(u64::from(self.players())) as u8)
            }
            Event::StartingPlayer { player } => {
                self.core.starting = Some(*player);
                self.core.active = *player;
            }
            Event::Shuffle { player } => {
                let p = &mut self.core.players[player.0 as usize];
                self.core.rng.shuffle(&mut p.library);
                for id in p.library.clone() {
                    if let Some(o) = self.core.objects.get_mut(id.0) {
                        o.known_to = PlayerSet::EMPTY; // library order is never known (P8)
                    }
                }
            }
            Event::Draw { player, card } => {
                let pl = &mut self.core.players[player.0 as usize];
                match pl.library.last().copied() {
                    None => pl.drew_from_empty = true,
                    Some(top) => {
                        let new = self.relocate(top, Zone::Hand, Position::Top, false, None)?;
                        *card = Some(new);
                        self.core.drawn_this_turn.push(new);
                        visibility = Visibility::Private {
                            to: PlayerSet::only(*player),
                            redacted: alloc::boxed::Box::new(Event::Draw { player: *player, card: None }),
                        };
                    }
                }
            }
            Event::Move { object, card, from, to, position, tapped, controller, new } => {
                let o = self.core.objects.get(object.0).expect("proposed move of a live object");
                // 610.3: a linked object that moves is no longer linked; nor is a leaving source's.
                let gone = *object;
                self.core.links.retain(|(_, x, _)| *x != gone);
                // 702.99c: encoded only while the card stays in exile and the creature on the battlefield.
                self.core.encoded.retain(|&(c, on)| c != gone && on != gone);
                *card = Some(o.card);
                *from = o.zone;
                // 716.3d: an Adventure that resolves is exiled, and its controller may cast it.
                let adventure = (*from == Zone::Stack
                    && *to == Zone::Exile
                    && env.cause == Cause::Resolve
                    && self.stack_data(*object).is_some_and(|d| d.adventure))
                .then_some(o.controller);
                let gone_from_exile = *from == Zone::Exile;
                // 406.3: what was face down in exile and goes to a hidden zone was never shown.
                let unseen = (gone_from_exile && o.face_down && !to.is_public()).then_some(o.known_to);
                // 903.8: a commander cast from the command zone: its tax, and one more cast.
                let commander_cast = (*from == Zone::Command && *to == Zone::Stack && env.cause == Cause::Cast)
                    .then_some(o.instance)
                    .filter(|i| self.core.commanders.iter().any(|(x, _)| x == i));
                let moved = self.relocate(*object, *to, *position, *tapped, *controller)?;
                if let Some(p) = adventure {
                    self.core.adventures.push((moved, p));
                }
                if let Some(i) = commander_cast {
                    let n = match self.core.commander_casts.iter_mut().find(|(x, _)| *x == i) {
                        Some((_, n)) => {
                            *n += 1;
                            *n - 1
                        }
                        None => {
                            self.core.commander_casts.push((i, 1));
                            0
                        }
                    };
                    self.stack_data_mut(moved).tax = 2 * n;
                }
                if gone_from_exile {
                    self.core.adventures.retain(|(x, _)| x != object);
                }
                self.core.commander_stays.retain(|x| x != object);
                *new = Some(moved);
                self.core.successors.push((*object, moved));
                // 712.11a: put onto the battlefield transformed (a card with a back face only).
                if self.core.enter_transformed.contains(object) {
                    self.core.enter_transformed.retain(|x| x != object);
                    if *to == Zone::Battlefield
                        && db.def(*card.as_ref().expect("set above")).back.is_some()
                        && let Some(n) = self.core.objects.get_mut(moved.0)
                    {
                        n.transformed = true;
                    }
                }
                // 702.167c: returned by a craft ability, the permanent was crafted with the materials.
                if let Some(i) = self.core.crafting.iter().position(|(x, _)| x == object) {
                    let (_, materials) = self.core.crafting.remove(i);
                    if *to == Zone::Battlefield {
                        self.core.crafted_with.extend(materials.into_iter().map(|m| (moved, m)));
                    }
                }
                // 614.12a: what was chosen or set up as it entered belongs to the permanent.
                let old = *object;
                if *to == Zone::Battlefield {
                    // … a delayed trigger its own ability set up too ("sacrifice the permanent this
                    // spell becomes", 702.152a).
                    for d in self.core.delayed.iter_mut().filter(|d| d.source == old) {
                        d.source = moved;
                        for v in d.env.iter_mut().filter(|v| **v == Value::Object(old)) {
                            *v = Value::Object(moved);
                        }
                    }
                    for m in &mut self.core.memory {
                        if m.0 == old {
                            m.0 = moved;
                        }
                    }
                    // What it linked as it entered (607) stays linked to the permanent.
                    for l in &mut self.core.links {
                        if l.0 == old {
                            l.0 = moved;
                        }
                    }
                    // 613.7b: an effect that begins as the permanent enters is later than the
                    // permanent's own abilities. (Copy effects keep their order, 707.9e.)
                    let copies = |e: &RecordedEffect| {
                        e.rules.iter().any(|r| {
                            matches!(r, tcg_ir::Rule::Affect { mods, .. }
                                if mods.iter().any(|m| matches!(m, tcg_ir::Mod::CopyOf(..))))
                        })
                    };
                    let later = self.core.effects.iter().any(|e| e.follows == Some(old) && !copies(e));
                    let began = if later { self.timestamp() } else { 0 };
                    for e in &mut self.core.effects {
                        // Created as it entered, by another source (Essence of the Wild): the
                        // effect still applies to the permanent it became.
                        if e.follows == Some(old) {
                            if !copies(e) {
                                e.timestamp = began;
                            }
                            e.follows = Some(moved);
                            for set in &mut e.sets {
                                for x in set.iter_mut() {
                                    if *x == old {
                                        *x = moved;
                                    }
                                }
                            }
                            for g in &mut e.grant_args {
                                if g.2 == old {
                                    g.2 = moved;
                                }
                            }
                        }
                        if e.ctx.this == old {
                            e.ctx.this = moved;
                            for set in &mut e.sets {
                                for x in set.iter_mut() {
                                    if *x == old {
                                        *x = moved;
                                    }
                                }
                            }
                        }
                    }
                } else {
                    self.core.memory.retain(|(o, _)| *o != old);
                }
                // 400.7: the new object remembers no mode its abilities chose (Silent Hallcreeper's ruling).
                self.core.modes_chosen.retain(|(o, ..)| *o != old);
                let owner = self.core.objects.get(moved.0).map(|o| o.owner).unwrap_or(PlayerId(0));
                // 305.2: the land play counts for the player who played it (its controller now).
                if let Cause::PlayLand = env.cause {
                    let player = self.core.objects.get(moved.0).map_or(owner, |o| o.controller);
                    self.core.players[player.0 as usize].lands_played += 1;
                }
                // 708.5: a card that stays face down (cast or put onto the battlefield face down) is
                // known only to whom it was; the others see the move without the card.
                let down = self.core.objects.get(moved.0).is_some_and(|o| o.face_down);
                if (!from.is_public() && !to.is_public()) || down {
                    hidden_move = Some(PlayerSet::only(owner));
                } else if let Some(knew) = unseen {
                    // In a hand, its owner sees it.
                    let sees = if *to == Zone::Hand { PlayerSet::only(owner) } else { PlayerSet::EMPTY };
                    hidden_move = Some(PlayerSet(knew.0 | sees.0));
                }
            }
            Event::Mulligan { player, count } => self.core.players[player.0 as usize].mulligans = *count,
            Event::Tap { object } => self.object_mut(*object).tapped = true,
            Event::Untap { object } => self.object_mut(*object).tapped = false,
            Event::Damage { source, to, amount, combat, deathtouch, wither, infect, .. } => {
                // 903.10a: combat damage a commander deals to a player, kept per physical card.
                if let DamageTarget::Player(p) = to
                    && *combat
                    && *amount > 0
                    && let Some(i) = self.core.objects.get(source.0).map(|o| o.instance)
                    && self.core.commanders.iter().any(|(x, _)| *x == i)
                {
                    match self.core.commander_damage.iter_mut().find(|(x, q, _)| *x == i && q == p) {
                        Some((_, _, n)) => *n = n.saturating_add(*amount),
                        None => self.core.commander_damage.push((i, *p, *amount)),
                    }
                }
                if let DamageTarget::Object(o) = to
                    && *amount > 0
                {
                    self.core.damage_history.push((*source, *o));
                }
                // 120.3e; damage to a player causes its result event, proposed in the same batch.
                if let DamageTarget::Player(p) = to
                    && !self.core.damaged_players.contains(p)
                {
                    self.core.damaged_players.push(*p);
                }
                if let DamageTarget::Object(o) = to
                    && let Some(obj) = self.core.objects.get_mut(o.0)
                {
                    // 120.3d, 702.90c: from a source with wither or infect it isn't marked (its
                    // result is -1/-1 counters, a result event).
                    if !(*wither || *infect) {
                        obj.damage = obj.damage.saturating_add(*amount);
                    }
                    obj.deathtouched |= *deathtouch && *amount > 0;
                    if i64::from(obj.damage) > max {
                        return Err(Limit::Magnitude);
                    }
                }
            }
            Event::LifeLoss { player, amount } => {
                let p = &mut self.core.players[player.0 as usize];
                p.life -= i64::from(*amount);
                if p.life.abs() > max {
                    return Err(Limit::Magnitude);
                }
            }
            Event::LifeGain { player, amount } => {
                let p = &mut self.core.players[player.0 as usize];
                p.life += i64::from(*amount);
                if p.life.abs() > max {
                    return Err(Limit::Magnitude);
                }
            }
            Event::DamageRemoved { object } => {
                let o = self.object_mut(*object);
                o.damage = 0;
                o.deathtouched = false;
            }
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
            Event::AddMana { player, color, amount, source, only, until } => {
                let mana = &mut self.core.players[player.0 as usize].mana;
                if mana.len() as i64 + i64::from(*amount) > max {
                    return Err(Limit::Magnitude);
                }
                let unit =
                    crate::state::ManaUnit { color: *color, source: source.clone(), only: only.clone(), until: *until };
                mana.extend(core::iter::repeat_n(unit, *amount as usize));
            }
            Event::SpendMana { player, unit } => {
                self.core.players[player.0 as usize].mana.remove(*unit as usize);
            }
            Event::PoolEmptied { player, kept } => {
                let p = &mut self.core.players[player.0 as usize];
                let mut i = 0;
                p.mana.retain(|_| {
                    i += 1;
                    kept.contains(&(i - 1))
                });
            }
            Event::AbilityOnStack { source, card, ability, controller, object, program, created } => {
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                let ts = self.timestamp();
                let all = PlayerSet::all(self.players());
                let id = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            card: *card,
                            instance: NO_INSTANCE,
                            owner: *controller,
                            controller: *controller,
                            zone: Zone::Stack,
                            tapped: false,
                            damage: 0,
                            timestamp: ts,
                            control_turn: self.core.turn_number,
                            attached: None,
                            counters: Vec::new(),
                            token: false,
                            emblem: false,
                            deathtouched: false,
                            face_down: false,
                            down_as: crate::state::FaceDown::Plain,
                            transformed: false,
                            transformed_at: 0,
                            prototyped: false,
                            bestowed: false,
                            base_pt: None,
                            attached_player: None,
                            known_to: all,
                        })
                        .ok_or(Limit::Objects)?,
                );
                self.core.stack.push(id);
                self.core.stack_data.push((
                    id,
                    StackData {
                        ability: Some((*source, *ability)),
                        program: program.clone(),
                        created: *created,
                        ..StackData::default()
                    },
                ));
                *object = Some(id);
            }
            Event::AbilityRemoved { object } => {
                self.core.stack.retain(|x| x != object);
                self.core.stack_data.retain(|(x, _)| x != object);
                self.core.objects.remove(object.0);
            }
            // 707.10: the copy has the original's characteristics and choices (S14); it isn't a
            // card (a token-like object that ceases to exist off the stack, 704.5e).
            Event::CopySpell { original, controller, object } => {
                // 113.7a: a spell that has left the stack is copied as it last existed there.
                let gone = self.core.objects.get(original.0).is_none();
                let last = self.core.lki.iter().rev().find(|(id, _)| id == original).and_then(|(_, l)| l.spell.clone());
                let (o, lki_data) = match (self.core.objects.get(original.0).cloned(), last) {
                    (Some(o), _) if !gone => (o, None),
                    (_, Some(b)) => (b.0, Some(b.1)),
                    _ => return Ok(()),
                };
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                let ts = self.timestamp();
                // 707.10: a copy of an activated or triggered ability is an ability too (113.1c), not a spell:
                // like the original, it has no card instance.
                let instance = if o.instance == crate::state::NO_INSTANCE {
                    crate::state::NO_INSTANCE
                } else {
                    self.core.next_instance += 1;
                    self.core.next_instance - 1
                };
                let id = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            instance,
                            controller: *controller,
                            owner: *controller,
                            timestamp: ts,
                            token: true,
                            emblem: false,
                            deathtouched: false,
                            face_down: false,
                            down_as: crate::state::FaceDown::Plain,
                            // 707.10g: a copy of a spell with its back face up has its back face up;
                            // 719.3c: a copy of a prototyped spell is prototyped.
                            transformed: o.transformed,
                            transformed_at: 0,
                            prototyped: o.prototyped,
                            // 702.103c: a copy of a bestowed Aura spell is bestowed.
                            bestowed: o.bestowed,
                            base_pt: None,
                            attached_player: None,
                            ..o
                        })
                        .ok_or(Limit::Objects)?,
                );
                let data = lki_data.or_else(|| self.stack_data(*original).cloned()).unwrap_or_default();
                self.core.stack.push(id);
                self.core.stack_data.push((
                    id,
                    StackData {
                        flashback: false,
                        under: None,
                        // 707.10: a copy isn't cast: no mana was spent on it.
                        spent: [0; 6],
                        spent_from: Vec::new(),
                        ..data
                    },
                ));
                *object = Some(id);
            }
            Event::BecameTarget { object, slot, target } => {
                let d = self.stack_data_mut(*object);
                let i = *slot as usize;
                if d.targets.len() <= i {
                    d.targets.resize(i + 1, None);
                }
                d.targets[i] = Some(*target);
            }
            // 118.9: what a part of the alternative cost was paid with, recorded on the spell.
            Event::Bound { object, slot, value } if *slot == tcg_ir::Bind::ALT.0 => {
                let d = self.stack_data_mut(*object);
                d.paid_with.extend(value.objects());
            }
            Event::Bound { object, slot, value } => {
                let d = self.stack_data_mut(*object);
                let i = *slot as usize;
                if d.env.len() <= i {
                    d.env.resize(i + 1, Value::None);
                }
                d.env[i] = value.clone();
            }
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
            Event::RandomObjects { among, count, chosen } => {
                let mut pool = among.clone();
                chosen.clear();
                while chosen.len() < *count as usize && !pool.is_empty() {
                    let i = self.core.rng.below(pool.len() as u64) as usize;
                    chosen.push(pool.remove(i));
                }
                // 701.24a, 406.3: an order or a choice among hidden cards is no one's to see (a random
                // discard shows its card as it is discarded).
                let hidden =
                    |o: &ObjectId| self.core.objects.get(o.0).is_some_and(|x| !x.zone.is_public() || x.face_down);
                if among.iter().any(hidden) {
                    let redacted = Event::RandomObjects { among: among.clone(), count: *count, chosen: Vec::new() };
                    visibility =
                        Visibility::Private { to: PlayerSet::EMPTY, redacted: alloc::boxed::Box::new(redacted) };
                }
            }
            Event::RandomPlayer { among, chosen } => {
                if !among.is_empty() {
                    *chosen = Some(among[self.core.rng.below(among.len() as u64) as usize]);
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
            Event::Reveal { objects, to } => {
                for o in objects {
                    if let Some(x) = self.core.objects.get_mut(o.0) {
                        x.known_to = PlayerSet(x.known_to.0 | to.0);
                    }
                }
            }
            Event::Link { source, object, auto } => self.core.links.push((*source, *object, *auto)),
            // 702.99b: the card exiled by the move it accompanies (or already in exile).
            Event::Encode { card, on } => {
                let id = if self.core.objects.get(card.0).is_some() {
                    *card
                } else {
                    self.follow(*card, same_batch).unwrap_or(*card)
                };
                let zone = |o: ObjectId| self.core.objects.get(o.0).map(|x| x.zone);
                if zone(id) == Some(Zone::Exile) && zone(*on) == Some(Zone::Battlefield) {
                    self.core.encoded.retain(|(c, _)| *c != id);
                    self.core.encoded.push((id, *on));
                }
            }
            // 702.26b: treated as though it doesn't exist; no zone change.
            // 725.1a: abilities that triggered before the process began and aren't on the stack yet
            // cease to exist (those its own events trigger are found after this batch, 725.1f).
            Event::EndTurn => {
                self.core.triggers.clear();
                // 500.8: the phases added after this one don't happen either (725.1c).
                self.core.added_phases.clear();
                self.core.ending = true;
            }
            Event::CoinFlip { won, .. } => *won = Some(self.core.rng.below(2) == 0),
            Event::DieRoll { sides, result, .. } => {
                *result = (*sides > 0).then(|| 1 + self.core.rng.below(u64::from(*sides)) as u32);
            }
            // 724.1a: a later effect overwrites an earlier one that hasn't started.
            Event::ControlPlayer { player, controller } => {
                self.core.player_control.retain(|(p, _, t)| !(*p == *player && t.is_none()));
                self.core.player_control.push((*player, *controller, None));
            }
            Event::PhaseOut { object, with } => {
                self.core.battlefield.retain(|x| x != object);
                self.core.phased.push(*object);
                // 506.4, 702.26b
                self.remove_from_combat(*object);
                if let Some(host) = with {
                    self.core.phased_with.push((*object, *host));
                }
            }
            Event::PhaseIn { object } => {
                self.core.phased.retain(|x| x != object);
                self.core.phased_with.retain(|(x, _)| x != object);
                self.core.battlefield.push(*object);
            }
            // 406.3: face down, known only to `known`; 708.8-style: face up, known to everyone.
            Event::TurnFace { object, down, known, how } => {
                // The card itself, or what it became if it moved earlier in this batch (122.6-style).
                let id = if self.core.objects.get(object.0).is_some() {
                    Some(*object)
                } else {
                    self.follow(*object, same_batch)
                };
                let all = PlayerSet::all(self.players());
                if let Some(id) = id {
                    let o = self.object_mut(id);
                    // 708.2b: a face-down permanent can't be turned face down again.
                    if !(*down && o.face_down && o.zone == Zone::Battlefield) {
                        o.down_as = if *down { *how } else { crate::state::FaceDown::Plain };
                    }
                    // 613.7f: a permanent that turns face up or face down gets a new timestamp.
                    let turned = o.zone == Zone::Battlefield && o.face_down != *down;
                    o.face_down = *down;
                    // Face up in a hidden zone (a manifest that didn't happen, 701.40f): known to whom
                    // `known` says, as before it was turned face down.
                    o.known_to = if *down || !o.zone.is_public() { *known } else { all };
                    if turned {
                        let ts = self.timestamp();
                        self.object_mut(id).timestamp = ts;
                    }
                    // 406.3: exiled face down from a hidden zone: the move that brought it there, earlier
                    // in this batch, shows the card only to those who may know it.
                    if *down && self.object_mut(id).zone == Zone::Exile {
                        let batch = env.batch;
                        let (known, moved) = (*known, id);
                        if let Some(e) = self.log.iter_mut().rev().take_while(|e| e.env.batch == batch).find(
                            |e| matches!(&e.env.event, Event::Move { new: Some(n), from, .. } if *n == moved && !from.is_public()),
                        ) {
                            e.visibility = without_card(&e.env.event, known);
                        }
                    }
                }
            }
            // 701.27a, 701.27c, 613.7g: the other face up, the same object, a new timestamp.
            Event::Transform { object } => {
                let ts = self.timestamp();
                let o = self.object_mut(*object);
                o.transformed = !o.transformed;
                o.timestamp = ts;
                o.transformed_at = ts;
            }
            // (A companion of an Aura's move names the object it was: 303.4f.)
            Event::Attach { object, to, .. } => {
                let id = if self.core.objects.get(object.0).is_some() {
                    *object
                } else {
                    self.follow(*object, same_batch).unwrap_or(*object)
                };
                // (Replaced, the move it accompanies may have ended elsewhere.)
                // 701.3c, 613.7e: to a different object, with a new timestamp.
                let ts = self.timestamp();
                if let Some(o) = self.core.objects.get_mut(id.0).filter(|o| o.zone == Zone::Battlefield)
                    && o.attached != Some(*to)
                {
                    o.attached = Some(*to);
                    o.attached_player = None;
                    o.timestamp = ts;
                }
            }
            // 303.4, 613.7e: attached to a player, with a new timestamp.
            Event::AttachPlayer { object, to } => {
                let ts = self.timestamp();
                let id = if self.core.objects.get(object.0).is_some() {
                    *object
                } else {
                    self.follow(*object, same_batch).unwrap_or(*object)
                };
                if let Some(o) = self.core.objects.get_mut(id.0).filter(|o| o.zone == Zone::Battlefield) {
                    o.attached_player = Some(*to);
                    o.attached = None;
                    o.timestamp = ts;
                }
            }
            Event::Unattach { object, .. } => {
                let o = self.object_mut(*object);
                o.attached = None;
                // 702.103f: a bestowed Aura that becomes unattached ceases to be bestowed.
                o.bestowed = false;
            }
            Event::ChooseX { object, x } => self.stack_data_mut(*object).x = *x,
            Event::LoyaltyActivated { object } => self.core.loyalty_used.push(*object),
            Event::RemoveCounters { object, kind, amount } => {
                if let Some(o) = self.core.objects.get_mut(object.0) {
                    // 122.1: no more than are there: the event is what was removed (damage to a
                    // planeswalker, 120.3c; two sources' at once).
                    let mut removed = 0;
                    if let Some((_, n)) = o.counters.iter_mut().find(|(k, _)| k == kind) {
                        removed = (*n).min(*amount);
                        *n -= removed;
                    }
                    o.counters.retain(|(_, n)| *n > 0);
                    if let Event::RemoveCounters { amount, .. } = &mut env.event {
                        *amount = removed;
                    }
                }
            }
            Event::Flashback { object } => self.stack_data_mut(*object).flashback = true,
            Event::ModesChosen { source, ability, modes } => {
                let turn = self.core.turn_number;
                self.core.modes_chosen.push((*source, *ability, turn, *modes));
            }
            Event::PermissionUsed { source, rule } => {
                let turn = self.core.turn_number;
                self.core.permissions_used.retain(|x| x.2 == turn);
                self.core.permissions_used.push((*source, *rule, turn));
            }
            Event::Adventure { object } => self.stack_data_mut(*object).adventure = true,
            Event::CastVia { object, label } => self.stack_data_mut(*object).via = Some(label.clone()),
            Event::CastUnder { object, label } => self.stack_data_mut(*object).under = Some(label.clone()),
            Event::ManaSpentOn { object, color, source } => {
                let d = self.stack_data_mut(*object);
                d.spent[usize::from(*color).min(5)] = d.spent[usize::from(*color).min(5)].saturating_add(1);
                if let Some(s) = source {
                    d.spent_from.push((*color, s.clone()));
                }
            }
            Event::Bestowed { object, on } => self.object_mut(*object).bestowed = *on,
            Event::Prototyped { object } => self.object_mut(*object).prototyped = true,
            // 707.12: a copy of a card, created in exile under its controller (token-like: it
            // ceases to exist there unless it is cast, 704.5e).
            Event::CopyCard { card, controller, copy } => {
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                let ts = self.timestamp();
                let instance = self.core.next_instance;
                self.core.next_instance += 1;
                let all = PlayerSet::all(self.players());
                let c = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            card: *card,
                            instance,
                            owner: *controller,
                            controller: *controller,
                            zone: Zone::Exile,
                            tapped: false,
                            damage: 0,
                            timestamp: ts,
                            control_turn: self.core.turn_number,
                            attached: None,
                            counters: Vec::new(),
                            token: true,
                            emblem: false,
                            deathtouched: false,
                            face_down: false,
                            down_as: crate::state::FaceDown::Plain,
                            transformed: false,
                            transformed_at: 0,
                            prototyped: false,
                            bestowed: false,
                            base_pt: None,
                            attached_player: None,
                            known_to: all,
                        })
                        .ok_or(Limit::Objects)?,
                );
                self.core.exile.push(c);
                *copy = Some(c);
            }
            // 723.3a: not twice; 723.3c: the copy in exile, its controller's (a copy of a card:
            // token-like, it ceases to exist once the permanent leaves or is unprepared).
            Event::Prepare { object, face, copy } => {
                let id = if self.core.objects.get(object.0).is_some() {
                    Some(*object)
                } else {
                    self.follow(*object, same_batch)
                };
                let Some(id) = id.filter(|i| !self.core.prepared.contains(i)) else { return Ok(()) };
                let Some(perm) = self.core.objects.get(id.0).cloned() else { return Ok(()) };
                if perm.zone != Zone::Battlefield {
                    return Ok(());
                }
                if self.core.objects.len() >= self.limits.max_objects {
                    return Err(Limit::Objects);
                }
                self.core.prepared.push(id);
                let ts = self.timestamp();
                let instance = self.core.next_instance;
                self.core.next_instance += 1;
                let all = PlayerSet::all(self.players());
                let c = ObjectId(
                    self.core
                        .objects
                        .insert(Object {
                            card: *face,
                            instance,
                            owner: perm.controller,
                            controller: perm.controller,
                            zone: Zone::Exile,
                            tapped: false,
                            damage: 0,
                            timestamp: ts,
                            control_turn: self.core.turn_number,
                            attached: None,
                            counters: Vec::new(),
                            token: true,
                            emblem: false,
                            deathtouched: false,
                            face_down: false,
                            down_as: crate::state::FaceDown::Plain,
                            transformed: false,
                            transformed_at: 0,
                            prototyped: false,
                            bestowed: false,
                            base_pt: None,
                            attached_player: None,
                            known_to: all,
                        })
                        .ok_or(Limit::Objects)?,
                );
                self.core.exile.push(c);
                self.core.prepare_copies.push((c, id));
                *copy = Some(c);
            }
            Event::Unprepare { object } => self.core.prepared.retain(|o| o != object),
            Event::Pair { a, b, controller } => self.core.pairs.push((*a, *b, *controller)),
            Event::Plot { object } => {
                let turn = self.turn_number();
                if self.object(*object).is_some_and(|o| o.zone == Zone::Exile)
                    && !self.core.plotted.iter().any(|(x, _)| x == object)
                {
                    self.core.plotted.push((*object, turn));
                }
            }
            Event::Warp { object } => {
                let turn = self.turn_number();
                if self.object(*object).is_some_and(|o| o.zone == Zone::Exile) {
                    self.core.warped.push((*object, turn));
                }
            }
            Event::Foretell { object } => {
                let turn = self.turn_number();
                if self.object(*object).is_some_and(|o| o.zone == Zone::Exile)
                    && !self.core.foretold.iter().any(|(x, _)| x == object)
                {
                    self.core.foretold.push((*object, turn));
                }
            }
            Event::Designate { object, name, value } => {
                let there = self.core.objects.get(object.0).is_some();
                let d = &mut self.core.designations;
                d.retain(|(o, n, _)| !(o == object && n == name));
                if there && let Some(v) = value {
                    d.push((*object, name.clone(), *v));
                    d.sort();
                }
            }
            Event::Saddle { object, by } => {
                if !self.core.saddled.contains(object) {
                    self.core.saddled.push(*object);
                }
                for c in by {
                    if !self.core.saddlers.contains(&(*object, *c)) {
                        self.core.saddlers.push((*object, *c));
                    }
                }
            }
            // Read from the log (its triggers).
            Event::KeywordAction { .. } | Event::ExcessDamage { .. } => {}
            // (A companion of the move onto the battlefield names the spell it was: 709.5d.)
            Event::Unlock { object, half, .. } => {
                let id = if self.core.objects.get(object.0).is_some() {
                    *object
                } else {
                    self.follow(*object, same_batch).unwrap_or(*object)
                };
                let bit = 1u8 << *half;
                match self.core.unlocked.iter_mut().find(|(x, _)| *x == id) {
                    Some((_, b)) => *b |= bit,
                    None => self.core.unlocked.push((id, bit)),
                }
            }
            Event::Unpair { a } => self.core.pairs.retain(|(x, y, _)| x != a && y != a),
            Event::Half { object, half } => self.stack_data_mut(*object).half = *half,
            Event::CommanderStays { object } => self.core.commander_stays.push(*object),
            // Read from the log (`Game::kicked`).
            Event::Kicked { .. } => {}
            Event::OptionalCost { object, label } => self.stack_data_mut(*object).optional.push(label.clone()),
            Event::CityBlessing { player } => {
                if !self.core.blessed.contains(player) {
                    self.core.blessed.push(*player);
                }
            }
            Event::BecameMonarch { player } => self.core.monarch = Some(*player),
            Event::DayNight { to, .. } => self.core.day_night = Some(*to),
            Event::ExtraTurn { player } => self.core.extra_turns.push(*player),
            Event::WillBeCrafted { object, materials } => {
                self.core.crafting.retain(|(x, _)| x != object);
                self.core.crafting.push((*object, materials.clone()));
            }
            // It shows its back face from now (the move onto the battlefield follows): 614.12.
            Event::WillEnterTransformed { object } => {
                self.core.enter_transformed.push(*object);
                let back = self.core.objects.get(object.0).is_some_and(|o| db.def(o.card).back.is_some());
                if back && let Some(o) = self.core.objects.get_mut(object.0) {
                    o.transformed = true;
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
            Event::Remember { object, value } => {
                self.core.memory.retain(|(o, _)| o != object);
                self.core.memory.push((*object, value.clone()));
            }
            // 701.38a: a vote is made known; the vote's record is the program's.
            Event::Voted { .. } => {}
            // 122.1: counters on a player.
            Event::PutPlayerCounters { player, kind, amount, .. } => {
                let max = self.limits.max_magnitude as u32;
                let p = &mut self.core.players[player.0 as usize];
                match p.counters.iter_mut().find(|(k, _)| k == kind) {
                    Some((_, n)) => *n = n.saturating_add(*amount).min(max),
                    None => {
                        p.counters.push((kind.clone(), *amount));
                        p.counters.sort();
                    }
                }
            }
            // 122.1, 107.14: counters removed from a player; none left of a kind drops the kind.
            Event::RemovePlayerCounters { player, kind, amount } => {
                let p = &mut self.core.players[player.0 as usize];
                if let Some(i) = p.counters.iter().position(|(k, _)| k == kind) {
                    p.counters[i].1 = p.counters[i].1.saturating_sub(*amount);
                    if p.counters[i].1 == 0 {
                        p.counters.remove(i);
                    }
                }
            }
            // 122.6: counters put on an object entering in the same batch go on what it became.
            Event::PutCounters { object, kind, amount, .. } => {
                let id = if self.core.objects.get(object.0).is_some() {
                    Some(*object)
                } else {
                    self.follow(*object, same_batch)
                };
                if let Some(id) = id {
                    let max = self.limits.max_magnitude;
                    let o = self.object_mut(id);
                    match o.counters.iter_mut().find(|(k, _)| k == kind) {
                        Some((_, n)) => *n = n.saturating_add(*amount).min(max as u32),
                        None => {
                            o.counters.push((kind.clone(), *amount));
                            o.counters.sort();
                        }
                    }
                }
            }
            // 111.1: tokens enter the battlefield under that player's control.
            Event::CreateTokens { card, controller, count, pt, created, copy, plus, .. } => {
                // 707.8a: a copy of a double-faced permanent with its back face up.
                let transformed = copy.as_ref().is_some_and(|c| c.transformed);
                // 614.1a: those a replacement added follow, of their own definitions (no copy, no
                // power and toughness the effect set: Chatterfang's rulings).
                let kinds = core::iter::repeat_n((*card, *pt, transformed), *count as usize)
                    .chain(plus.iter().flat_map(|&(c, k)| core::iter::repeat_n((c, None, false), k as usize)));
                for (card, pt, transformed) in kinds {
                    if self.core.objects.len() >= self.limits.max_objects {
                        return Err(Limit::Objects);
                    }
                    let ts = self.timestamp();
                    let instance = self.core.next_instance;
                    self.core.next_instance += 1;
                    let id = ObjectId(
                        self.core
                            .objects
                            .insert(Object {
                                card,
                                instance,
                                owner: *controller,
                                controller: *controller,
                                // Created, not yet entered: the move from staging follows as its
                                // own batch (after_batch), carrying tapped and attacking.
                                zone: Zone::Staging,
                                tapped: false,
                                damage: 0,
                                timestamp: ts,
                                control_turn: self.core.turn_number,
                                attached: None,
                                counters: Vec::new(),
                                token: true,
                                emblem: false,
                                deathtouched: false,
                                face_down: false,
                                down_as: crate::state::FaceDown::Plain,
                                transformed,
                                transformed_at: 0,
                                prototyped: false,
                                bestowed: false,
                                base_pt: pt,
                                attached_player: None,
                                known_to: PlayerSet::all(self.players()),
                            })
                            .ok_or(Limit::Objects)?,
                    );
                    self.core.staging.push(id);
                    created.push(id);
                }
                // 707.2, 707.9: the copied values and the copy's exceptions (part of its copiable
                // values too, 707.9b), copy effects on the tokens from the moment they exist: the
                // copies only, not those a replacement added.
                let copies: Vec<ObjectId> = created.iter().take(*count as usize).copied().collect();
                if let Some(c) = copy.as_ref().filter(|_| !copies.is_empty()) {
                    let mut effects = c.except.clone();
                    if c.values.is_some() {
                        effects.insert(0, (Vec::new(), created[0], *controller, Vec::new(), None));
                    }
                    for (i, (mods, this, you, env, source_card)) in effects.into_iter().enumerate() {
                        let ts = self.timestamp();
                        self.core.next_effect += 1;
                        let eid = self.core.next_effect;
                        self.core.effects.push(RecordedEffect {
                            id: eid,
                            timestamp: ts,
                            ctx: Ctx { this, you, it: None },
                            duration: tcg_ir::Duration::Forever,
                            rules: alloc::vec![tcg_ir::Rule::Affect {
                                set: tcg_ir::Expr::This,
                                mods: alloc::vec![tcg_ir::Mod::CopyOf(tcg_ir::Expr::It, mods)],
                            }],
                            sets: alloc::vec![copies.clone()],
                            players: alloc::vec![Vec::new()],
                            started: false,
                            used: 0,
                            env,
                            x: 0,
                            grant_args: Vec::new(),
                            follows: None,
                            copied: if i == 0 { c.values.clone() } else { None },
                            source_card,
                        });
                    }
                }
            }
            // 114.1: an emblem in its owner's command zone.
            Event::CreateEmblem { card, controller, created } => {
                for _ in 0..1 {
                    if self.core.objects.len() >= self.limits.max_objects {
                        return Err(Limit::Objects);
                    }
                    let ts = self.timestamp();
                    let instance = self.core.next_instance;
                    self.core.next_instance += 1;
                    let id = ObjectId(
                        self.core
                            .objects
                            .insert(Object {
                                card: *card,
                                instance,
                                owner: *controller,
                                controller: *controller,
                                zone: Zone::Command,
                                tapped: false,
                                damage: 0,
                                timestamp: ts,
                                control_turn: self.core.turn_number,
                                attached: None,
                                counters: Vec::new(),
                                token: false,
                                emblem: true,
                                deathtouched: false,
                                face_down: false,
                                down_as: crate::state::FaceDown::Plain,
                                transformed: false,
                                transformed_at: 0,
                                prototyped: false,
                                bestowed: false,
                                base_pt: None,
                                attached_player: None,
                                known_to: PlayerSet::all(self.players()),
                            })
                            .ok_or(Limit::Objects)?,
                    );
                    self.core.command.push(id);
                    created.push(id);
                }
            }
            // 704.5d, 111.7: a token that left the battlefield ceases to exist.
            Event::CeaseToExist { object } => {
                if let Some(o) = self.core.objects.remove(object.0) {
                    let owner = o.owner.0 as usize;
                    let list = match o.zone {
                        Zone::Library => &mut self.core.players[owner].library,
                        Zone::Hand => &mut self.core.players[owner].hand,
                        Zone::Graveyard => &mut self.core.players[owner].graveyard,
                        Zone::Battlefield => &mut self.core.battlefield,
                        Zone::Exile => &mut self.core.exile,
                        Zone::Stack => &mut self.core.stack,
                        Zone::Command => &mut self.core.command,
                        Zone::Staging => &mut self.core.staging,
                    };
                    list.retain(|x| x != object);
                }
            }
            Event::ControlChanged { object, .. } => {
                // 302.6: control since the most recent turn began starts over.
                let turn = self.core.turn_number;
                if let Some(o) = self.core.objects.get_mut(object.0) {
                    o.control_turn = turn;
                }
                // 701.54a: a Ring-bearer is one until another player gains control of it.
                self.core.designations.retain(|(o, n, _)| !(o == object && n == "ring-bearer"));
                // 506.4: its controller changed.
                self.remove_from_combat(*object);
            }
            Event::WatchFailed { object } => self.stack_data_mut(*object).watch_failed = true,
            Event::TriggerStacked { index } => {
                self.core.triggers.remove(*index as usize);
            }
            // "Only once each turn": the activation is remembered for the turn.
            Event::Activated { ability } => {
                if let Some(a) = self.stack_data(*ability).and_then(|d| d.ability) {
                    self.core.activated.push(a);
                }
            }
            Event::ManaActivated { source, ability } => self.core.activated.push((*source, *ability)),
            Event::Cast { .. } | Event::RolledBack => {}
            Event::LoseGame { player, reason } => {
                let p = &mut self.core.players[player.0 as usize];
                p.lost = Some(*reason);
            }
            Event::GameOver { outcome } => self.core.outcome = Some(*outcome),
            Event::PlayerLeft { player } => {
                self.core.players[player.0 as usize].left = true;
                // 726.4: a successor, if any, becomes the monarch in the same batch, after this.
                if self.core.monarch == Some(*player) {
                    self.core.monarch = None;
                }
            }
            // 800.4a: out of the game, with no successor (outside the game is not a zone, 400.11).
            Event::LeftGame { object, card, from } => {
                let o = self.core.objects.get(object.0).expect("an object that leaves the game");
                *card = Some(o.card);
                *from = o.zone;
                let (owner, physical) = (o.owner, o.instance != NO_INSTANCE && !o.token && !o.emblem);
                let gone = *object;
                // 610.3: what it exiled until it leaves stays linked (it returns, 800.4a then
                // 610.3); links to it as the exiled object end.
                self.core.links.retain(|(_, x, _)| *x != gone);
                self.core.encoded.retain(|&(c, on)| c != gone && on != gone);
                self.core.memory.retain(|(x, _)| *x != gone);
                self.core.modes_chosen.retain(|(x, ..)| *x != gone);
                self.core.phased.retain(|&x| x != gone);
                // 702.26k: what phased out with it then phases in by itself.
                self.core.phased_with.retain(|&(x, host)| x != gone && host != gone);
                self.core.stack_data.retain(|(x, _)| *x != gone);
                let list = match *from {
                    Zone::Library => &mut self.core.players[owner.0 as usize].library,
                    Zone::Hand => &mut self.core.players[owner.0 as usize].hand,
                    Zone::Graveyard => &mut self.core.players[owner.0 as usize].graveyard,
                    Zone::Battlefield => &mut self.core.battlefield,
                    Zone::Exile => &mut self.core.exile,
                    Zone::Stack => &mut self.core.stack,
                    Zone::Command => &mut self.core.command,
                    Zone::Staging => &mut self.core.staging,
                };
                list.retain(|&x| x != gone);
                self.core.objects.remove(gone.0);
                if physical {
                    self.core.left_game += 1;
                }
                if !from.is_public() {
                    hidden_move = Some(PlayerSet::only(owner));
                }
            }
        }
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
