//! Runtime invariants (master plan, step 6; `docs/reports/2026-12-02-step-6-invariants.md`).
//!
//! Always compiled, switched on at run time (`Game::set_checked`): a checked game checks the
//! invariants after every action (`respond`, `concede`; `set_checked(true)` checks the state as it
//! is, the end of `Game::new` included), never inside `run()`, where the state is between two
//! steps of a procedure. Off, it costs one branch per action. The switch is outside the rules
//! state: not encoded, not hashed, not in replays.
//!
//! Each invariant is a rule of the Comprehensive Rules the engine must never break, whatever the
//! cards do: a violation is a kernel bug or a false positive of the check, never a card's fault.
//! The checks are independent of the code they check where that is cheap (2c re-derives the
//! simplest state-based actions instead of asking `sba_events`).
//!
//! - 1 cards conserved, every decision (`State::check_zones`): 400.3, 800.4a, 400.11, 114.1,
//!   702.26d, 701.27d, 708.9, 406.3.
//! - 2 state-based actions at a fixed point, at priority (704.3, 117.5, 603.3, 603.8, 704.6d,
//!   734.1); 2b: a check that performed nothing isn't repeated forever (`Game::sba_pass`); 2c: the
//!   simplest conditions re-derived (704.5a, c, d, f, i, m; 303.4d).
//! - 3 every player reference resolves to a player still in the game (800.4a, 800.4h, 726.4).
//! - 4 a reference whose object changed zones is followed to the new object only for a stated
//!   reason (`Why`, `State::follow`), checked against the move in the log (400.7); targets that
//!   left are dropped as the spell resolves (608.2b).
//! - Further: damage cleared as a turn begins (514.2), combat consistent (506.4, 508.1, 511.3),
//!   attachments at priority (704.5m–p, 303.4d), public objects known to all (400.2, 708).

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use tcg_ir::CardType;

use crate::events::Event;
use crate::frames::Frame;
use crate::game::Game;
use crate::ids::{BatchId, ObjectId, PlayerId};
use crate::protocol::DecisionKind;
use crate::state::Zone;

/// One broken invariant: which, the rule it rests on, and what was found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Violation {
    pub invariant: &'static str,
    pub rule: &'static str,
    pub detail: String,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}): {}", self.invariant, self.rule, self.detail)
    }
}

pub(crate) fn violation(invariant: &'static str, rule: &'static str, detail: String) -> Violation {
    Violation { invariant, rule, detail }
}

/// Why code follows an object to the object it became by a zone change (400.7: otherwise a new
/// object with no relation to the old one). Every follow states one (`State::follow`); checked
/// mode verifies it against the `Move` in the log.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Why<'a> {
    /// 400.7e, 400.7f, 400.7j: a form that finds the new object (`new-object`), or an effect that
    /// finds what it moved itself.
    NewObjectForm,
    /// 400.7j: a cost moved the card to a public zone; the spell's or ability's effects find it.
    CostMoved,
    /// 122.6, 614.1c: an event of the same batch as the move names the object it was (counters
    /// put on an object as it enters; an Aura attached as it enters).
    SameBatch(Batch<'a>),
    /// 903.3, 707.12: what belongs to the card, not the object (the commander designation; a
    /// copy of the card, as it is now or became).
    CardIdentity,
    /// 400.7a, 400.7b, 111.1, 707.9b: effects on a permanent spell, or on a token just created,
    /// continue to apply to the permanent it becomes.
    Entering,
}

/// The batch a `SameBatch` follow belongs to: given, or that of an event already in the log.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Batch<'a> {
    Id(BatchId),
    Of(&'a Event),
}

impl Game {
    /// Switch checked mode on or off. On, the state is checked at once (the state `Game::new`
    /// left, when called right after it), then after every `respond` and `concede`; a violation
    /// panics, naming the invariant, its rule and the command it followed. Not part of the rules
    /// state (hashes and replays ignore it).
    pub fn set_checked(&mut self, on: bool) {
        self.state.set_checked(on);
        if on {
            self.after_action();
        }
    }

    pub fn checked(&self) -> bool {
        self.state.checked()
    }

