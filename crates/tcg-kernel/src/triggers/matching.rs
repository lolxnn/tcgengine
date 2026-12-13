//! Whether an event that happened matches an event pattern (603.2): the trigger side of pattern
//! matching (step 5 of the code-structure plan merges it with the replacement side).

use super::*;

/// A pattern's `:from`/`:to` set of zones (603.6): with none, every zone is in it.
pub(crate) fn zone_in_set(set: Option<&tcg_ir::ZoneSet>, z: Zone) -> bool {
    match set {
        None => true,
        Some(tcg_ir::ZoneSet::AnyOf(zs)) => zs.iter().any(|n| zone_of(*n) == z),
        Some(tcg_ir::ZoneSet::NoneOf(zs)) => !zs.iter().any(|n| zone_of(*n) == z),
    }
}
/// An event read as a keyword or special action (`performs`, `acts`): its name, the player who
/// performed it, the object that did (or the card played), the other object involved, its number,
/// and (`play`) the zone the card came from with whether that zone is the player's own.
pub(super) struct ActionEvent<'a> {
    pub(super) action: &'a str,
    pub(super) player: PlayerId,
    pub(super) object: Option<ObjectId>,
    pub(super) with: Option<ObjectId>,
    pub(super) amount: Option<i64>,
    pub(super) from: Option<(Zone, bool)>,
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
    pub(super) fn action_event<'a>(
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
        self.event_matches(p, ctx, env, cause, e, seen)
            && p.when.as_ref().is_none_or(|c| self.eval(ctx, env, c).truthy())
    }

    /// The event part of `trigger_matches`: kind, participants, predicates.
    pub(super) fn event_matches(
        &self,
        p: &EventPattern,
        ctx: Ctx,
        env: &mut Vec<Value>,
        cause: Cause,
        e: &Event,
        seen: Seen,
    ) -> bool {
        let (before, history) = match seen {
            Seen::Back(b) | Seen::Live(b) => (b, false),
            Seen::History(b) => (b, true),
        };
        let set = |env: &mut Vec<Value>, b: Option<tcg_ir::Bind>, v: Value| {
            if let Some(b) = b {
                if env.len() <= b.0 as usize {
                    env.resize(b.0 as usize + 1, Value::None);
                }
                env[b.0 as usize] = v;
            }
        };
        let player_ok = |env: &[Value], pl: PlayerId| match &p.players {
            None => true,
            Some(x) => self.eval(ctx, env, x).players().contains(&pl),
        };
        let pre = |o: ObjectId| match seen {
            Seen::Live(_) => self.chars(o).or_else(|| before.get(&o).cloned()),
            _ => before.get(&o).cloned().or_else(|| self.chars(o)),
        };
        // 608.2h: and one that had left before, as it last existed.
        let last = |o: ObjectId| pre(o).or_else(|| self.chars_or_lki(o));
        let now = |o: ObjectId| if history { pre(o) } else { self.chars(o) };
        match (p.kind, e) {
            (EventKind::KeywordAction, e) => {
                let Some(a) = self.action_event(e, cause, &last) else { return false };
                if p.action.as_deref().is_some_and(|x| x != a.action && !p.or_actions.iter().any(|o| o == a.action)) {
                    return false;
                }
                // `:from` (`play`): the zone the card was played from (601.2a, 305.1); a hand in a set
                // is the player's own, as on `casts`.
                if p.from.is_some() || p.from_set.is_some() {
                    let Some((zone, own)) = a.from else { return false };
                    if p.from.is_some_and(|z| zone_of(z) != zone) {
                        return false;
                    }
                    let in_set = |z: &tcg_ir::ZoneName| zone == zone_of(*z) && (zone != Zone::Hand || own);
                    let set_ok = match p.from_set.as_deref() {
                        None => true,
                        Some(tcg_ir::ZoneSet::AnyOf(zs)) => zs.iter().any(in_set),
                        Some(tcg_ir::ZoneSet::NoneOf(zs)) => !zs.iter().any(in_set),
                    };
                    if !set_ok {
                        return false;
                    }
                }
                // 701.50b, 701.50f: an object's action ("a creature you control connives") is
                // judged by the object as it last existed, also if it has left the battlefield.
                let lki = |x: ObjectId| before.get(&x).filter(|_| history).cloned().or_else(|| self.chars_or_lki(x));
                set(env, p.player, Value::Player(a.player));
                if !player_ok(env, a.player) {
                    return false;
                }
                if p.object.is_some() {
                    let Some(o) = a.object else { return false };
                    set(env, p.object, Value::Object(o));
                    if !p.object_pred.as_ref().is_none_or(|q| self.matches_in(&lki, ctx, env, o, q)) {
                        return false;
                    }
                }
                if p.source.is_some() {
                    let Some(w) = a.with else { return false };
                    set(env, p.source, Value::Object(w));
                    if !p.source_pred.as_ref().is_none_or(|q| self.matches_in(&lki, ctx, env, w, q)) {
                        return false;
                    }
                }
                if p.amount.is_some() {
                    let Some(n) = a.amount else { return false };
                    set(env, p.amount, Value::Int(n));
                }
                true
            }
            (EventKind::Draw, Event::Draw { player, card: Some(c) }) => {
                set(env, p.player, Value::Player(*player));
                set(env, p.object, Value::Object(*c));
                player_ok(env, *player)
                    && (p.cause != Some(PatCause::NotFirstInDrawStep) || !self.first_in_draw_step(*player, Some(*c)))
                    && p.object_pred.as_ref().is_none_or(|q| self.matches(ctx, env, *c, q))
            }
            // 603.10f: the players just before the event.
            (EventKind::LoseGame, Event::LoseGame { player, .. }) => {
                set(env, p.player, Value::Player(*player));
                self.losers_are_players.set(!history);
                let ok = player_ok(env, *player);
                self.losers_are_players.set(false);
                ok
            }
            (EventKind::LifeGain, Event::LifeGain { player, amount })
            | (EventKind::LifeLoss, Event::LifeLoss { player, amount }) => {
                set(env, p.player, Value::Player(*player));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(env, *player)
            }
            (
                EventKind::BecomesTarget,
                Event::BecameTarget { object: by, slot, target: crate::protocol::TargetChoice::Object(o) },
            ) => {
                // A spell that targets an object more than once (115.3: once per "target") makes
                // it become its target once (Heroic, Unsettled Mariner and Battle Mammoth rulings).
                if self.state.stack_data(*by).is_some_and(|d| {
                    d.targets
                        .iter()
                        .enumerate()
                        .any(|(i, t)| i != usize::from(*slot) && *t == Some(crate::protocol::TargetChoice::Object(*o)))
                }) {
                    return false;
                }
                // (`(becomes-target :player …)` with no object name: only a player.)
                if p.object.is_none() && p.players.is_some() {
                    return false;
                }
                set(env, p.object, Value::Object(*o));
                set(env, p.source, Value::Object(*by));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *o, q))
                    && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *by, q))
            }
            // 115.1: a player becomes a target (`:player`), once however many of the spell's or
            // ability's targets it is (115.3), as for an object.
            (
                EventKind::BecomesTarget,
                Event::BecameTarget { object: by, slot, target: crate::protocol::TargetChoice::Player(pl) },
            ) if p.players.is_some() => {
                if self.state.stack_data(*by).is_some_and(|d| {
                    d.targets
                        .iter()
                        .enumerate()
                        .any(|(i, t)| i < usize::from(*slot) && *t == Some(crate::protocol::TargetChoice::Player(*pl)))
                }) {
                    return false;
                }
                set(env, p.player, Value::Player(*pl));
                set(env, p.source, Value::Object(*by));
                player_ok(env, *pl) && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *by, q))
            }
            (EventKind::Tap, Event::Tap { object }) => {
                if p.cause == Some(PatCause::TapForMana) && cause != Cause::TapForMana {
                    return false;
                }
                set(env, p.object, Value::Object(*object));
                // 602.2: only its controller can have activated its mana ability.
                if p.player.is_some() || p.players.is_some() {
                    let Some(c) = now(*object).map(|c| c.controller) else { return false };
                    set(env, p.player, Value::Player(c));
                    if !player_ok(env, c) {
                        return false;
                    }
                }
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::AddMana, Event::AddMana { player, amount, .. }) => {
                if p.cause == Some(PatCause::TapForMana) && cause != Cause::TapForMana {
                    return false;
                }
                set(env, p.player, Value::Player(*player));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(env, *player)
            }
            (EventKind::BlockerDeclared, Event::BlockerDeclared { blocker, attacker })
            | (EventKind::BlockedBy, Event::BlockerDeclared { attacker: blocker, blocker: attacker }) => {
                set(env, p.object, Value::Object(*blocker));
                set(env, p.source, Value::Object(*attacker));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *blocker, q))
                    && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *attacker, q))
            }
            (EventKind::Unattached, Event::Unattach { object, from })
            | (EventKind::Unattached, Event::Attach { object, from: Some(from), .. }) => {
                set(env, p.object, Value::Object(*object));
                set(env, p.source, Value::Object(*from));
                // 603.10c; 701.3d: what it was attached to may have left before it became unattached.
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *object, q))
                    && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&last, ctx, env, *from, q))
            }
            (EventKind::Unattached, Event::Move { object, from: Zone::Battlefield, .. }) => {
                let Some(host) = self.state.lki(*object).and_then(|l| l.attached_to) else { return false };
                set(env, p.object, Value::Object(*object));
                set(env, p.source, Value::Object(host));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *object, q))
                    && p.source_pred.as_ref().is_none_or(|q| self.matches_in(&last, ctx, env, host, q))
            }
            (EventKind::Blocks, Event::Blocks { blocker }) => {
                set(env, p.object, Value::Object(*blocker));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *blocker, q))
            }
            (EventKind::AttackerUnblocked, Event::AttackerUnblocked { attacker })
            | (EventKind::AttackerBlocked, Event::AttackerBlocked { attacker }) => {
                set(env, p.object, Value::Object(*attacker));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *attacker, q))
            }
            // 601.2i: the spell's controller is the player who cast it.
            (EventKind::Cast, Event::Cast { spell }) => {
                set(env, p.object, Value::Object(*spell));
                // (History: a spell that has resolved is read through its stand-in in `before`.)
                let caster = pre(*spell).map(|c| c.controller);
                if let Some(c) = caster {
                    set(env, p.player, Value::Player(c));
                }
                // 601.2a: the zone it was cast from (the move that put it on the stack).
                let from_ok = p.from.is_none_or(|z| self.cast_zone(*spell) == Some(zone_of(z)));
                // A set of zones, a hand in it being the caster's own ("from anywhere other than
                // your hand": a card of another player's hand counts, 601.2a).
                let set_ok = p.from_set.as_deref().is_none_or(|set| {
                    let zone = self.cast_zone(*spell);
                    let owner =
                        self.state.object(*spell).map(|o| o.owner).or_else(|| self.state.lki(*spell).map(|l| l.owner));
                    let from = |z: &tcg_ir::ZoneName| {
                        zone == Some(zone_of(*z)) && (zone_of(*z) != Zone::Hand || owner.is_some() && owner == caster)
                    };
                    match set {
                        tcg_ir::ZoneSet::AnyOf(zs) => zs.iter().any(from),
                        tcg_ir::ZoneSet::NoneOf(zs) => !zs.iter().any(from),
                    }
                });
                from_ok
                    && set_ok
                    && caster.is_some_and(|c| player_ok(env, c))
                    && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *spell, q))
            }
            // 707.10: the copy, controlled by the player who copied it; a spell, not an ability.
            (EventKind::SpellCopied, Event::CopySpell { object: Some(copy), controller, .. }) => {
                if self.state.stack_data(*copy).is_some_and(|d| d.ability.is_some()) {
                    return false;
                }
                set(env, p.object, Value::Object(*copy));
                set(env, p.player, Value::Player(*controller));
                player_ok(env, *controller)
                    && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *copy, q))
            }
            // 602.2b, 601.2i: the player who activated it controls it (602.2); its source as it last
            // existed (608.2h: one sacrificed to activate it is gone by now).
            (EventKind::Activated, Event::Activated { ability }) => {
                let Some((source, index)) = self.state.stack_data(*ability).and_then(|d| d.ability) else {
                    return false;
                };
                set(env, p.object, Value::Object(*ability));
                let activator = pre(*ability).map(|c| c.controller);
                if let Some(a) = activator {
                    set(env, p.player, Value::Player(a));
                }
                // A loyalty ability (606.3), an exhaust ability (702.177a) or a power-up ability
                // (702.193a): the ability's definition, by the index into its object's card (as
                // resolving reads it).
                let kind_ok = p.action.is_none()
                    || self.state.object(*ability).is_some_and(|o| {
                        match self.db.def(o.card).abilities.get(usize::from(index)).map(Ability::unhidden) {
                            Some(Ability::Activated { opts, .. }) => match p.action.as_deref() {
                                Some("loyalty") => opts.loyalty,
                                Some("exhaust") => opts.exhaust,
                                Some("power-up") => opts.power_up,
                                _ => false,
                            },
                            _ => false,
                        }
                    });
                set(env, p.source, Value::Object(source));
                // 109.2: "an ability of an artifact" is of a permanent: the source is on the
                // battlefield, or left it (sacrificed to activate it); not a card in a hand or a
                // graveyard (cycling, ninjutsu, unearth).
                let permanent = || match self.state.object(source) {
                    Some(o) => o.zone == Zone::Battlefield,
                    None => self.state.lki(source).is_some_and(|l| l.zone == Zone::Battlefield),
                };
                kind_ok
                    && activator.is_some_and(|a| player_ok(env, a))
                    && p.source_pred.as_ref().is_none_or(|q| permanent() && self.matches_in(&last, ctx, env, source, q))
            }
            (EventKind::AttackerDeclared, Event::AttackerDeclared { attacker, defender, planeswalker }) => {
                // 508.3b: the attacked player, when the pattern names one: attacking their
                // planeswalker counts only with `:or-planeswalkers`.
                if p.player.is_some() || p.players.is_some() {
                    if planeswalker.is_some() && p.cause != Some(PatCause::OrPlaneswalkers) {
                        return false;
                    }
                    set(env, p.player, Value::Player(*defender));
                    if !player_ok(env, *defender) {
                        return false;
                    }
                }
                set(env, p.object, Value::Object(*attacker));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *attacker, q))
            }
            // 732.1a: "day becomes night or night becomes day": not the first change from neither.
            (EventKind::DayNight, Event::DayNight { to, from }) => {
                from.is_some()
                    && p.action.as_deref().is_none_or(|a| (a == "night") == (*to == crate::state::DayNight::Night))
            }
            (EventKind::Plotted, Event::Plot { object }) => {
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::ControlLost, Event::ControlChanged { object, from, .. }) => {
                set(env, p.object, Value::Object(*object));
                // 603.10d: as it was under the control of the player who lost it.
                player_ok(env, *from)
                    && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *object, q))
            }
            (EventKind::ControlChanged, Event::ControlChanged { object, .. }) => {
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            // 709.5h: the Room it became, if it unlocked as it entered.
            (EventKind::DoorUnlocked, Event::Unlock { object, .. }) => {
                let o = if self.state.object(*object).is_some_and(|x| x.zone == Zone::Battlefield) {
                    *object
                } else {
                    self.state.follow(*object, Why::SameBatch(Batch::Of(e))).unwrap_or(*object)
                };
                set(env, p.object, Value::Object(o));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, o, q))
            }
            (EventKind::TurnedFaceUp, Event::TurnFace { object, down: false, .. }) => {
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::Untap, Event::Untap { object }) => {
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::StepBegan, Event::StepBegan { step }) => {
                let active = self.state.active();
                p.step.is_none_or(|s| s == step_name(*step))
                    && player_ok(env, active)
                    // 500.8: "at the beginning of that combat".
                    && p.phase.as_ref().is_none_or(|e| {
                        let id = self.state.added_phase();
                        id != 0 && self.eval(ctx, env, e).int() == i64::from(id)
                    })
            }
            (EventKind::Move, Event::Move { object, from, to, new: Some(new), .. }) => {
                if p.from.is_some_and(|z| zone_of(z) != *from) || p.to.is_some_and(|z| zone_of(z) != *to) {
                    return false;
                }
                // 603.6: from (to) one of a set of zones, or none of them; 700.4: "without dying".
                if !zone_in_set(p.from_set.as_deref(), *from) || !zone_in_set(p.to_set.as_deref(), *to) {
                    return false;
                }
                match p.cause {
                    Some(PatCause::Discard) if !cause.is_discard() => return false,
                    Some(PatCause::DiscardByEffect) if cause != Cause::Discard => return false,
                    Some(PatCause::Cycle) if cause != Cause::Cycle => return false,
                    // 701.8b: also a destruction that can't be regenerated (701.19c).
                    Some(PatCause::Destroy) if !cause.is_destruction() => {
                        return false;
                    }
                    Some(PatCause::Sacrifice) if cause != Cause::Sacrifice => return false,
                    Some(PatCause::Resolve) if cause != Cause::Resolve => return false,
                    _ => {}
                }
                // Leaving the battlefield: the object as it last existed there (603.10a); otherwise
                // the object it became, or, in turn history, its stand-in if it has since left
                // (608.2h: `before` holds it; a live match has none for a new object).
                let id = if *from == Zone::Battlefield && !from_anywhere(p) { *object } else { *new };
                // Another look-back (a card leaving a graveyard): the object it became, with the
                // characteristics it had there.
                let was = |o: ObjectId| match seen {
                    Seen::Back(b) if o == *new => b.get(object).cloned().or_else(|| pre(o)),
                    _ => pre(o),
                };
                set(env, p.object, Value::Object(id));
                // 603.10: whose control it entered under, fixed now ("that player").
                if p.player.is_some() || p.players.is_some() {
                    let Some(c) = was(id).map(|c| c.controller) else { return false };
                    set(env, p.player, Value::Player(c));
                    if !player_ok(env, c) {
                        return false;
                    }
                }
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&was, ctx, env, id, q))
            }
            // 603.6c: a permanent that leaves the game because its owner left triggers
            // leaves-the-battlefield abilities (looking back, 603.10a); it goes to no zone, so a
            // pattern naming a destination ("dies", "is put into exile") doesn't match.
            (EventKind::Move, Event::LeftGame { object, from: Zone::Battlefield, .. }) => {
                // Only a phased-in permanent (603.6c): one projected before the batch.
                if p.to.is_some()
                    || p.from.is_some_and(|z| zone_of(z) != Zone::Battlefield)
                    || p.cause.is_some()
                    || !before.contains_key(object)
                {
                    return false;
                }
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *object, q))
            }
            (EventKind::Damage, Event::Damage { source, to, amount, combat, .. }) => {
                if (p.combat && !*combat) || (p.noncombat && *combat) {
                    return false;
                }
                set(env, p.source, Value::Object(*source));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                // 113.7a, 608.2h: a source that has left, as it last existed.
                if !p.source_pred.as_ref().is_none_or(|q| self.matches_in(&last, ctx, env, *source, q)) {
                    return false;
                }
                match to {
                    DamageTarget::Player(pl) => {
                        set(env, p.player, Value::Player(*pl));
                        !(p.players.is_none() && p.object_pred.is_some()) && player_ok(env, *pl)
                    }
                    DamageTarget::Object(o) => {
                        set(env, p.object, Value::Object(*o));
                        !(p.object_pred.is_none() && p.players.is_some())
                            && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *o, q))
                    }
                }
            }
            // 111.1: tokens created under a player's control ("whenever you create one or more tokens").
            (EventKind::CreateTokens, Event::CreateTokens { card, controller, count, copy, plus, .. })
                if p.object.is_none() =>
            {
                set(env, p.player, Value::Player(*controller));
                set(env, p.amount, Value::Int(i64::from(crate::events::token_count(*count, plus))));
                // `:of`: the tokens of the event, by their definitions (any of its kinds).
                p.object_pred.as_ref().is_none_or(|q| {
                    (*count > 0 && self.token_def_matches(ctx, env, *card, *controller, copy.as_deref(), q))
                        || plus
                            .iter()
                            .any(|(c, k)| *k > 0 && self.token_def_matches(ctx, env, *c, *controller, None, q))
                }) && player_ok(env, *controller)
            }
            // `:token`: each token created, as it enters by its move from staging (111.1, 603.2c: "whenever
            // you create a token" triggers once for each: the cards' rulings).
            (EventKind::CreateTokens, Event::Move { from: Zone::Staging, new: Some(n), .. }) if p.object.is_some() => {
                let Some(c) = pre(*n).map(|c| c.controller) else { return false };
                set(env, p.player, Value::Player(c));
                set(env, p.object, Value::Object(*n));
                player_ok(env, c) && p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *n, q))
            }
            // 122.1: counters removed from an object, in any zone (time counters in exile);
            // `:last`: none of that kind is left (matched once the batch is applied).
            (EventKind::RemoveCounters, Event::RemoveCounters { object, kind, amount }) => {
                // (Nothing removed is no event.)
                if *amount == 0 || p.counter.as_ref().is_some_and(|k| k != kind) {
                    return false;
                }
                if p.cause == Some(PatCause::LastCounter) && self.counters_on(*object, kind) > 0 {
                    return false;
                }
                set(env, p.object, Value::Object(*object));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
            }
            (EventKind::PutPlayerCounters, Event::PutPlayerCounters { player, kind, amount, by }) => {
                if p.counter.as_ref().is_some_and(|k| k != kind) {
                    return false;
                }
                if !self.put_by(p, ctx, env, *by) {
                    return false;
                }
                set(env, p.player, Value::Player(*player));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(env, *player)
            }
            // 122.6: counters given to an object as it enters are "put" on it: the event names the
            // object it was, the trigger sees the permanent it became.
            (EventKind::PutCounters, Event::PutCounters { object, kind, amount, by }) => {
                if p.counter.as_ref().is_some_and(|k| k != kind) {
                    return false;
                }
                if !self.put_by(p, ctx, env, *by) {
                    return false;
                }
                let o = match self.state.object(*object) {
                    Some(x) if x.zone == Zone::Battlefield => *object,
                    _ => self.state.follow(*object, Why::SameBatch(Batch::Of(e))).unwrap_or(*object),
                };
                // 122.6: counters put on an object are those put on a permanent, or on an object as it
                // enters: not on a card that stayed in exile (suspend's time counters, a hit counter).
                // It is the object the counters ended on (`o`), not the one the event names: a card
                // exiled with counters is a card in exile too. (One that has left its zone since, a
                // permanent read back in turn history, is judged by the zone it left, 608.2h.)
                let zone = self.state.object(o).map(|x| x.zone).or_else(|| self.state.lki(o).map(|l| l.zone));
                if zone.is_some_and(|z| z != Zone::Battlefield) {
                    return false;
                }
                set(env, p.object, Value::Object(o));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, o, q))
            }
            _ => false,
        }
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
