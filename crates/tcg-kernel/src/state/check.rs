//! The runtime invariants that read the state's own fields (step 6; `crate::invariants`): zones
//! and cards (invariant 1), player references (3), follows (4), and checked mode's bookkeeping,
//! which lives beside the rules state but outside it (not encoded, not hashed, not rolled back).

use alloc::format;
use alloc::string::String;
use alloc::vec;
use core::cell::{Cell, RefCell};

use super::*;
use crate::invariants::{Batch, Violation, Why, violation};

/// Checked mode's switch and what it has found. Not part of the rules state.
#[derive(Clone, Debug, Default)]
pub(crate) struct Checks {
    on: Cell<bool>,
    /// Physical cards at setup (`Object::instance` below this; 800.4a, 400.11).
    physical: u32,
    /// Found inside an action, reported after it (`Game::check_invariants`).
    found: RefCell<Vec<Violation>>,
    /// Hidden-zone captures, for judgement (`Game::take_capture_flags`).
    captures: RefCell<Vec<String>>,
    /// The turn of the last decision checked (514.2: damage at a turn's first decision).
    turn: Cell<u32>,
    /// 704.3: the state-based-action check in progress: passes so far, and the log's length and
    /// the events found at the last pass.
    sba: RefCell<(u32, Option<SbaPass>)>,
}

/// One pass of the state-based-action check: the log's length and the events it found.
type SbaPass = (usize, Vec<(Cause, Event)>);

impl State {
    /// The setup is complete: every physical card of the game exists.
    pub(crate) fn seal_setup(&mut self) {
        self.checks.physical = self.core.next_instance;
    }

    pub(crate) fn set_checked(&self, on: bool) {
        self.checks.on.set(on);
    }

    pub(crate) fn checked(&self) -> bool {
        self.checks.on.get()
    }

    /// Record a violation found inside an action (checked mode only).
    pub(crate) fn found(&self, v: Violation) {
        if self.checks.on.get() {
            self.checks.found.borrow_mut().push(v);
        }
    }

    pub(crate) fn take_found(&self) -> Vec<Violation> {
        core::mem::take(&mut *self.checks.found.borrow_mut())
    }

    pub(crate) fn take_capture_flags(&self) -> Vec<String> {
        core::mem::take(&mut *self.checks.captures.borrow_mut())
    }

    /// Whether this is the first decision checked in `turn` (and remember it).
    pub(crate) fn new_turn_seen(&self, turn: u32) -> bool {
        self.checks.turn.replace(turn) != turn
    }

    /// 2b: one more pass of the check at log length `log`; whether the last pass performed
    /// nothing although it found these same events.
    pub(crate) fn sba_pass(&self, log: usize, events: &[(Cause, Event)]) -> (u32, bool) {
        let mut s = self.checks.sba.borrow_mut();
        s.0 += 1;
        let nothing = s.1.as_ref().is_some_and(|(at, last)| *at == log && last.as_slice() == events);
        s.1 = Some((log, events.to_vec()));
        (s.0, nothing)
    }

    pub(crate) fn sba_reset(&self) {
        *self.checks.sba.borrow_mut() = (0, None);
    }

    /// 704.5d, 704.5e: tokens (and copies of cards and spells, token-like) outside the
    /// battlefield and the stack.
    pub(crate) fn tokens_elsewhere(&self) -> Vec<(ObjectId, Zone)> {
        self.core
            .objects
            .iter()
            .filter(|(_, o)| o.token && !matches!(o.zone, Zone::Battlefield | Zone::Stack))
            .map(|(id, o)| (ObjectId(id), o.zone))
            .collect()
    }

