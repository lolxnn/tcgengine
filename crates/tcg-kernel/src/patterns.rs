//! Event patterns (arch: engine.triggers.patterns): whether an event matches a pattern, binding the pattern's names. One matcher for
//! both sides: a trigger's pattern against an event that happened (603.2) and a replacement's or prohibition's
//! against one about to happen (614.1). What a pattern means is the same on both sides; the [`View`] says what
//! objects are read through. Options that only one side reads are refused on the other by the compiler
//! (`:untap-step` and `:regeneration` outside `replace` and `forbid`, `sacrificed` and `:under` in them, the
//! forms marked "Triggers only").

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;

use tcg_ir::{Ability, EventKind, EventPattern, PatCause};

use crate::chars::{Chars, CharsMap};
use crate::events::{Cause, DamageTarget, Event};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::interp::{Ctx, zone_of};
use crate::invariants::{Batch, Why};
use crate::state::Zone;
use crate::triggers::{Seen, from_anywhere, step_name};
use crate::value::Value;

/// What a pattern reads the event's objects through.
#[derive(Clone, Copy)]
pub(crate) enum View<'a> {
    /// An event about to happen (614.1): objects as they are, or as they would exist on the battlefield
    /// (a hypothetical projection's characteristics, where it has them: 122.6, 614.12).
    Proposed(Option<&'a CharsMap>),
    /// An event that happened (603.2): looked back, live, or in turn history.
    Applied(Seen<'a>),
}

/// A pattern's `:from`/`:to` set of zones (603.6): with none, every zone is in it.
pub(crate) fn zone_in_set(set: Option<&tcg_ir::ZoneSet>, z: Zone) -> bool {
    match set {
        None => true,
        Some(tcg_ir::ZoneSet::AnyOf(zs)) => zs.iter().any(|n| zone_of(*n) == z),
        Some(tcg_ir::ZoneSet::NoneOf(zs)) => !zs.iter().any(|n| zone_of(*n) == z),
    }
}

impl Game {
    /// Whether `e` matches `p`: kind, participants, predicates; the pattern's names bound into `env`. (A
    /// trigger's `:when` and a replacement's `:if` are judged by the caller.)
    pub(crate) fn pattern_matches(
        &self,
        p: &EventPattern,
        ctx: Ctx,
        env: &mut Vec<Value>,
        cause: Cause,
        e: &Event,
        view: View<'_>,
    ) -> bool {
        let none = BTreeMap::new();
        let (proposed, hyp, before, history) = match view {
            View::Proposed(h) => (true, h, &none, false),
            View::Applied(Seen::Back(b) | Seen::Live(b)) => (false, None, b, false),
            View::Applied(Seen::History(b)) => (false, None, b, true),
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
        // An object before the event: for one about to happen, as it is (or would enter); for one that
        // happened, as it was before the batch (603.10), or as it is if it was made by it.
        let pre = |o: ObjectId| -> Option<Arc<Chars>> {
            match view {
                View::Proposed(_) => hyp.and_then(|h| h.get(&o).cloned()).or_else(|| self.chars(o)),
                View::Applied(Seen::Live(_)) => self.chars(o).or_else(|| before.get(&o).cloned()),
                View::Applied(_) => before.get(&o).cloned().or_else(|| self.chars(o)),
            }
        };
        // 608.2h: and one that had left before, as it last existed.
        let last = |o: ObjectId| pre(o).or_else(|| self.chars_or_lki(o));
        // After the event: as it is now (in turn history, as it was then).
        let now = |o: ObjectId| if history || proposed { pre(o) } else { self.chars(o) };
        match (p.kind, e) {
            // 106.12: "if you tap a permanent for mana" (not mana from a triggered ability).
            (EventKind::AddMana, Event::AddMana { player, amount, .. }) => {
                if p.cause == Some(PatCause::TapForMana) && cause != Cause::TapForMana {
                    return false;
                }
                set(env, p.player, Value::Player(*player));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                player_ok(env, *player)
            }
            // A draw that happened names its card; one about to happen doesn't yet. 504.1: "a card except the
            // first one they draw in each of their draw steps".
            (EventKind::Draw, Event::Draw { player, card }) => {
                let card = match (proposed, card) {
                    (true, _) => None,
                    (false, Some(c)) => Some(*c),
                    (false, None) => return false,
                };
                set(env, p.player, Value::Player(*player));
                if let Some(c) = card {
                    set(env, p.object, Value::Object(c));
                }
                player_ok(env, *player)
                    && (p.cause != Some(PatCause::NotFirstInDrawStep) || !self.first_in_draw_step(*player, card))
                    && card.is_none_or(|c| p.object_pred.as_ref().is_none_or(|q| self.matches(ctx, env, c, q)))
            }
            (EventKind::LoseGame, Event::LoseGame { player, .. }) => {
                set(env, p.player, Value::Player(*player));
                if proposed {
                    return player_ok(env, *player);
                }
                // 603.10f: the players just before the event.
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
            (EventKind::Move, Event::Move { object, from, to, new, .. }) => {
                // About to happen: from the zone the object is in; happened: from the zone it was in, and
                // it is a new object (400.7).
                let from = if proposed {
                    let Some(o) = self.state.object(*object) else { return false };
                    o.zone
                } else {
                    *from
                };
                let new = match (proposed, new) {
                    (true, _) => None,
                    (false, Some(n)) => Some(*n),
                    (false, None) => return false,
                };
                if p.from.is_some_and(|z| zone_of(z) != from) || p.to.is_some_and(|z| zone_of(z) != *to) {
                    return false;
                }
                // 603.6: from (to) one of a set of zones, or none of them; 700.4: "without dying".
                if !zone_in_set(p.from_set.as_deref(), from) || !zone_in_set(p.to_set.as_deref(), *to) {
                    return false;
                }
                match p.cause {
                    Some(PatCause::Discard) if !cause.is_discard() => return false,
                    Some(PatCause::DiscardByEffect) if cause != Cause::Discard => return false,
                    Some(PatCause::Cycle) if cause != Cause::Cycle => return false,
                    Some(PatCause::Resolve) if cause != Cause::Resolve => return false,
                    Some(PatCause::Sacrifice) if cause != Cause::Sacrifice => return false,
                    // 701.8a, 701.8b: every destruction, also one that can't be regenerated (701.19c), to
                    // trigger on it, to forbid it or to replace it (umbra armor, 702.89a, which isn't
                    // regeneration).
                    Some(PatCause::Destroy) if !cause.is_destruction() => return false,
                    // 122.1c: not by a state-based action.
                    Some(PatCause::DestroyByEffect) if !matches!(cause, Cause::Destroy | Cause::DestroyNoRegen) => {
                        return false;
                    }
                    // 701.19c: a regeneration doesn't apply to a destruction that can't be
                    // regenerated, or to something that can't be.
                    Some(PatCause::Regenerable)
                        if !matches!(cause, Cause::Destroy | Cause::DestroyForDamage)
                            || self.has_mod(*object, &tcg_ir::Mod::CantBeRegenerated) =>
                    {
                        return false;
                    }
                    _ => {}
                }
                let Some(new) = new else {
                    set(env, p.object, Value::Object(*object));
                    return p.object_pred.as_ref().is_none_or(|q| self.matches_in(&pre, ctx, env, *object, q));
                };
                // Leaving the battlefield: the object as it last existed there (603.10a); otherwise
                // the object it became, or, in turn history, its stand-in if it has since left
                // (608.2h: `before` holds it; a live match has none for a new object).
                let id = if from == Zone::Battlefield && !from_anywhere(p) { *object } else { new };
                // Another look-back (a card leaving a graveyard): the object it became, with the
                // characteristics it had there.
                let was = |o: ObjectId| match view {
                    View::Applied(Seen::Back(b)) if o == new => b.get(object).cloned().or_else(|| pre(o)),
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
            // 122.6: counters given to an object as it enters are "put" on it.
            (EventKind::PutCounters, Event::PutCounters { object, kind, amount, by }) => {
                if p.counter.as_ref().is_some_and(|k| k != kind) {
                    return false;
                }
                if !self.put_by(p, ctx, env, *by) {
                    return false;
                }
                let o = if proposed {
                    // Counters put on a permanent, or on an object as it enters (read through the
                    // hypothetical projection): not on a card in exile or on its way there (suspend's time
                    // counters).
                    if hyp.is_none() && self.state.object(*object).is_some_and(|o| o.zone != Zone::Battlefield) {
                        return false;
                    }
                    *object
                } else {
                    // The event names the object it was, the trigger sees the permanent it became.
                    let o = match self.state.object(*object) {
                        Some(x) if x.zone == Zone::Battlefield => *object,
                        _ => self.state.follow(*object, Why::SameBatch(Batch::Of(e))).unwrap_or(*object),
                    };
                    // Counters put on an object are those put on a permanent, or on an object as it
                    // enters: not on a card that stayed in exile (suspend's time counters, a hit counter).
                    // It is the object the counters ended on (`o`), not the one the event names: a card
                    // exiled with counters is a card in exile too. (One that has left its zone since, a
                    // permanent read back in turn history, is judged by the zone it left, 608.2h.)
                    let zone = self.state.object(o).map(|x| x.zone).or_else(|| self.state.lki(o).map(|l| l.zone));
                    if zone.is_some_and(|z| z != Zone::Battlefield) {
                        return false;
                    }
                    o
                };
                set(env, p.object, Value::Object(o));
                set(env, p.amount, Value::Int(i64::from(*amount)));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, o, q))
            }
            // 111.1: tokens created under a player's control ("whenever you create one or more tokens", "if
            // you would create one or more tokens").
            (EventKind::CreateTokens, Event::CreateTokens { card, controller, count, copy, plus, .. })
                if proposed || p.object.is_none() =>
            {
                set(env, p.player, Value::Player(*controller));
                set(env, p.amount, Value::Int(i64::from(crate::events::token_count(*count, plus))));
                // `:of`: the tokens of the event, by their definitions (614.1a), any of its kinds.
                p.object_pred.as_ref().is_none_or(|q| {
                    (*count > 0 && self.token_def_matches(ctx, env, *card, *controller, copy.as_deref(), q))
                        || plus
                            .iter()
                            .any(|(c, k)| *k > 0 && self.token_def_matches(ctx, env, *c, *controller, None, q))
                }) && player_ok(env, *controller)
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
            // 502.3 ("you may choose not to untap"): the untap step's untaps; "doesn't untap during
            // its controller's (your) untap step": the untap step of the permanent's controller; with
            // players (`:untap-step-of`), the untap step of one of them, whoever controls it.
            (EventKind::Untap, Event::Untap { object }) => {
                if p.cause == Some(PatCause::UntapStep) {
                    let active = self.state.active();
                    let whose = match &p.players {
                        Some(ps) => self.eval(ctx, env, ps).players().contains(&active),
                        None => self.controller(*object) == active,
                    };
                    if self.state.step() != Some(crate::state::Step::Untap) || !whose {
                        return false;
                    }
                }
                set(env, p.object, Value::Object(*object));
                p.object_pred.as_ref().is_none_or(|q| self.matches_in(&now, ctx, env, *object, q))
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
            // The rest happen without being proposed: triggers only.
            _ if proposed => false,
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
            _ => false,
        }
    }
}