    /// Hidden-zone captures seen in checked mode (an effect binding the object a move put into a
    /// library or a hand; 400.7j speaks of public zones): one line each, for a judgement by the
    /// rules. Taking them clears them.
    pub fn take_capture_flags(&self) -> Vec<String> {
        self.state.take_capture_flags()
    }

    /// Check every invariant now (whether or not checked mode is on): those that hold at every
    /// decision, and, with a priority decision pending, those that hold when a player receives
    /// priority. Violations found inside the last action (a follow with no move behind it, a
    /// target that left) are reported here too, once. Nothing about the state is checked once
    /// the game is over.
    pub fn check_invariants(&self) -> Result<(), Vec<Violation>> {
        let mut out = self.state.take_found();
        if self.state.outcome().is_none() {
            let proposing = self.frames.iter().any(|f| matches!(f, Frame::Propose(_)));
            self.state.check_zones(&self.db, proposing, &mut out);
            self.check_players(&mut out);
            self.check_turn_start(&mut out);
            self.check_combat(&mut out);
            if matches!(self.pending().map(|p| &p.kind), Some(DecisionKind::Priority)) {
                self.check_priority(&mut out);
            }
        }
        if out.is_empty() { Ok(()) } else { Err(out) }
    }

    /// The hook after an action: in checked mode, panic on a violation.
    pub(crate) fn after_action(&self) {
        if !self.state.checked() {
            return;
        }
        if let Err(v) = self.check_invariants() {
            self.fail(&v);
        }
    }

    /// Panic with the violations, the command they followed and where the game is.
    pub(crate) fn fail(&self, v: &[Violation]) -> ! {
        let lines: Vec<String> = v.iter().map(|x| format!("  {x}")).collect();
        panic!(
            "invariant violated after command {} (decision {}, turn {}, {:?}):\n{}",
            self.commands_len(),
            self.pending().map_or(0, |p| p.id.0),
            self.state.turn_number(),
            self.state.step(),
            lines.join("\n")
        );
    }

    /// 2b, 704.3: one pass of the state-based-action check that found these events. In checked
    /// mode: a pass that finds them again although the last one performed nothing (nothing was
    /// logged since) would repeat forever; so would a check that never reaches a fixed point.
    pub(crate) fn sba_pass(&self, events: &[(crate::events::Cause, Event)]) {
        if !self.state.checked() {
            return;
        }
        let log = self.state.log().len();
        let (passes, nothing) = self.state.sba_pass(log, events);
        if nothing {
            self.fail(&[violation(
                "2b state-based actions performed nothing, and the check repeats",
                "704.3",
                format!("{events:?}"),
            )]);
        }
        if passes > 1000 {
            self.fail(&[violation(
                "2b state-based actions don't reach a fixed point",
                "704.3",
                format!("{passes} passes; the last found {events:?}"),
            )]);
        }
    }

    /// The check stopped: none applies (or it asks a player).
    pub(crate) fn sba_done(&self) {
        if self.state.checked() {
            self.state.sba_reset();
        }
    }

    /// 608.2b: as a spell or ability resolves, a target that left its zone (a new object now) is
    /// illegal: none of the bindings its targets made may still name a dead object.
    pub(crate) fn check_targets_dropped(&self, object: ObjectId, binds: &[crate::value::Value]) {
        if !self.state.checked() {
            return;
        }
        for v in binds {
            for o in v.objects() {
                if self.state.object(o).is_none() {
                    self.state.found(violation(
                        "4 a target that left is read as it resolves",
                        "608.2b, 400.7",
                        format!("{object:?} resolves with target {o:?}, which no longer exists"),
                    ));
                }
            }
        }
    }