    /// 400.7: the object `old` became by its zone change, for a stated reason. In checked mode
    /// the reason is verified against the `Move` in the log; a follow that doesn't hold is a
    /// violation (it would read a new object as the old one).
    ///
    /// `SameBatch` is enforced, not only verified: 122.6 lets an event follow the object only to
    /// what it became by a move of the same batch; a later move made a new object the event never
    /// touched (400.7). Found by checked mode: "counters put on a tapped creature this turn" read
    /// the untapped card the creature became when it died later.
    ///
    /// An event read back in turn history (`Batch::Of`) names that object also once it has left in its
    /// turn (608.2h): "you put a counter on a creature this turn", which entered with it and died.
    pub(crate) fn follow(&self, old: ObjectId, why: Why) -> Option<ObjectId> {
        let new = match why {
            Why::SameBatch(Batch::Of(_)) => self.hop(old)?,
            _ => self.successor(old)?,
        };
        if let Why::SameBatch(b) = why {
            let batch = self.batch_of(b);
            if batch.is_none() || self.move_batch(old, new) != batch {
                return None;
            }
        }
        if self.checks.on.get() {
            self.verify_follow(old, new, why);
        }
        Some(new)
    }

    /// The batch a `SameBatch` follow belongs to.
    fn batch_of(&self, b: Batch) -> Option<BatchId> {
        match b {
            Batch::Id(id) => Some(id),
            Batch::Of(e) => self.log.iter().rev().find(|x| !x.undone && x.env.event == *e).map(|x| x.env.batch),
        }
    }

    /// The batch of the move that made `old` into `new` (400.7).
    fn move_batch(&self, old: ObjectId, new: ObjectId) -> Option<BatchId> {
        self.log
            .iter()
            .rev()
            .filter(|e| !e.undone)
            .find(|e| matches!(&e.env.event, Event::Move { object, new: Some(n), .. } if *object == old && *n == new))
            .map(|e| e.env.batch)
    }

    /// `follow`, one zone change, whether or not that object still exists (a card's chain of
    /// objects, 707.12).
    pub(crate) fn follow_hop(&self, old: ObjectId, why: Why) -> Option<ObjectId> {
        let new = self.hop(old)?;
        if self.checks.on.get() {
            self.verify_follow(old, new, why);
        }
        Some(new)
    }

    /// A move that carries effects over to the new object (`relocate`'s rewrite of effect sets)
    /// states its reason: only a permanent spell becoming a permanent, or a token just created
    /// entering (400.7a, 400.7b, 111.1, 707.9b).
    pub(super) fn verify_entering(&self, from: Zone, to: Zone, why: Why) {
        if self.checks.on.get()
            && !(matches!(why, Why::Entering)
                && (from == Zone::Staging || (from == Zone::Stack && to == Zone::Battlefield)))
        {
            self.found(violation(
                "4 effects carried to a new object without a reason",
                "400.7",
                format!("{from:?} -> {to:?} ({why:?})"),
            ));
        }
    }

    /// An effect found what its own move put somewhere (400.7j): flagged in checked mode when that
    /// is a hidden zone, for judgement.
    pub(crate) fn note_capture(&self, new: ObjectId, source: Option<CardId>, db: &CardDb) {
        if !self.checks.on.get() {
            return;
        }
        let Some(o) = self.object(new) else { return };
        if o.zone.is_public() {
            return;
        }
        let from = self.log.iter().rev().find_map(|e| match &e.env.event {
            Event::Move { new: Some(n), from, .. } if *n == new => Some((*from, e.env.cause)),
            Event::Draw { card: Some(n), .. } if *n == new => Some((Zone::Library, e.env.cause)),
            _ => None,
        });
        let name = source.map_or(String::from("?"), |c| db.def(c).name.clone());
        self.checks.captures.borrow_mut().push(format!(
            "{name}: binds {} moved {:?} -> {:?} by {:?}",
            db.def(o.card).name,
            from.map(|f| f.0),
            o.zone,
            from.map(|f| f.1)
        ));
    }

