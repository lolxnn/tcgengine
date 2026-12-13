//! A trigger's event pattern against an event that happened (603.2): its `:when`, and what the shared matcher
//! (`crate::patterns`) reads for triggers: keyword actions, the zone a spell was cast from, draw steps.

use super::*;

/// An event read as a keyword or special action (`performs`, `acts`): its name, the player who
/// performed it, the object that did (or the card played), the other object involved, its number,
/// and (`play`) the zone the card came from with whether that zone is the player's own.
pub(crate) struct ActionEvent<'a> {
    pub(crate) action: &'a str,
    pub(crate) player: PlayerId,
    pub(crate) object: Option<ObjectId>,
    pub(crate) with: Option<ObjectId>,
    pub(crate) amount: Option<i64>,
    pub(crate) from: Option<(Zone, bool)>,
}
impl Game {
    /// 122.1i, 729.1: the active player, if these events begin their precombat main phase and they have
    /// one or more rad counters.
    pub(super) fn irradiated(&self, applied: &[(Cause, Event)]) -> Option<PlayerId> {
        let main = |e: &Event| matches!(e, Event::StepBegan { step: crate::state::Step::PrecombatMain });
        let p = self.state.active();
        let rad = self.state.player(p).counters.iter().any(|(k, n)| k == "rad" && *n > 0);
        (rad && applied.iter().any(|(_, e)| main(e))).then_some(p)
    }

    /// 702.95b, 702.95e: the creature `o` is paired with: both still creatures on the battlefield
    /// under the control of the player who paired them.
    pub(crate) fn paired_with(&self, o: ObjectId) -> Option<ObjectId> {
        self.paired_with_by(o, &|x| self.chars(x))
    }

    /// `paired_with` reading characteristics through `cv` (while they're being computed, the
    /// projection's view: found by XMage's SoulbondKeywordTest, a stolen creature's pair read
    /// its owner as controller and never applied).
    pub(crate) fn paired_with_by(
        &self,
        o: ObjectId,
        cv: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
    ) -> Option<ObjectId> {
        let (a, b, p) = *self.state.pairs().iter().find(|(a, b, _)| *a == o || *b == o)?;
        let ok = |x: ObjectId| {
            self.state.object(x).is_some_and(|y| y.zone == Zone::Battlefield)
                && cv(x).is_some_and(|c| c.is(tcg_ir::CardType::Creature) && c.controller == p)
        };
        (ok(a) && ok(b)).then_some(if a == o { b } else { a })
    }

    /// 601.2a: the zone a spell, or the spell this permanent was (400.7d), was cast from (the move that
    /// put it on the stack); `None` for a copy, which wasn't cast (707.10).
    /// 504.1: whether a draw by `player` is the first card they draw in their own draw step: it is
    /// their draw step, and no card they drew in it comes before `card` (`None`: a draw about to
    /// happen, as a replacement sees it).
    pub(crate) fn first_in_draw_step(&self, player: PlayerId, card: Option<ObjectId>) -> bool {
        if self.state.active() != player || self.state.step() != Some(crate::state::Step::Draw) {
            return false;
        }
        let log = self.state.log();
        let start = log.iter().rposition(|e| matches!(e.env.event, Event::StepBegan { .. })).map_or(0, |i| i + 1);
        log[start..]
            .iter()
            .filter(|e| !e.undone)
            .find_map(|e| match e.env.event {
                Event::Draw { player: q, card: Some(c) } if q == player => Some(Some(c) == card),
                _ => None,
            })
            .unwrap_or(card.is_none())
    }

    pub(crate) fn cast_zone(&self, id: ObjectId) -> Option<Zone> {
        // The log is searched backward: the permanent's arrival first, then its spell's.
        let mut spell = id;
        self.state.log().iter().rev().filter(|e| !e.undone).find_map(|e| match e.env.event {
            Event::Move { new: Some(n), from, to: Zone::Stack, .. } if n == spell => Some(from),
            Event::Move { object, new: Some(n), from: Zone::Stack, to: Zone::Battlefield, .. } if n == spell => {
                spell = object;
                None
            }
            _ => None,
        })
    }