    /// 3: player references.
    fn check_players(&self, out: &mut Vec<Violation>) {
        let st = &self.state;
        let gone = |p: PlayerId| p.0 >= st.players() || st.player(p).lost.is_some();
        if let Some(p) = self.pending() {
            if gone(p.for_player) {
                out.push(violation(
                    "3 a decision for a player who left",
                    "800.4h, 800.4g",
                    format!("P{} {:?}", p.for_player.0, p.kind),
                ));
            }
            if gone(p.decider) {
                out.push(violation(
                    "3 a decision made by a player who left",
                    "724.1, 800.4a",
                    format!("P{} decides {:?}", p.decider.0, p.kind),
                ));
            }
        }
        if let Some(m) = st.monarch()
            && gone(m)
        {
            out.push(violation("3 the monarch left the game", "726.4", format!("P{}", m.0)));
        }
        st.check_player_refs(out);
    }

    /// 514.2: the damage marked on permanents was removed in the cleanup step, so none is left at
    /// the first decision of a turn (nor deathtouch's mark, 704.5h, which is about damage since
    /// the last check).
    fn check_turn_start(&self, out: &mut Vec<Violation>) {
        let turn = self.state.turn_number();
        if !self.state.new_turn_seen(turn) || turn <= 1 {
            return;
        }
        for &id in self.state.battlefield().iter().chain(self.state.phased()) {
            let Some(o) = self.state.object(id) else { continue };
            if o.damage > 0 || o.deathtouched {
                out.push(violation(
                    "F3 damage survived the cleanup step",
                    "514.2",
                    format!(
                        "{id:?} {} with {} damage{} at turn {turn}'s first decision",
                        self.db.def(o.card).name,
                        o.damage,
                        if o.deathtouched { " (deathtouched)" } else { "" }
                    ),
                ));
            }
        }
    }

    /// 506.4, 508.1, 511.3: combat names only permanents on the battlefield (phased in), its
    /// attackers are the attacking player's, and it ends with the combat phase.
    fn check_combat(&self, out: &mut Vec<Violation>) {
        let st = &self.state;
        let Some(c) = st.combat() else { return };
        if !st.in_combat_phase() {
            out.push(violation(
                "F4 combat outlived the combat phase",
                "511.3",
                format!("step {:?}, attackers {:?}", st.step(), c.attackers),
            ));
            return;
        }
        // An object that left the battlefield is a new object (400.7): its old id in the record is
        // what it was, for abilities that look back (603.10a: "whenever an attacking creature
        // dies"); a live object in the record must be on the battlefield, phased in.
        let away = |o: ObjectId| st.object(o).is_some() && !st.battlefield().contains(&o);
        for (a, _) in &c.attackers {
            if away(*a) {
                out.push(violation(
                    "F4 an attacker isn't on the battlefield",
                    "506.4, 702.26b",
                    format!("{a:?} (phased out) still attacks"),
                ));
            } else if st.object(*a).is_some() && self.controller(*a) != st.active() {
                // The controller as the layers make it (613.1b: a control-changing effect), not
                // the object's base controller.
                out.push(violation(
                    "F4 an attacker isn't the attacking player's",
                    "506.2, 508.1, 506.4",
                    format!("{a:?} controlled by P{}", self.controller(*a).0),
                ));
            }
        }
        for (b, a) in &c.blocks {
            if away(*b) {
                out.push(violation(
                    "F4 a blocker isn't on the battlefield",
                    "506.4, 702.26b",
                    format!("{b:?} (phased out) still blocks {a:?}"),
                ));
            }
        }
    }

    /// What holds whenever a player receives priority (117.5, 704.3).
    fn check_priority(&self, out: &mut Vec<Violation>) {
        let st = &self.state;
        // 2: the state-based actions and triggers reached a fixed point.
        // (One that can't happen stays found and unperformed: 101.2, 704.3; a creature that can't
        // be destroyed keeps its lethal damage.)
        let sba: Vec<_> = self.sba_events().into_iter().filter(|(c, e)| !self.forbidden(e, *c)).collect();
        if !sba.is_empty() {
            out.push(violation("2 state-based actions left at priority", "704.3, 117.5", format!("{sba:?}")));
        }
        if let Some((p, from)) = self.legend_violation() {
            out.push(violation("2 the legend rule left at priority", "704.5j", format!("P{} {from:?}", p.0)));
        }
        let returns = st.commander_returns();
        if !returns.is_empty() {
            out.push(violation("2 a commander return not offered", "903.9a, 704.6d", format!("{returns:?}")));
        }
        if !st.triggers().is_empty() {
            out.push(violation(
                "2 triggered abilities waiting at priority",
                "603.3, 117.5",
                format!("{} waiting", st.triggers().len()),
            ));
        }
        let state = self.state_triggers();
        if !state.is_empty() {
            out.push(violation("2 state triggers waiting at priority", "603.8", format!("{state:?}")));
        }
        // Further 1: an announcement or payment in progress isn't left open (734.1).
        if st.in_scope() {
            out.push(violation("F1 a journal scope is open at priority", "734.1", String::new()));
        }
        self.check_sba_conditions(out);
        self.check_attachments(out);
    }