    fn verify_follow(&self, old: ObjectId, new: ObjectId, why: Why) {
        let moved =
            self.log.iter().rev().filter(|e| !e.undone).find(
                |e| matches!(&e.env.event, Event::Move { object, new: Some(n), .. } if *object == old && *n == new),
            );
        let Some(m) = moved else {
            self.found(violation(
                "4 a follow with no move behind it",
                "400.7",
                format!("{old:?} -> {new:?} ({why:?}): no such move in the log"),
            ));
            return;
        };
        let bad = |why: &str| {
            self.found(violation(
                "4 a follow whose reason doesn't hold",
                "400.7",
                format!("{old:?} -> {new:?} by {:?} ({:?}): {why}", m.env.event, m.env.cause),
            ))
        };
        match why {
            Why::NewObjectForm | Why::CardIdentity | Why::Entering => {}
            Why::CostMoved => {
                if !matches!(m.env.cause, Cause::Cost | Cause::DiscardCost | Cause::Cycle) {
                    bad("CostMoved, but no cost moved it (400.7j)");
                }
            }
            Why::SameBatch(b) => {
                let batch = match b {
                    Batch::Id(id) => Some(id),
                    Batch::Of(e) => self.log.iter().rev().find(|x| !x.undone && x.env.event == *e).map(|x| x.env.batch),
                };
                if batch != Some(m.env.batch) {
                    bad(&format!(
                        "SameBatch, but the move was in {:?} and the event in {batch:?} (122.6)",
                        m.env.batch
                    ));
                }
            }
        }
    }