    /// The keyword or special action an event is, for `performs` and `acts` patterns: the events
    /// the prelude and the kernel raise as `KeywordAction`, and those the kernel already raises for
    /// an action of their own (`last` reads an object as it last existed).
    pub(crate) fn action_event<'a>(
        &self,
        e: &'a Event,
        cause: Cause,
        last: &dyn Fn(ObjectId) -> Option<alloc::sync::Arc<Chars>>,
    ) -> Option<ActionEvent<'a>> {
        let controller = |o: ObjectId| last(o).map(|c| c.controller);
        let owner = |o: ObjectId| self.state.object(o).map(|x| x.owner).or_else(|| self.state.lki(o).map(|l| l.owner));
        let plain = |action: &'a str, player: PlayerId, object: Option<ObjectId>| ActionEvent {
            action,
            player,
            object,
            with: None,
            amount: None,
            from: None,
        };
        Some(match e {
            Event::KeywordAction { player, action, object, with } => {
                // An object that moved in the same batch (a card milled to pay a cost) is the one it became.
                let object = object.map(|o| {
                    if self.state.object(o).is_some() || self.state.lki(o).is_some() {
                        o
                    } else {
                        self.state.follow(o, Why::SameBatch(Batch::Of(e))).unwrap_or(o)
                    }
                });
                // 400.7j: the other object, moved by the action itself (the card an explore revealed, put
                // into a hand or a graveyard), is found where it went.
                let with = with.map(|w| {
                    if self.state.object(w).is_some() || self.state.lki(w).is_some() {
                        w
                    } else {
                        self.state.follow(w, Why::NewObjectForm).unwrap_or(w)
                    }
                });
                ActionEvent { with, ..plain(action.as_str(), *player, object) }
            }
            // Glossary "Play": to play a card is to play it as a land (305.1, 116.2a: the land, under
            // its controller's control) or to cast it as a spell (601.2i: the spell, its caster's).
            Event::Move { new: Some(n), from, to: Zone::Battlefield, .. } if cause == Cause::PlayLand => {
                let player = controller(*n)?;
                ActionEvent { from: Some((*from, owner(*n) == Some(player))), ..plain("play", player, Some(*n)) }
            }
            Event::Cast { spell } => {
                let player = controller(*spell)?;
                let from = self.cast_zone(*spell).map(|z| (z, owner(*spell) == Some(player)));
                ActionEvent { from, ..plain("play", player, Some(*spell)) }
            }
            // 701.27f: a permanent transforms (not a modal double-faced card turned over as it is
            // played or cast, 712.11, which isn't on the battlefield).
            Event::Transform { object } if cause != Cause::PlayLand => {
                let on = match self.state.object(*object) {
                    Some(x) => x.zone == Zone::Battlefield,
                    None => self.state.lki(*object).is_some_and(|l| l.zone == Zone::Battlefield),
                };
                if !on {
                    return None;
                }
                plain("transform", controller(*object)?, Some(*object))
            }
            // 701.3a: attached to a permanent (not to a player, 303.4).
            Event::Attach { object, to, .. } => {
                ActionEvent { with: Some(*to), ..plain("attach", controller(*object)?, Some(*object)) }
            }
            // 702.143a: the card is foretold by its owner.
            Event::Foretell { object } => plain("foretell", owner(*object)?, Some(*object)),
            // 706.2: one die, its result.
            Event::DieRoll { player, result: Some(r), .. } => {
                ActionEvent { amount: Some(i64::from(*r)), ..plain("roll-die", *player, None) }
            }
            // 705.2: only the player who flipped wins or loses the flip.
            Event::CoinFlip { player, won: Some(w) } => plain(if *w { "win-flip" } else { "lose-flip" }, *player, None),
            // 726.3
            Event::BecameMonarch { player } => plain("become-monarch", *player, None),
            _ => return None,
        })
    }

    /// Match a pattern against an applied event, binding its names into `env`; then its `:when`
    /// condition, judged now, as the event happens (603.2), with those names bound.
    pub(crate) fn trigger_matches(
        &self,
        p: &EventPattern,
        ctx: Ctx,
        env: &mut Vec<Value>,
        cause: Cause,
        e: &Event,
        seen: Seen,
    ) -> bool {
        self.pattern_matches(p, ctx, env, cause, e, crate::patterns::View::Applied(seen))
            && p.when.as_ref().is_none_or(|c| self.eval(ctx, env, c).truthy())
    }

    // ---------------------------------------------------------------------------------------
    // 603.3: putting triggered abilities on the stack

    /// How many events of this turn, up to and including the one at `upto` in the log, match a
    /// trigger pattern for this listener (`:nth`: "your second spell each turn"); objects that
    /// have since changed zones are read as they last existed.
    pub(super) fn nth_of_turn(
        &self,
        pattern: &EventPattern,
        opts: &TriggerOpts,
        ctx: Ctx,
        env: &[Value],
        upto: usize,
    ) -> u32 {
        let log = self.state.log();
        let start =
            log[..upto].iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
        // "Their second spell each turn", "an opponent loses life for the first time": counted for
        // each player, the one who acted or to whom it happened (found by conversion agents: Kraum
        // counted all opponents' spells together).
        let actor = |i: usize| -> Option<PlayerId> {
            match &log[i].env.event {
                Event::Draw { player, .. }
                | Event::LifeGain { player, .. }
                | Event::LifeLoss { player, .. }
                | Event::PutPlayerCounters { player, .. }
                | Event::CreateTokens { controller: player, .. } => Some(*player),
                Event::KeywordAction { player, .. } if pattern.object.is_none() => Some(*player),
                Event::Cast { spell } => log[..i].iter().rev().find_map(|e| match e.env.event {
                    Event::Move { new: Some(n), to: Zone::Stack, controller, .. } if n == *spell => controller,
                    _ => None,
                }),
                _ => None,
            }
        };
        let who = actor(upto);
        // 121.1: "the first card you draw each turn" is the first of all of them, whatever `:card` asks.
        let any_card = (pattern.kind == EventKind::Draw && pattern.object.is_some()).then(|| EventPattern {
            object: None,
            object_pred: None,
            ..pattern.clone()
        });
        let pattern = any_card.as_ref().unwrap_or(pattern);
        // 603.2c: simultaneous events are one time for "one or more", and for "is dealt damage"
        // (one event for each recipient, as `match_triggers` counts them).
        let per_recipient = pattern.kind == EventKind::Damage && pattern.source.is_none();
        let mut times: Vec<(crate::ids::BatchId, Option<DamageTarget>)> = Vec::new();
        let mut n = 0;
        for (i, e) in log.iter().enumerate().take(upto + 1).skip(start) {
            if actor(i) != who || self.count_turn_matches(pattern, ctx, env, i, i + 1) == 0 {
                continue;
            }
            let key = match &e.env.event {
                _ if opts.per_batch => Some((e.env.batch, None)),
                Event::Damage { to, .. } if per_recipient => Some((e.env.batch, Some(*to))),
                _ => None,
            };
            match key {
                Some(k) if times.contains(&k) => {}
                k => {
                    times.extend(k);
                    n += 1;
                }
            }
        }
        n
    }
}

/// The amount an event is about (counters, damage, life, mana, tokens), 1 for one of none.
pub(super) fn event_amount(e: &Event) -> i64 {
    match e {
        Event::PutCounters { amount, .. }
        | Event::PutPlayerCounters { amount, .. }
        | Event::RemoveCounters { amount, .. }
        | Event::Damage { amount, .. }
        | Event::LifeGain { amount, .. }
        | Event::LifeLoss { amount, .. }
        | Event::AddMana { amount, .. } => i64::from(*amount),
        Event::CreateTokens { count, plus, .. } => i64::from(crate::events::token_count(*count, plus)),
        _ => 1,
    }
}