    /// 2c: the simplest state-based actions, derived again without `sba_events`.
    fn check_sba_conditions(&self, out: &mut Vec<Violation>) {
        let st = &self.state;
        for p in st.turn_order_from(PlayerId(0)) {
            let pl = st.player(p);
            if self.cant_lose(p) {
                continue;
            }
            if pl.life <= 0 {
                out.push(violation("2c a player at 0 or less life", "704.5a", format!("P{} at {}", p.0, pl.life)));
            }
            let poison = pl.counters.iter().find(|(k, _)| k == "poison").map_or(0, |c| c.1);
            if poison >= 10 {
                out.push(violation("2c a player with ten poison counters", "704.5c", format!("P{} has {poison}", p.0)));
            }
        }
        for &id in st.battlefield() {
            let Some(c) = self.chars(id) else { continue };
            let name = || self.db.def(c.card).name.clone();
            if c.is(CardType::Creature) && c.toughness.unwrap_or(0) <= 0 {
                out.push(violation("2c a creature with toughness 0 or less", "704.5f", format!("{id:?} {}", name())));
            }
            if c.is(CardType::Planeswalker) && self.counters_on(id, "loyalty") == 0 {
                out.push(violation("2c a planeswalker with 0 loyalty", "704.5i", format!("{id:?} {}", name())));
            }
            let aura = c.subtypes.iter().any(|s| s == "aura");
            if let Some(o) = st.object(id)
                && aura
                && !c.is(CardType::Creature)
                && o.attached.is_none()
                && o.attached_player.is_none()
            {
                out.push(violation("2c an Aura attached to nothing", "704.5m, 303.4d", format!("{id:?} {}", name())));
            }
        }
        // 704.5d, 704.5e: tokens, and copies of cards and spells, only on the battlefield or the
        // stack (723.3c: a prepare spell's copy stays in exile while its permanent is prepared).
        for (id, zone) in st.tokens_elsewhere() {
            if zone == Zone::Exile && self.prepare_caster(id).is_some() {
                continue;
            }
            out.push(violation(
                "2c a token off the battlefield",
                "704.5d, 704.5e",
                format!(
                    "{id:?} {} in {zone:?}",
                    st.object(id).map_or(String::new(), |o| self.db.def(o.card).name.clone())
                ),
            ));
        }
    }

    /// Further 5: at priority, an attached permanent is attached to a permanent on the battlefield
    /// other than itself (704.5m, 704.5n, 704.5p, 303.4d), or to a player in the game.
    fn check_attachments(&self, out: &mut Vec<Violation>) {
        let st = &self.state;
        for &id in st.battlefield() {
            let Some(o) = st.object(id) else { continue };
            if let Some(to) = o.attached {
                let name = &self.db.def(o.card).name;
                if to == id {
                    out.push(violation("F5 attached to itself", "303.4d", format!("{id:?} {name}")));
                } else if !st.battlefield().contains(&to) {
                    out.push(violation(
                        "F5 attached to something not on the battlefield",
                        "704.5m, 704.5n, 704.5p",
                        format!("{id:?} {name} -> {to:?}"),
                    ));
                }
            }
            if let Some(p) = o.attached_player
                && st.player(p).lost.is_some()
            {
                out.push(violation(
                    "3 attached to a player who left",
                    "704.5m, 800.4a",
                    format!("{id:?} {} -> P{}", self.db.def(o.card).name, p.0),
                ));
            }
        }
    }
}