    /// Invariant 1 (every decision): each live object is listed once, in the list of its zone (its
    /// owner's, for a library, hand or graveyard: 400.3); every listed id is live; physical cards
    /// are conserved (each once, with those that left the game: 800.4a, 400.11); emblems only in
    /// the command zone (114.1, 408.2); stack data only for objects on the stack; phased-out
    /// permanents only on the battlefield (702.26d); only double-faced or modal cards transformed
    /// (701.27d); face down only on the battlefield, the stack or in exile (708.9, 406.3); staging
    /// empty except while a batch is proposed.
    pub(crate) fn check_zones(&self, db: &CardDb, proposing: bool, out: &mut Vec<Violation>) {
        let c = &self.core;
        let slots = c.objects.iter().last().map_or(0, |(id, _)| id.slot as usize + 1);
        // Per slot: how many lists name the object, and the zone and owner of the first.
        let mut seen: Vec<(u8, Zone, Option<PlayerId>)> = vec![(0, Zone::Staging, None); slots];
        let mut list = |ids: &[ObjectId], zone: Zone, owner: Option<PlayerId>, out: &mut Vec<Violation>| {
            for &id in ids {
                if c.objects.get(id.0).is_none() {
                    out.push(violation("1 a zone lists a dead object", "400.7", format!("{id:?} in {zone:?}")));
                    continue;
                }
                let s = &mut seen[id.0.slot as usize];
                if s.0 == 0 {
                    *s = (1, zone, owner);
                } else {
                    s.0 += 1;
                    out.push(violation(
                        "1 an object in two places",
                        "400.1",
                        format!("{id:?} in {:?} and {zone:?}", s.1),
                    ));
                }
            }
        };
        for (i, p) in c.players.iter().enumerate() {
            let owner = Some(PlayerId(i as u8));
            list(&p.library, Zone::Library, owner, out);
            list(&p.hand, Zone::Hand, owner, out);
            list(&p.graveyard, Zone::Graveyard, owner, out);
        }
        list(&c.battlefield, Zone::Battlefield, None, out);
        list(&c.phased, Zone::Battlefield, None, out);
        list(&c.exile, Zone::Exile, None, out);
        list(&c.command, Zone::Command, None, out);
        list(&c.stack, Zone::Stack, None, out);
        list(&c.staging, Zone::Staging, None, out);
        let mut instances: Vec<u32> = Vec::new();
        for (id, o) in c.objects.iter() {
            let oid = ObjectId(id);
            let (n, zone, owner) = seen[id.slot as usize];
            let name = || db.def(o.card).name.clone();
            if n == 0 {
                out.push(violation("1 an object in no zone", "400.1", format!("{oid:?} {} ({:?})", name(), o.zone)));
            } else if zone != o.zone {
                out.push(violation(
                    "1 an object listed in another zone than its own",
                    "400.1",
                    format!("{oid:?} {} is in {:?}, listed in {zone:?}", name(), o.zone),
                ));
            }
            if let Some(p) = owner
                && p != o.owner
            {
                out.push(violation(
                    "1 a card in another player's library, hand or graveyard",
                    "400.3",
                    format!("{oid:?} {} owned by P{} in P{}'s {zone:?}", name(), o.owner.0, p.0),
                ));
            }
            if o.instance != NO_INSTANCE && !o.token && !o.emblem {
                instances.push(o.instance);
            }
            if o.emblem && o.zone != Zone::Command {
                out.push(violation(
                    "1 an emblem outside the command zone",
                    "114.1, 408.2",
                    format!("{oid:?} {:?}", o.zone),
                ));
            }
            if o.transformed && db.def(o.card).back.is_none() && !db.def(o.card).modal {
                out.push(violation(
                    "1 a card with one face transformed",
                    "701.27d",
                    format!("{oid:?} {} in {:?}", name(), o.zone),
                ));
            }
            if o.face_down && !matches!(o.zone, Zone::Battlefield | Zone::Stack | Zone::Exile) {
                out.push(violation(
                    "1 face down outside the battlefield, the stack and exile",
                    "708.9, 406.3",
                    format!("{oid:?} {} in {:?}", name(), o.zone),
                ));
            }
            // Further 6: in a public zone, face up, it is known to every player in the game.
            if o.zone.is_public() && o.zone != Zone::Staging && !o.face_down {
                let unknown = (0..self.players())
                    .map(PlayerId)
                    .filter(|&p| self.player(p).lost.is_none() && !o.known_to.contains(p))
                    .collect::<Vec<_>>();
                if !unknown.is_empty() {
                    out.push(violation(
                        "F6 a face-up object in a public zone hidden from a player",
                        "400.2",
                        format!("{oid:?} {} in {:?} unknown to {unknown:?}", name(), o.zone),
                    ));
                }
            }
        }
        for (id, _) in &c.stack_data {
            if c.objects.get(id.0).is_none_or(|o| o.zone != Zone::Stack) {
                out.push(violation(
                    "1 stack data for an object not on the stack",
                    "400.7",
                    format!("{id:?} ({:?})", c.objects.get(id.0).map(|o| o.zone)),
                ));
            }
        }
        if !c.staging.is_empty() && !proposing {
            out.push(violation(
                "1 a created token left waiting outside every zone",
                "111.1",
                format!("{:?}", c.staging),
            ));
        }
        // Physical cards: each once, all from the setup; with those that left the game, all of them.
        instances.sort_unstable();
        let before = instances.len();
        instances.dedup();
        if instances.len() != before {
            out.push(violation("1 a physical card twice", "400.1", format!("{} duplicates", before - instances.len())));
        }
        if let Some(&i) = instances.iter().find(|&&i| i >= self.checks.physical) {
            out.push(violation(
                "1 a physical card that wasn't in the game at its start",
                "400.11, 111.1",
                format!("instance {i} (setup had {})", self.checks.physical),
            ));
        }
        if instances.len() as u32 + c.left_game != self.checks.physical {
            out.push(violation(
                "1 cards appeared or vanished",
                "400.11, 800.4a",
                format!(
                    "{} in the game + {} left = {}, not {}",
                    instances.len(),
                    c.left_game,
                    instances.len() as u32 + c.left_game,
                    self.checks.physical
                ),
            ));
        }
    }

    /// Invariant 3: owners and controllers are players still in the game (800.4a); so are the
    /// players controlling other players (800.4a, 724.1).
    pub(crate) fn check_player_refs(&self, out: &mut Vec<Violation>) {
        let gone = |p: PlayerId| p.0 >= self.players() || self.player(p).lost.is_some();
        for (id, o) in self.core.objects.iter() {
            if gone(o.owner) {
                out.push(violation(
                    "3 an object owned by a player who left",
                    "800.4a",
                    format!("{:?} P{} {:?}", ObjectId(id), o.owner.0, o.zone),
                ));
            }
            if matches!(o.zone, Zone::Battlefield | Zone::Stack) && gone(o.controller) {
                out.push(violation(
                    "3 an object controlled by a player who left",
                    "800.4a",
                    format!("{:?} P{} {:?}", ObjectId(id), o.controller.0, o.zone),
                ));
            }
        }
        for (p, by, _) in &self.core.player_control {
            if gone(*by) {
                out.push(violation(
                    "3 a player controlled by a player who left",
                    "800.4a, 724.1",
                    format!("P{} by P{}", p.0, by.0),
                ));
            }
        }
    }
}
