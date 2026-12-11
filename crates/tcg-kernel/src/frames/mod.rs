//! Procedures as frames on the one continuation stack (v0.5 §5.2).
//!
//! A frame changes the game only by proposing events (a `Propose` child frame) and asks players
//! only through a decision. `step` advances the top frame; `handle` feeds a response to the frame
//! that asked.

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;

use tcg_ir::CardType;

use crate::cast::{CastFrame, PayFrame};
use crate::chars::Subject;
use crate::event::{Cause, DamageTarget, Event, LossReason, Position};
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};
use crate::interp::ProgFrame;
use crate::protocol::{DecisionKind, DeclareKind, ManaAbility, Outcome, Reason, Response};
use crate::replace::{ProposeFrame, propose};
use crate::state::{Step, Zone};
use tcg_ir::Mod;

mod attack;
mod events;
mod leave;
mod sba;
mod start;
mod turn;

const HAND_SIZE: u32 = 7; // 103.5
const MAX_HAND: usize = 7; // 402.2

#[derive(Clone, Debug)]
pub(crate) enum Frame {
    /// 103: the start of the game.
    Start {
        stage: u8,
    },
    /// 103.5: one round of mulligan declarations, then the mulligans.
    Mulligan(Mulligan),
    /// 103.6: actions from opening hands, the starting player first: the cards already offered,
    /// the one being asked about, and one revealed whose program runs next.
    OpeningHand {
        asked: Vec<ObjectId>,
        asking: Option<(ObjectId, u16, PlayerId)>,
        run: Option<(ObjectId, u16, PlayerId)>,
    },
    /// Bottom of the stack: begins each turn in turn.
    Turns,
    Turn {
        player: PlayerId,
        number: u32,
        /// Its steps to come, the next one last, with the added phase each is of (500.8; 0: none).
        plan: Vec<(Step, u32)>,
        began: bool,
    },
    Step {
        step: Step,
        stage: u8,
    },
    /// 117
    Priority {
        player: PlayerId,
        passes: u8,
        sba: bool,
    },
    /// 704.3: state-based actions until none apply. `proposed`: the log's length when the last
    /// pass proposed its actions; if the log hasn't grown since, none was performed (all were
    /// replaced or forbidden into nothing) and the check is complete.
    Sba {
        proposed: Option<usize>,
    },
    /// 704.5j: the controller keeps one of these legendary permanents.
    Legend {
        from: Vec<ObjectId>,
    },
    /// 903.9a, 704.6d: whether the owner puts this commander into the command zone.
    CommandReturn {
        object: ObjectId,
    },
    /// v0.5 §5.3.2: one batch of simultaneous events through the replacement step.
    Propose(Box<ProposeFrame>),
    /// 508.1
    Attackers {
        declared: Vec<(ObjectId, PlayerId)>,
        /// 508.1b: (attacker, planeswalker) among `declared`.
        at: Vec<(ObjectId, ObjectId)>,
    },
    /// 508.1h–j: the declared attackers' costs are being paid; unpaid, the declaration is
    /// illegal and is made again (508.1).
    AttackTax {
        declared: Vec<(ObjectId, PlayerId)>,
        at: Vec<(ObjectId, ObjectId)>,
        /// 508.1g: the attackers to be exerted.
        exert: Vec<ObjectId>,
    },
    /// 508.1g: the optional costs to attack chosen so far (each attacker that may be exerted, and
    /// whether it will be).
    AttackOptions {
        declared: Vec<(ObjectId, PlayerId)>,
        at: Vec<(ObjectId, ObjectId)>,
        exert: Vec<(ObjectId, bool)>,
    },
    /// 509.1, 802.4: the blocks declared so far, by every defending player; `by` indexes the
    /// attacked players in APNAP order (`attacked_players`): the one declaring now.
    Blockers {
        declared: Vec<(ObjectId, ObjectId)>,
        by: u8,
    },
    /// 510
    Damage(Damage),
    /// 514
    Cleanup {
        stage: u8,
    },
    /// 601, 602: casting a spell or activating an ability.
    Cast(Box<CastFrame>),
    /// 601.2g–h, 118: paying a cost.
    Pay(Box<PayFrame>),
    /// 116.2d: paying to ignore a static ability's effect.
    Ignore {
        player: PlayerId,
        source: ObjectId,
        ability: u16,
        stage: u8,
    },
    /// 605.3b: a mana ability resolving immediately.
    ManaAbility {
        player: PlayerId,
        source: ObjectId,
        ability: ManaAbility,
        stage: u8,
    },
    /// 608: the top object of the stack resolving.
    Resolve {
        object: ObjectId,
        stage: u8,
        /// The log's length as it began to resolve: what it did "this way" comes after.
        began: usize,
    },
    /// A program running (v0.5 §5.7.4).
    Program(Box<ProgFrame>),
    /// 603.3: put pending triggered abilities on the stack; `choices`: a pending order decision.
    Triggers {
        choices: Option<Vec<u32>>,
        /// 603.7b: the trigger whose event is being chosen.
        event_of: Option<u32>,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct Mulligan {
    /// Players still deciding, in turn order from the starting player.
    open: Vec<PlayerId>,
    /// Index into `open` of the next declaration.
    next: usize,
    taking: Vec<PlayerId>,
    /// After the mulligans: (player, cards still to put on the bottom), APNAP order.
    bottom: Vec<(PlayerId, u32)>,
    stage: u8,
}

#[derive(Clone, Debug)]
pub(crate) struct Damage {
    /// Assigned so far: (source, recipient, amount).
    assigned: Vec<(ObjectId, DamageTarget, u32)>,
    /// Attackers whose assignment is still to be made, in declaration order.
    todo: Vec<ObjectId>,
    /// The attacker being divided among its blockers: (attacker, blockers left, damage left).
    dividing: Option<(ObjectId, Vec<ObjectId>, u32)>,
    /// 510.4: the creatures that assign combat damage in this step (`None`: all).
    deals: Option<Vec<ObjectId>>,
    /// Blockers whose assignment is made (the loop resumes after a 510.1d division).
    divided: Vec<ObjectId>,
    /// Answers to "assign as though it weren't blocked?", by attacker.
    unblocked: Vec<(ObjectId, bool)>,
}

/// What the stack does after a frame step.
pub(crate) enum Next {
    Pop,
    Keep(Frame),
    /// Keep the frame and run `child` above it first.
    Call(Frame, Frame),
    /// Keep the frame and ask `player`.
    Ask(Frame, PlayerId, DecisionKind),
    /// Pop the frame and run `child` in its place.
    Then(Frame),
}

impl Game {
    pub(crate) fn step_frame(&mut self, frame: Frame) -> Next {
        // 725.1c: while the turn is ending, the procedures of the current step stop; the turn
        // goes on with its cleanup step.
        if self.state.ending_turn() {
            match &frame {
                Frame::Priority { .. }
                | Frame::Attackers { .. }
                | Frame::AttackOptions { .. }
                | Frame::Blockers { .. }
                | Frame::Damage(_) => {
                    return Next::Pop;
                }
                Frame::Step { step, .. } if *step != Step::Cleanup => return Next::Pop,
                Frame::Turn { player, number, plan, began } => {
                    let mut plan = plan.clone();
                    plan.retain(|(s, _)| *s == Step::Cleanup);
                    return self.step_turn(*player, *number, plan, *began);
                }
                _ => {}
            }
        }
        match frame {
            Frame::Propose(f) => self.step_propose(f),
            Frame::Start { stage } => self.step_start(stage),
            Frame::OpeningHand { asked, asking: _, run } => self.step_opening_hand(asked, run),
            Frame::Mulligan(m) => self.step_mulligan(m),
            Frame::Turns => self.step_turns(),
            Frame::Turn { player, number, plan, began } => self.step_turn(player, number, plan, began),
            Frame::Step { step, stage } => self.step_step(step, stage),
            Frame::Priority { player, passes, sba } => {
                // 800.4a, 800.4j: a player who left doesn't receive priority (the active player
                // included): the next player in turn order still in the game does.
                if self.state.player(player).lost.is_some() {
                    let next = self.state.turn_order_from(player).first().copied().unwrap_or(player);
                    return Next::Keep(Frame::Priority { player: next, passes, sba });
                }
                if sba {
                    // 117.5: state-based actions before a player receives priority.
                    Next::Call(Frame::Priority { player, passes, sba: false }, Frame::Sba { proposed: None })
                } else if !self.state.triggers().is_empty() {
                    // 603.3: triggered abilities go on the stack before a player receives priority;
                    // then state-based actions are checked again (117.5).
                    Next::Call(
                        Frame::Priority { player, passes: 0, sba: true },
                        Frame::Triggers { choices: None, event_of: None },
                    )
                } else {
                    Next::Ask(Frame::Priority { player, passes, sba }, player, DecisionKind::Priority)
                }
            }
            // 903.9a, 704.6d: a commander put into a graveyard or exile since the last check: its
            // owner may put it into the command zone (a state-based action with a choice).
            Frame::Sba { .. } if let Some(object) = self.state.commander_returns().first().copied() => {
                Next::Call(Frame::Sba { proposed: None }, Frame::CommandReturn { object })
            }
            Frame::CommandReturn { object } => {
                let owner = self.state.commander_of(object).expect("a commander");
                Next::Ask(
                    Frame::CommandReturn { object },
                    owner,
                    DecisionKind::YesNo { reason: Reason::CommandZone(object) },
                )
            }
            // 704.5j: the legend rule needs the controller's choice.
            Frame::Sba { .. } if self.legend_violation().is_some() => {
                let (_, from) = self.legend_violation().expect("violation");
                Next::Call(Frame::Sba { proposed: None }, Frame::Legend { from })
            }
            Frame::Legend { from } => {
                let controller = self.controller(from[0]);
                let kind = DecisionKind::ChooseObject {
                    reason: Reason::LegendRule,
                    from: from.clone(),
                    remaining: 1,
                    can_stop: false,
                };
                Next::Ask(Frame::Legend { from }, controller, kind)
            }
            Frame::Sba { proposed } => {
                // 704.5b: this check sees the draws from an empty library made since the last one,
                // and only those (a loss replaced or forbidden now isn't found again later).
                let events = self.sba_events();
                self.state.sba_checked();
                match events {
                    // 603.8: with no state-based action left, state triggers. 704.3: also when the
                    // last pass performed none of the actions it found (each replaced or forbidden
                    // into nothing: a creature that can't be destroyed with lethal damage): the
                    // check is complete, not repeated forever (found by the step-6 invariant 2b).
                    events if events.is_empty() || proposed == Some(self.state.log().len()) => {
                        self.sba_done();
                        match self.state_triggers() {
                            t if t.is_empty() => Next::Pop,
                            t => Next::Then(propose(Cause::Procedure, t)),
                        }
                    }
                    events => {
                        // Checked mode (step 6, 2b): 704.3 repeats the check only after actions
                        // were performed.
                        self.sba_pass(&events);
                        Next::Call(
                            Frame::Sba { proposed: Some(self.state.log().len()) },
                            Frame::Propose(Box::new(ProposeFrame::mixed(events, None))),
                        )
                    }
                }
            }
            Frame::AttackOptions { declared, at, exert } => self.attack_options(declared, at, exert),
            Frame::AttackTax { declared, at, exert } => {
                if self.last_pay.take() == Some(true) {
                    self.finish_attackers(declared, at, exert)
                } else {
                    Next::Keep(Frame::Attackers { declared: Vec::new(), at: Vec::new() })
                }
            }
            Frame::Attackers { declared, at } => {
                if self.attack_candidates(&declared).is_empty() {
                    self.attack_options(declared, at, Vec::new())
                } else {
                    let active = self.state.active();
                    Next::Ask(Frame::Attackers { declared, at }, active, DecisionKind::Declare(DeclareKind::Attackers))
                }
            }
            Frame::Blockers { declared, by } => {
                // 802.4: each attacked player in APNAP order declares all their blocks.
                let Some(&defender) = self.attacked_players().get(usize::from(by)) else {
                    return self.finish_blockers(declared);
                };
                if self.block_choices(defender, &self.own_blocks(defender, &declared)).0.is_empty() {
                    Next::Keep(Frame::Blockers { declared, by: by + 1 })
                } else {
                    Next::Ask(Frame::Blockers { declared, by }, defender, DecisionKind::Declare(DeclareKind::Blockers))
                }
            }
            Frame::Damage(d) => self.step_damage(d),
            Frame::Cleanup { stage } => self.step_cleanup(stage),
            Frame::Cast(c) => self.step_cast(c),
            Frame::Pay(f) => self.step_pay(f),
            Frame::ManaAbility { player, source, ability, stage } => {
                self.step_mana_ability(player, source, ability, stage)
            }
            Frame::Ignore { player, source, ability, stage } => self.step_ignore(player, source, ability, stage),
            Frame::Resolve { object, stage, began } => self.step_resolve(object, stage, began),
            Frame::Program(f) => {
                let next = self.step_program(f);
                self.join_replaced(next)
            }
            Frame::Triggers { .. } => self.step_triggers(),
        }
    }

    /// Feed a validated response to the frame that asked.
    pub(crate) fn handle(&mut self, frame: Frame, r: Response) -> Next {
        match (frame, r) {
            (Frame::Start { stage }, Response::Player(p)) => {
                Next::Call(Frame::Start { stage }, propose(Cause::Procedure, vec![Event::StartingPlayer { player: p }]))
            }
            // 103.6b: reveal it (it stays revealed until the first turn begins), then its program.
            (Frame::OpeningHand { mut asked, asking: Some((card, ability, p)), .. }, Response::Bool(reveal)) => {
                asked.push(card);
                if !reveal {
                    return Next::Keep(Frame::OpeningHand { asked, asking: None, run: None });
                }
                let to = crate::ids::PlayerSet::all(self.state.players());
                Next::Call(
                    Frame::OpeningHand { asked, asking: None, run: Some((card, ability, p)) },
                    propose(Cause::Procedure, vec![Event::Reveal { objects: vec![card], to }]),
                )
            }
            (Frame::Mulligan(mut m), Response::Bool(take)) if m.stage == 0 => {
                if take {
                    m.taking.push(m.open[m.next]);
                }
                m.next += 1;
                Next::Keep(Frame::Mulligan(m))
            }
            (Frame::Mulligan(mut m), Response::Object(card)) => {
                m.bottom[0].1 -= 1;
                Next::Call(
                    Frame::Mulligan(m),
                    propose(Cause::Mulligan, vec![move_to(card, Zone::Library, Position::Bottom)]),
                )
            }
            (Frame::Priority { player, passes, .. }, Response::Pass) => {
                let alive = self.state.turn_order_from(player);
                if usize::from(passes) + 1 >= alive.len() {
                    // 117.4: all passed in succession: the top of the stack resolves (then the
                    // active player receives priority, 117.3b), or the step ends.
                    match self.state.stack().last().copied() {
                        Some(object) => Next::Call(
                            Frame::Priority { player: self.state.active(), passes: 0, sba: true },
                            Frame::Resolve { object, stage: 0, began: self.state.log().len() },
                        ),
                        None => Next::Pop,
                    }
                } else {
                    let next = alive.get(1).copied().unwrap_or(player);
                    Next::Keep(Frame::Priority { player: next, passes: passes + 1, sba: true })
                }
            }
            // 117.3c: after casting or activating, the same player receives priority.
            (Frame::Priority { player, .. }, Response::Cast(card)) => {
                let cast = self.begin_cast(player, card);
                Next::Call(Frame::Priority { player, passes: 0, sba: true }, cast)
            }
            (Frame::Priority { player, .. }, Response::Activate { source, card, ability, nth }) => {
                let act = self.begin_activate(player, source, card, ability, nth);
                Next::Call(Frame::Priority { player, passes: 0, sba: true }, act)
            }
            // 116.2d; 116.3: the player receives priority again.
            (Frame::Priority { player, .. }, Response::Ignore { source, ability }) => Next::Call(
                Frame::Priority { player, passes: 0, sba: true },
                Frame::Ignore { player, source, ability, stage: 0 },
            ),
            (Frame::Priority { player, .. }, Response::ActivateMana { source, ability }) => Next::Call(
                Frame::Priority { player, passes: 0, sba: true },
                Frame::ManaAbility { player, source, ability, stage: 0 },
            ),
            (Frame::Cast(c), r) => self.handle_cast(c, r),
            (Frame::Pay(f), r) => self.handle_pay(f, r),
            (Frame::Program(f), r) => self.handle_program(f, r),
            (Frame::Propose(f), r) => self.handle_propose(f, r),
            (Frame::Triggers { event_of: Some(i), .. }, Response::Number(n)) => self.choose_trigger_event(i, n),
            (Frame::Triggers { choices: Some(v), .. }, Response::Number(n)) => self.put_trigger(v[n as usize]),
            // 116.2b, 702.37e: pay the morph cost, then turn it face up; no stack, and the player
            // receives priority again (117.3c).
            (Frame::Priority { player, .. }, Response::TurnFaceUp(object)) => {
                let (cost, mega) = self.face_up_cost(object).expect("a cost to turn it face up");
                Next::Call(
                    Frame::Priority { player, passes: 0, sba: true },
                    Frame::Program(Box::new(turn_face_up(object, player, cost, mega))),
                )
            }
            // 709.5e, 116.2m: pay the half's mana cost, then it's unlocked; no stack (117.3c).
            (Frame::Priority { player, .. }, Response::UnlockDoor { object, half }) => {
                // 709.5b: a permanent copying a Room has its halves too.
                let card = self.chars(object).map_or(self.state.object(object).expect("a Room").card, |c| c.card);
                let (l, r) = self.db.halves_of(card).expect("a Room");
                let d = self.db.def(if half == 0 { l } else { r });
                let cost = tcg_ir::Cost { mana: Some(d.mana_cost.unwrap_or_default()), parts: Vec::new() };
                Next::Call(
                    Frame::Priority { player, passes: 0, sba: true },
                    Frame::Program(Box::new(unlock_door(object, player, cost, half))),
                )
            }
            (Frame::Priority { player, .. }, r @ (Response::PlayLand(_) | Response::PlayLandBack(_))) => {
                let (Response::PlayLand(card) | Response::PlayLandBack(card)) = r else { unreachable!() };
                // 712.3: a modal double-faced card's land back face is turned up as the land is
                // played, before its move is proposed: replacement effects see the face that will
                // enter (614.12: the back face's "enters tapped").
                if matches!(r, Response::PlayLandBack(_)) {
                    let batch = self.state.new_batch();
                    let env = self.state.envelope(batch, Cause::PlayLand, Event::Transform { object: card });
                    let _ = self.state.apply(&self.db, env);
                }
                // 116.2a; 117.3c: the player receives priority again.
                Next::Call(
                    Frame::Priority { player, passes: 0, sba: true },
                    // 305.1: under the control of the player who plays it.
                    propose(
                        Cause::PlayLand,
                        vec![Event::Move {
                            object: card,
                            card: None,
                            from: Zone::Battlefield,
                            to: Zone::Battlefield,
                            position: Position::Top,
                            tapped: false,
                            controller: Some(player),
                            new: None,
                        }],
                    ),
                )
            }
            (Frame::Attackers { mut declared, at }, Response::Attack { attacker, defender }) => {
                declared.push((attacker, defender));
                Next::Keep(Frame::Attackers { declared, at })
            }
            (Frame::Attackers { mut declared, mut at }, Response::AttackPlaneswalker { attacker, planeswalker }) => {
                declared.push((attacker, self.controller(planeswalker)));
                at.push((attacker, planeswalker));
                Next::Keep(Frame::Attackers { declared, at })
            }
            (Frame::Attackers { declared, at }, Response::Done) => self.attack_options(declared, at, Vec::new()),
            (Frame::AttackOptions { declared, at, mut exert }, Response::Bool(yes)) => {
                let next = declared.iter().map(|d| d.0).find(|&a| {
                    !exert.iter().any(|e| e.0 == a)
                        && self
                            .legal_mods(crate::chars::Subject::Object(a))
                            .iter()
                            .any(|(m, _)| *m == Mod::MayExertAsAttacks)
                });
                exert.extend(next.map(|a| (a, yes)));
                Next::Keep(Frame::AttackOptions { declared, at, exert })
            }
            // 704.5j: the rest are put into their owners' graveyards.
            (Frame::CommandReturn { object }, Response::Bool(yes)) => {
                let e =
                    if yes { move_to(object, Zone::Command, Position::Top) } else { Event::CommanderStays { object } };
                Next::Then(propose(Cause::Sba, alloc::vec![e]))
            }
            (Frame::Legend { from }, Response::Object(keep)) => {
                let events = from
                    .into_iter()
                    .filter(|&o| o != keep)
                    .map(|o| move_to(o, Zone::Graveyard, Position::Top))
                    .collect();
                Next::Then(propose(Cause::Sba, events))
            }
            (Frame::Blockers { mut declared, by }, Response::Block { blocker, attacker }) => {
                declared.push((blocker, attacker));
                Next::Keep(Frame::Blockers { declared, by })
            }
            (Frame::Blockers { declared, by }, Response::Done) => Next::Keep(Frame::Blockers { declared, by: by + 1 }),
            (Frame::Damage(mut d), Response::Bool(yes)) => {
                let attacker = d.todo[0];
                d.unblocked.push((attacker, yes));
                Next::Keep(Frame::Damage(d))
            }
            (Frame::Damage(mut d), Response::Number(n)) => {
                let (attacker, mut blockers, left) = d.dividing.take().expect("dividing damage");
                let first = blockers.remove(0);
                if n > 0 {
                    d.assigned.push((attacker, DamageTarget::Object(first), n));
                }
                d.dividing = Some((attacker, blockers, left - n));
                Next::Keep(Frame::Damage(d))
            }
            // 514.1: the player discards to their maximum hand size: a discard (701.9a), which
            // "whenever a player discards" sees (found in census c2), that no effect causes.
            (Frame::Cleanup { stage }, Response::Object(card)) => Next::Call(
                Frame::Cleanup { stage },
                propose(Cause::Cleanup, vec![move_to(card, Zone::Graveyard, Position::Top)]),
            ),
            (frame, r) => unreachable!("validated response {r:?} for frame {frame:?}"),
        }
    }

    pub(crate) fn legal_into(&self, frame: &Frame, kind: &DecisionKind, out: &mut Vec<Response>) {
        match kind {
            DecisionKind::ChoosePlayer { among, .. } => out.extend(among.iter().map(|&p| Response::Player(p))),
            DecisionKind::YesNo { .. } => out.extend([Response::Bool(false), Response::Bool(true)]),
            // A cost's choice (sacrifice, discard, exile): what paying allows (601.2h: not the
            // source while another part needs it), each once, and Cancel.
            // With can_stop (702.122a crew: the power is enough), Done ends the choice.
            DecisionKind::ChooseObject { can_stop, .. } if matches!(frame, Frame::Pay(_)) => {
                let Frame::Pay(f) = frame else { unreachable!() };
                let mut pay = Vec::new();
                self.legal_pay(f, &mut pay);
                for r in pay {
                    let keep =
                        matches!(r, Response::Object(_) | Response::Cancel) || (*can_stop && r == Response::Done);
                    if keep && !out.contains(&r) {
                        out.push(r);
                    }
                }
            }
            DecisionKind::ChooseObject { from, can_stop, .. } => {
                out.extend(from.iter().map(|&o| Response::Object(o)));
                if *can_stop {
                    out.push(Response::Done);
                }
            }
            DecisionKind::Attacking { among, .. } => out.extend(among.iter().map(|&t| Response::Target(t))),
            DecisionKind::ChooseTarget { among, .. } => {
                out.extend(among.iter().map(|&t| Response::Target(t)));
                if let DecisionKind::ChooseTarget { can_stop: true, .. } = kind {
                    out.push(Response::Done);
                }
                // Abandoning (734) is for a spell or ability being cast or activated.
                if matches!(frame, Frame::Cast(c) if !c.is_trigger()) {
                    out.push(Response::Cancel);
                }
            }
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => {
                if let Frame::Pay(f) = frame {
                    self.legal_pay(f, out);
                }
            }
            // 700.2: "choose two": only sets of exactly that many modes; 702.42a, with entwine, as many
            // as the spell says (one, or N), or all of them.
            DecisionKind::ChooseNumber { reason: Reason::Mode, min, max }
                if let Frame::Cast(c) = frame
                    && let Some(h) = self.frame_header(c)
                    && (h.modes_count.is_some() || h.entwine) =>
            {
                let n = u32::from(h.modes_count.unwrap_or(1));
                let all = (1u32 << h.modes) - 1;
                let sets: Vec<u32> = (*min..=*max).filter(|&m| m.count_ones() == n || h.entwine && m == all).collect();
                let ok: Vec<u32> = sets.iter().copied().filter(|&m| self.mode_targets_possible(c, m)).collect();
                out.extend(if ok.is_empty() { sets } else { ok }.into_iter().map(Response::Number));
            }
            // 700.2: "choose up to N": sets of at most N modes (none only for a triggered ability,
            // 700.2b, which the question's minimum says); a mode whose targets can't be chosen
            // only when no set's can (601.2c).
            DecisionKind::ChooseNumber { reason: Reason::Mode, min, max }
                if let Frame::Cast(c) = frame
                    && let Some(h) = self.frame_header(c)
                    && let Some(n) = h.modes_up_to =>
            {
                let sets: Vec<u32> = (*min..=*max).filter(|&m| m.count_ones() <= u32::from(n)).collect();
                let ok: Vec<u32> = sets.iter().copied().filter(|&m| self.mode_targets_possible(c, m)).collect();
                out.extend(if ok.is_empty() { sets } else { ok }.into_iter().map(Response::Number));
            }
            // 601.2c: a mode whose targets can't be chosen only when no mode's can.
            DecisionKind::ChooseNumber { reason: Reason::Mode, min, max } if let Frame::Cast(c) = frame => {
                let ok: Vec<u32> = (*min..=*max).filter(|&m| self.mode_targets_possible(c, m)).collect();
                out.extend(if ok.is_empty() { (*min..=*max).collect() } else { ok }.into_iter().map(Response::Number));
            }
            DecisionKind::ChooseNumber { reason: Reason::ChooseX, min, max } if let Frame::Cast(c) = frame => {
                let ok: Vec<u32> = (*min..=*max).filter(|&x| self.x_targets_possible(c, x)).collect();
                out.extend(if ok.is_empty() { (*min..=*max).collect() } else { ok }.into_iter().map(Response::Number));
            }
            DecisionKind::ChooseNumber { min, max, .. } => out.extend((*min..=*max).map(Response::Number)),
            DecisionKind::Priority => {
                out.push(Response::Pass);
                if let Frame::Priority { player, .. } = frame {
                    out.extend(self.playable_lands(*player).into_iter().map(Response::PlayLand));
                    out.extend(self.playable_land_backs(*player).into_iter().map(Response::PlayLandBack));
                    out.extend(self.turnable_face_up(*player).into_iter().map(Response::TurnFaceUp));
                    out.extend(
                        self.unlockable_doors(*player)
                            .into_iter()
                            .map(|(object, half)| Response::UnlockDoor { object, half }),
                    );
                    out.extend(self.castable(*player).into_iter().map(Response::Cast));
                    out.extend(
                        self.activatable(*player).into_iter().map(|(source, card, ability, nth)| Response::Activate {
                            source,
                            card,
                            ability,
                            nth,
                        }),
                    );
                    out.extend(
                        self.mana_abilities(*player)
                            .into_iter()
                            .map(|(source, ability)| Response::ActivateMana { source, ability }),
                    );
                    out.extend(
                        self.ignorable(*player)
                            .into_iter()
                            .map(|(source, ability)| Response::Ignore { source, ability }),
                    );
                }
            }
            DecisionKind::Declare(DeclareKind::Attackers) => {
                if let Frame::Attackers { declared, .. } = frame {
                    let defenders = self.defending_players();
                    // 508.1b: planeswalkers the defending players control can be attacked too.
                    let walkers: Vec<ObjectId> = self
                        .state
                        .battlefield()
                        .iter()
                        .copied()
                        .filter(|&o| {
                            self.chars(o)
                                .is_some_and(|c| c.is(CardType::Planeswalker) && defenders.contains(&c.controller))
                        })
                        .collect();
                    // 508.1d: each creature's attack must obey as many requirements as any attack of
                    // it that the restrictions allow and that has no cost; only those are offered,
                    // and the declaration can't end while one that could obey some isn't attacking.
                    // (No restriction spans several attackers, so each creature is judged alone.)
                    let mut required = false;
                    for a in self.attack_candidates(declared) {
                        let mods = self.legal_mods_env(Subject::Object(a));
                        let mut anywhere = 0;
                        let mut at: Vec<crate::value::Value> = Vec::new();
                        // 701.15d: each player that goaded it counts once.
                        let mut goaders: Vec<PlayerId> = Vec::new();
                        for (m, ctx, env) in &mods {
                            match m {
                                Mod::MustAttack(None) => anywhere += 1,
                                Mod::MustAttack(Some(e)) => at.push(self.eval(*ctx, env, e)),
                                Mod::Goaded(e) => goaders.extend(self.eval(*ctx, env, e).players()),
                                _ => {}
                            }
                        }
                        goaders.sort();
                        goaders.dedup();
                        // "Attack each combat if able and attack a player other than you if able"
                        // without goading (Kardur): each such effect is a requirement of its own.
                        for (m, ctx, env) in &mods {
                            if let Mod::MustAttackOtherThan(e) = m {
                                goaders.extend(self.eval(*ctx, env, e).players());
                            }
                        }
                        // 701.15b: goaded: it attacks if able, and a player other than that goader if
                        // able (a planeswalker is no player).
                        let obeyed = |r: &Response| {
                            let goads = match r {
                                Response::Attack { defender, .. } => {
                                    goaders.iter().map(|g| if g == defender { 1 } else { 2 }).sum::<usize>()
                                }
                                _ => goaders.len(),
                            };
                            let aimed = at.iter().filter(|v| match r {
                                Response::Attack { defender, .. } => v.players().contains(defender),
                                Response::AttackPlaneswalker { planeswalker, .. } => v.objects().contains(planeswalker),
                                _ => false,
                            });
                            anywhere + goads + aimed.count()
                        };
                        let options: Vec<(Response, PlayerId)> = defenders
                            .iter()
                            .map(|&d| (Response::Attack { attacker: a, defender: d }, d))
                            .chain(walkers.iter().map(|&w| {
                                (Response::AttackPlaneswalker { attacker: a, planeswalker: w }, self.controller(w))
                            }))
                            .filter(|(_, d)| self.may_attack(a, *d))
                            .collect();
                        let most = if anywhere == 0 && at.is_empty() && goaders.is_empty() {
                            0
                        } else {
                            options
                                .iter()
                                .filter(|(_, d)| self.attack_cost(&[(a, *d)]).is_none())
                                .map(|(r, _)| obeyed(r))
                                .max()
                                .unwrap_or(0)
                        };
                        required |= most > 0;
                        out.extend(options.into_iter().map(|x| x.0).filter(|r| obeyed(r) >= most));
                    }
                    if !required {
                        out.push(Response::Done);
                    }
                } else {
                    out.push(Response::Done);
                }
            }
            DecisionKind::Declare(DeclareKind::Blockers) => {
                if let Frame::Blockers { declared, by } = frame {
                    // 509.1b–c: only pairs that can lead to a legal declaration; Done when legal.
                    // 802.4b: each defending player's declaration is judged on its own.
                    let defender =
                        self.attacked_players().get(usize::from(*by)).copied().unwrap_or(self.state.active());
                    let (pairs, done) = self.block_choices(defender, &self.own_blocks(defender, declared));
                    out.extend(pairs.into_iter().map(|(b, a)| Response::Block { blocker: b, attacker: a }));
                    if done {
                        out.push(Response::Done);
                    }
                } else {
                    out.push(Response::Done);
                }
            }
        }
    }

    /// 305.2, 116.2a: the active player, a main phase, an empty stack, a land drop left.
    fn playable_lands(&self, p: PlayerId) -> Vec<ObjectId> {
        let st = &self.state;
        // 305.1: from the hand, or from elsewhere when an effect lets the player play the card.
        let exiled = self.playable_elsewhere(p);
        st.player(p)
            .hand
            .iter()
            .copied()
            .chain(exiled)
            .filter(|&o| st.object(o).is_some_and(|x| self.db.def(x.card).has_type(CardType::Land)))
            .filter(|&o| self.land_check(p).is_ok() && !self.land_forbidden(p, o, crate::cast::CastFace::Front))
            .collect()
    }

    /// 305.1, 101.2: whether a rule says `p` can't play `o` as a land: "can't play lands [matching]", judged on
    /// the face it would be played as, in the zone it is in ("land cards from graveyards").
    pub(crate) fn land_forbidden(&self, p: PlayerId, o: ObjectId, face: crate::cast::CastFace) -> bool {
        self.legal_mods_env(Subject::Player(p)).iter().any(|(m, ctx, env)| {
            let Mod::CantPlayLands(pred) = m else { return false };
            let as_played = |id: ObjectId| {
                let c = self.chars(id);
                if id == o { self.chars_as_cast(id, c, face, p) } else { c }
            };
            self.matches_in(&as_played, *ctx, env, o, pred)
        })
    }

    /// The cards in exile and graveyards an effect lets `p` play as lands.
    fn playable_elsewhere(&self, p: PlayerId) -> Vec<ObjectId> {
        let st = &self.state;
        let graveyards = (0..st.players()).flat_map(|q| st.player(PlayerId(q)).graveyard.iter());
        let land = |&o: &ObjectId| {
            st.object(o).is_some_and(|x| self.db.def(x.card).has_type(CardType::Land) || self.land_back(x.card))
        };
        let top = st.player(p).library.last().filter(|_| self.lands_from_top(p));
        st.exile()
            .iter()
            .chain(graveyards)
            .chain(top)
            .copied()
            .filter(land)
            .filter(|&o| self.may_play_land(p, o))
            .collect()
    }

    /// 712.3, 305.1: a modal double-faced card whose back face is a land may be played back face
    /// up (and front face up too if the front is a land: the Pathways).
    pub(crate) fn land_back(&self, card: crate::db::CardId) -> bool {
        self.db.def(card).modal && self.db.back_of(card).is_some_and(|b| self.db.def(b).has_type(CardType::Land))
    }

    /// The cards `p` may play now as their land back face.
    fn playable_land_backs(&self, p: PlayerId) -> Vec<ObjectId> {
        if self.land_check(p).is_err() {
            return Vec::new();
        }
        let st = &self.state;
        let exiled = self.playable_elsewhere(p);
        st.player(p)
            .hand
            .iter()
            .copied()
            .chain(exiled)
            .filter(|&o| st.object(o).is_some_and(|x| self.land_back(x.card)))
            .filter(|&o| !self.land_forbidden(p, o, crate::cast::CastFace::Back))
            .collect()
    }

    /// Why `p` can't play a land now (305.1, 305.2), or `Ok`.
    /// 305.2: whether a player has a land play left this turn: one, plus additional land plays
    /// from effects. Shared by playing a land from priority and during resolution (audit S9).
    pub(crate) fn land_play_left(&self, p: PlayerId) -> bool {
        let extra: u32 = self
            .legal_mods(Subject::Player(p))
            .iter()
            .map(|(m, _)| match m {
                Mod::ExtraLandDrops(n) => *n,
                _ => 0,
            })
            .sum();
        self.state.player(p).lands_played <= extra
    }

    pub(crate) fn land_check(&self, p: PlayerId) -> Result<(), crate::cast::Unplayable> {
        use crate::cast::Unplayable;
        let st = &self.state;
        if p != st.active() {
            Err(Unplayable::NotYourTurn)
        } else if !st.step().is_some_and(Step::is_main) {
            Err(Unplayable::NotMainPhase)
        } else if !st.stack().is_empty() {
            Err(Unplayable::LandStackNotEmpty)
        } else if !self.land_play_left(p) {
            Err(Unplayable::LandPlayed)
        } else {
            Ok(())
        }
    }
}

pub(crate) fn move_to(object: ObjectId, to: Zone, position: Position) -> Event {
    Event::Move { object, card: None, from: to, to, position, tapped: false, controller: None, new: None }
}

// -------------------------------------------------------------------------------------------
// After a batch (v0.5 §5.3.2 steps 4 and 6)

/// The one-way conditions in a program's `effect` statements (S4).
pub(crate) fn whiles(stmts: &[tcg_ir::Stmt], out: &mut Vec<tcg_ir::Expr>) {
    use tcg_ir::Stmt;
    for s in stmts {
        match s {
            Stmt::Effect { duration: tcg_ir::Duration::While(c), .. } => out.push(c.clone()),
            Stmt::As { stmt, .. } => whiles(core::slice::from_ref(stmt), out),
            Stmt::May { body, .. } | Stmt::ForEach { body, .. } | Stmt::Together(body) => whiles(body, out),
            Stmt::If { then, otherwise, .. } => {
                whiles(then, out);
                whiles(otherwise, out);
            }
            _ => {}
        }
    }
}

/// 702.37e: "pay [the morph cost], then turn it face up", as a kernel-made program (the cost is
/// bound as a given cost: its payer is the controller).
/// 702.37b, 708.11: with a megamorph cost, a +1/+1 counter is put on it as it is turned face up.
fn turn_face_up(object: ObjectId, player: PlayerId, cost: tcg_ir::Cost, mega: bool) -> crate::interp::ProgFrame {
    use tcg_ir::{Bind, BindKind, CostPart, Expr, Header, Program, Stmt, Verb};
    let program = Program {
        header: Header::default(),
        body: alloc::vec![
            Stmt::As {
                bind: Bind(0),
                stmt: alloc::boxed::Box::new(Stmt::Pay {
                    cost: tcg_ir::Cost { mana: None, parts: alloc::vec![CostPart::Given(Expr::Var(Bind(1)))] },
                    by: Expr::You,
                    optional: false,
                }),
            },
            Stmt::If {
                cond: Expr::Var(Bind(0)),
                then: mega
                    .then(|| Stmt::Verb(Verb::PutCounters {
                        objs: Expr::This,
                        kind: "+1/+1".into(),
                        n: Expr::Int(1),
                        by: None
                    }))
                    .into_iter()
                    .chain([Stmt::Verb(Verb::TurnFace { objs: Expr::This, down: false })])
                    .collect(),
                otherwise: Vec::new(),
            },
        ],
        binds: alloc::vec![BindKind::Result, BindKind::Result],
    };
    let ctx = crate::interp::Ctx { this: object, you: player, it: None };
    let env = alloc::vec![crate::Value::None, crate::Value::Cost(alloc::sync::Arc::new(cost))];
    crate::interp::ProgFrame::rule(crate::interp::Prog::Rule(alloc::sync::Arc::new(program)), ctx, env)
}

/// 709.5e: the unlock special action: pay the half's mana cost; if paid, unlock it.
fn unlock_door(object: ObjectId, player: PlayerId, cost: tcg_ir::Cost, half: u8) -> crate::interp::ProgFrame {
    use tcg_ir::{Bind, BindKind, CostPart, Expr, Header, Program, Stmt, Verb};
    let program = Program {
        header: Header::default(),
        body: alloc::vec![
            Stmt::As {
                bind: Bind(0),
                stmt: alloc::boxed::Box::new(Stmt::Pay {
                    cost: tcg_ir::Cost { mana: None, parts: alloc::vec![CostPart::Given(Expr::Var(Bind(1)))] },
                    by: Expr::You,
                    optional: false,
                }),
            },
            Stmt::If {
                cond: Expr::Var(Bind(0)),
                then: alloc::vec![Stmt::Verb(Verb::UnlockDoor(Expr::This, half))],
                otherwise: Vec::new(),
            },
        ],
        binds: alloc::vec![BindKind::Result, BindKind::Result],
    };
    let ctx = crate::interp::Ctx { this: object, you: player, it: None };
    let env = alloc::vec![crate::Value::None, crate::Value::Cost(alloc::sync::Arc::new(cost))];
    crate::interp::ProgFrame::rule(crate::interp::Prog::Rule(alloc::sync::Arc::new(program)), ctx, env)
}
