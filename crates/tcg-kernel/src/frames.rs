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
        plan: Vec<Step>,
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
    /// 704.3: state-based actions until none apply.
    Sba,
    /// 704.5j: the controller keeps one of these legendary permanents.
    Legend {
        from: Vec<ObjectId>,
    },
    /// v0.5 §5.3.2: one batch of simultaneous events through the replacement step.
    Propose(Box<ProposeFrame>),
    /// 508.1
    Attackers {
        declared: Vec<(ObjectId, PlayerId)>,
        /// 508.1b: (attacker, planeswalker) among `declared`.
        at: Vec<(ObjectId, ObjectId)>,
    },
    /// 509.1
    Blockers {
        declared: Vec<(ObjectId, ObjectId)>,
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
    },
    /// A program running (v0.5 §5.7.4).
    Program(Box<ProgFrame>),
    /// 603.3: put pending triggered abilities on the stack; `choices`: a pending order decision.
    Triggers {
        choices: Option<Vec<u32>>,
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
    fn hand(&self, p: PlayerId) -> Vec<ObjectId> {
        self.state.player(p).hand.clone()
    }

    fn opponents(&self, p: PlayerId) -> Vec<PlayerId> {
        self.state.turn_order_from(p).into_iter().filter(|&q| q != p).collect()
    }

    // ---------------------------------------------------------------------------------------
    // Stepping

    pub(crate) fn step_frame(&mut self, frame: Frame) -> Next {
        // 725.1c: while the turn is ending, the procedures of the current step stop; the turn
        // goes on with its cleanup step.
        if self.state.ending_turn() {
            match &frame {
                Frame::Priority { .. } | Frame::Attackers { .. } | Frame::Blockers { .. } | Frame::Damage(_) => {
                    return Next::Pop;
                }
                Frame::Step { step, .. } if *step != Step::Cleanup => return Next::Pop,
                Frame::Turn { player, number, plan, began } => {
                    let plan: Vec<Step> = plan.iter().copied().filter(|s| *s == Step::Cleanup).collect();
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
                if sba {
                    // 117.5: state-based actions before a player receives priority.
                    Next::Call(Frame::Priority { player, passes, sba: false }, Frame::Sba)
                } else if !self.state.triggers().is_empty() {
                    // 603.3: triggered abilities go on the stack before a player receives priority;
                    // then state-based actions are checked again (117.5).
                    Next::Call(Frame::Priority { player, passes: 0, sba: true }, Frame::Triggers { choices: None })
                } else {
                    Next::Ask(Frame::Priority { player, passes, sba }, player, DecisionKind::Priority)
                }
            }
            // 704.5j: the legend rule needs the controller's choice.
            Frame::Sba if self.legend_violation().is_some() => {
                let (_, from) = self.legend_violation().expect("violation");
                Next::Call(Frame::Sba, Frame::Legend { from })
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
            Frame::Sba => match self.sba_events() {
                // 603.8: with no state-based action left, state triggers.
                events if events.is_empty() => match self.state_triggers() {
                    t if t.is_empty() => Next::Pop,
                    t => Next::Then(propose(Cause::Procedure, t)),
                },
                events => Next::Call(Frame::Sba, Frame::Propose(Box::new(ProposeFrame::mixed(events)))),
            },
            Frame::Attackers { declared, at } => {
                if self.attack_candidates(&declared).is_empty() {
                    self.finish_attackers(declared, at)
                } else {
                    let active = self.state.active();
                    Next::Ask(Frame::Attackers { declared, at }, active, DecisionKind::Declare(DeclareKind::Attackers))
                }
            }
            Frame::Blockers { declared } => {
                let defender = self.defending_player();
                if self.block_choices(&declared).0.is_empty() {
                    self.finish_blockers(declared)
                } else {
                    Next::Ask(Frame::Blockers { declared }, defender, DecisionKind::Declare(DeclareKind::Blockers))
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
            Frame::Resolve { object, stage } => self.step_resolve(object, stage),
            Frame::Program(f) => self.step_program(f),
            Frame::Triggers { .. } => self.step_triggers(),
        }
    }

    /// 103.1–103.5
    fn step_start(&mut self, stage: u8) -> Next {
        let n = self.state.players();
        match stage {
            // 103.1: a random player chooses who takes the first turn.
            0 => Next::Call(
                Frame::Start { stage: 1 },
                propose(Cause::Procedure, vec![Event::ChooserDetermined { player: PlayerId(n) }]),
            ),
            1 => {
                let chooser = self.state.chooser().unwrap_or(PlayerId(0));
                let among = (0..n).map(PlayerId).collect();
                Next::Ask(
                    Frame::Start { stage: 2 },
                    chooser,
                    DecisionKind::ChoosePlayer { reason: Reason::StartingPlayer, among },
                )
            }
            // 103.3: shuffle every library.
            2 => Next::Call(
                Frame::Start { stage: 3 },
                propose(Cause::Procedure, (0..n).map(|p| Event::Shuffle { player: PlayerId(p) }).collect()),
            ),
            // 103.5: opening hands, drawn simultaneously.
            3 => {
                let first = self.state.starting_player().unwrap_or(PlayerId(0));
                let mut draws = Vec::new();
                for p in self.state.turn_order_from(first) {
                    draws.extend((0..HAND_SIZE).map(|_| Event::Draw { player: p, card: None }));
                }
                Next::Call(Frame::Start { stage: 4 }, propose(Cause::Procedure, draws))
            }
            4 => {
                let first = self.state.starting_player().unwrap_or(PlayerId(0));
                let open = self.state.turn_order_from(first);
                Next::Call(
                    Frame::Start { stage: 5 },
                    Frame::Mulligan(Mulligan { open, next: 0, taking: Vec::new(), bottom: Vec::new(), stage: 0 }),
                )
            }
            // 103.6: once the mulligans are done, actions from opening hands.
            5 => {
                Next::Call(Frame::Start { stage: 6 }, Frame::OpeningHand { asked: Vec::new(), asking: None, run: None })
            }
            _ => Next::Pop,
        }
    }

    /// 103.6, 103.6b: offer each card with an opening-hand ability once, the starting player's
    /// first, then each other player's in turn order; a revealed card's program runs.
    fn step_opening_hand(&mut self, asked: Vec<ObjectId>, run: Option<(ObjectId, u16, PlayerId)>) -> Next {
        if let Some((card, ability, you)) = run {
            let Some(c) = self.state.object(card).map(|o| o.card) else {
                return Next::Keep(Frame::OpeningHand { asked, asking: None, run: None });
            };
            let key = crate::interp::ProgKey { card: c, ability };
            let binds = crate::interp::program_of(self, key).binds.len();
            let pf = crate::interp::ProgFrame::new(
                key,
                crate::interp::Ctx { this: card, you, it: None },
                vec![crate::value::Value::None; binds],
            );
            return Next::Call(Frame::OpeningHand { asked, asking: None, run: None }, Frame::Program(Box::new(pf)));
        }
        let first = self.state.starting_player().unwrap_or(PlayerId(0));
        for p in self.state.turn_order_from(first) {
            for card in self.hand(p) {
                if asked.contains(&card) {
                    continue;
                }
                let Some(o) = self.state.object(card) else { continue };
                let found =
                    self.db.def(o.card).abilities.iter().position(|a| matches!(a, tcg_ir::Ability::OpeningHand(_)));
                if let Some(i) = found {
                    let asking = Some((card, i as u16, p));
                    return Next::Ask(
                        Frame::OpeningHand { asked, asking, run: None },
                        p,
                        DecisionKind::YesNo { reason: Reason::OpeningHand(card) },
                    );
                }
            }
        }
        Next::Pop
    }

    /// 103.5: declarations in turn order; all mulligans at the same time; then the bottom cards.
    fn step_mulligan(&mut self, mut m: Mulligan) -> Next {
        match m.stage {
            0 => {
                // A player may mulligan until their opening hand would be zero cards.
                while m.next < m.open.len() && self.state.player(m.open[m.next]).mulligans >= HAND_SIZE {
                    m.next += 1;
                }
                if m.next < m.open.len() {
                    let p = m.open[m.next];
                    return Next::Ask(Frame::Mulligan(m), p, DecisionKind::YesNo { reason: Reason::Mulligan });
                }
                if m.taking.is_empty() {
                    return Next::Pop;
                }
                // Shuffle hands into libraries (one batch), then shuffle.
                let mut moves = Vec::new();
                for &p in &m.taking {
                    for card in self.hand(p) {
                        moves.push(move_to(card, Zone::Library, Position::Top));
                    }
                }
                m.stage = 1;
                Next::Call(Frame::Mulligan(m), propose(Cause::Mulligan, moves))
            }
            1 => {
                let mut events: Vec<Event> = m.taking.iter().map(|&p| Event::Shuffle { player: p }).collect();
                for &p in &m.taking {
                    let count = self.state.player(p).mulligans + 1;
                    events.push(Event::Mulligan { player: p, count });
                }
                m.stage = 2;
                Next::Call(Frame::Mulligan(m), propose(Cause::Mulligan, events))
            }
            2 => {
                let mut draws = Vec::new();
                for &p in &m.taking {
                    draws.extend((0..HAND_SIZE).map(|_| Event::Draw { player: p, card: None }));
                }
                // 101.4: the bottom choices are made in APNAP order.
                let first = self.state.starting_player().unwrap_or(PlayerId(0));
                m.bottom = self
                    .state
                    .turn_order_from(first)
                    .into_iter()
                    .filter(|p| m.taking.contains(p))
                    .map(|p| (p, self.state.player(p).mulligans))
                    .collect();
                m.stage = 3;
                Next::Call(Frame::Mulligan(m), propose(Cause::Mulligan, draws))
            }
            _ => {
                m.bottom.retain(|&(_, left)| left > 0);
                if let Some(&(p, left)) = m.bottom.first() {
                    let from = self.hand(p);
                    if !from.is_empty() {
                        let kind = DecisionKind::ChooseObject {
                            reason: Reason::MulliganBottom,
                            from,
                            remaining: left,
                            can_stop: false,
                        };
                        return Next::Ask(Frame::Mulligan(m), p, kind);
                    }
                    m.bottom.remove(0);
                    return Next::Keep(Frame::Mulligan(m));
                }
                // Next round: those who took a mulligan declare again.
                let open = m.open.iter().copied().filter(|p| m.taking.contains(p)).collect();
                Next::Keep(Frame::Mulligan(Mulligan {
                    open,
                    next: 0,
                    taking: Vec::new(),
                    bottom: Vec::new(),
                    stage: 0,
                }))
            }
        }
    }

    fn step_turns(&mut self) -> Next {
        let next = match self.state.turn_number() {
            0 => self.state.starting_player().unwrap_or(PlayerId(0)),
            _ => {
                let order = self.state.turn_order_from(self.state.active());
                order.get(1).copied().unwrap_or(self.state.active())
            }
        };
        let number = self.state.turn_number() + 1;
        if number > self.state.limits().max_turns {
            self.state.end_on_limit(crate::setup::Limit::Turns);
            return Next::Pop;
        }
        let mut plan: Vec<Step> = Step::TURN.to_vec();
        // 103.8a: in a two-player game the starting player skips the draw step of the first turn.
        if number == 1 && self.state.players() == 2 {
            plan.retain(|&s| s != Step::Draw);
        }
        plan.reverse();
        Next::Call(Frame::Turns, Frame::Turn { player: next, number, plan, began: false })
    }

    fn step_turn(&mut self, player: PlayerId, number: u32, mut plan: Vec<Step>, began: bool) -> Next {
        if !began {
            let event = Event::TurnBegan { player, number };
            return Next::Call(
                Frame::Turn { player, number, plan, began: true },
                propose(Cause::Procedure, vec![event]),
            );
        }
        match plan.pop() {
            // 500.11: a skipped combat phase.
            Some(
                Step::BeginningOfCombat
                | Step::DeclareAttackers
                | Step::DeclareBlockers
                | Step::CombatDamage
                | Step::EndOfCombat,
            ) if self.state.skipping_combat() => Next::Keep(Frame::Turn { player, number, plan, began }),
            Some(step) => Next::Call(Frame::Turn { player, number, plan, began }, Frame::Step { step, stage: 0 }),
            None => Next::Pop,
        }
    }

    fn step_step(&mut self, step: Step, stage: u8) -> Next {
        let active = self.state.active();
        let attacking = self.state.combat().is_some_and(|c| !c.attackers.is_empty());
        match stage {
            0 => {
                // 508.8: no attackers, no declare-blockers or combat-damage step.
                if matches!(step, Step::DeclareBlockers | Step::CombatDamage) && !attacking {
                    return Next::Pop;
                }
                Next::Call(Frame::Step { step, stage: 1 }, propose(Cause::Procedure, vec![Event::StepBegan { step }]))
            }
            1 => {
                let after = Frame::Step { step, stage: 2 };
                match step {
                    // 502.3: untap all permanents the active player controls.
                    Step::Untap => {
                        // 502.1: the active player's phased-out permanents phase in, then 502.3 untap.
                        let phasing: Vec<ObjectId> = self
                            .state
                            .phased()
                            .iter()
                            .copied()
                            .filter(|&o| self.state.object(o).is_some_and(|x| x.controller == active))
                            .collect();
                        let mut untaps: Vec<Event> = phasing.iter().map(|&object| Event::PhaseIn { object }).collect();
                        untaps.extend(
                            self.state
                                .battlefield()
                                .iter()
                                .chain(&phasing)
                                .copied()
                                .filter(|&o| self.state.object(o).is_some_and(|x| x.tapped && x.controller == active))
                                .map(|object| Event::Untap { object }),
                        );
                        let after = Frame::Step { step, stage: 3 }; // 117.3a: no priority
                        if untaps.is_empty() {
                            Next::Keep(after)
                        } else {
                            Next::Call(after, propose(Cause::Procedure, untaps))
                        }
                    }
                    // 504.1
                    Step::Draw => {
                        Next::Call(after, propose(Cause::Procedure, vec![Event::Draw { player: active, card: None }]))
                    }
                    Step::DeclareAttackers => {
                        Next::Call(after, Frame::Attackers { declared: Vec::new(), at: Vec::new() })
                    }
                    Step::DeclareBlockers => Next::Call(after, Frame::Blockers { declared: Vec::new() }),
                    Step::CombatDamage => {
                        let combat = self.state.combat().cloned().unwrap_or_default();
                        let todo = combat.attackers.iter().map(|a| a.0).collect();
                        let fighting: Vec<ObjectId> =
                            combat.attackers.iter().map(|a| a.0).chain(combat.blocks.iter().map(|b| b.0)).collect();
                        let strikes = |o: &ObjectId, k: &str| self.chars(*o).is_some_and(|c| c.has(k));
                        let first: Vec<ObjectId> = fighting
                            .iter()
                            .copied()
                            .filter(|o| strikes(o, "first-strike") || strikes(o, "double-strike"))
                            .collect();
                        // 510.4: a first-strike step, then a second step.
                        let (deals, mark) = match (&combat.first_strike, combat.second_step) {
                            (None, _) if !first.is_empty() => {
                                (Some(first.clone()), Some(Event::CombatDamageStep { first: true, had: first }))
                            }
                            (Some(had), false) => {
                                let had = had.clone();
                                let rest = fighting
                                    .into_iter()
                                    .filter(|o| !had.contains(o) || strikes(o, "double-strike"))
                                    .collect();
                                (Some(rest), Some(Event::CombatDamageStep { first: false, had }))
                            }
                            _ => (None, None),
                        };
                        let damage = Frame::Damage(Damage {
                            assigned: Vec::new(),
                            todo,
                            dividing: None,
                            deals,
                            divided: Vec::new(),
                        });
                        match mark {
                            Some(e) => Next::Call(Frame::Step { step, stage: 5 }, propose(Cause::Procedure, vec![e])),
                            None => Next::Call(after, damage),
                        }
                    }
                    Step::Cleanup => Next::Call(Frame::Step { step, stage: 3 }, Frame::Cleanup { stage: 0 }),
                    _ => Next::Keep(after),
                }
            }
            2 => Next::Call(Frame::Step { step, stage: 3 }, Frame::Priority { player: active, passes: 0, sba: true }),
            // After a CombatDamageStep marker: the damage of this step.
            5 => {
                let combat = self.state.combat().cloned().unwrap_or_default();
                let fighting: Vec<ObjectId> =
                    combat.attackers.iter().map(|a| a.0).chain(combat.blocks.iter().map(|b| b.0)).collect();
                let had = combat.first_strike.clone().unwrap_or_default();
                let deals: Vec<ObjectId> = if combat.second_step {
                    fighting
                        .into_iter()
                        .filter(|o| !had.contains(o) || self.chars(*o).is_some_and(|c| c.has("double-strike")))
                        .collect()
                } else {
                    had
                };
                let todo = combat.attackers.iter().map(|a| a.0).collect();
                Next::Call(
                    Frame::Step { step, stage: 2 },
                    Frame::Damage(Damage {
                        assigned: Vec::new(),
                        todo,
                        dividing: None,
                        deals: Some(deals),
                        divided: Vec::new(),
                    }),
                )
            }
            3 => {
                // 511.3: as the end of combat step ends, creatures are removed from combat.
                if step == Step::EndOfCombat && self.state.combat().is_some() {
                    return Next::Call(
                        Frame::Step { step, stage: 4 },
                        propose(Cause::Procedure, vec![Event::CombatEnded]),
                    );
                }
                Next::Keep(Frame::Step { step, stage: 4 })
            }
            _ => {
                // 106.4: mana pools empty at the end of each step.
                let empties: Vec<Event> = (0..self.state.players())
                    .map(PlayerId)
                    .filter(|&p| self.state.player(p).pool.iter().any(|&n| n > 0))
                    .map(|player| Event::PoolEmptied { player })
                    .collect();
                // 510.4: after a first-strike combat damage step, a second one.
                let again = step == Step::CombatDamage
                    && self.state.combat().is_some_and(|c| c.first_strike.is_some() && !c.second_step);
                let next = if again { Some(Frame::Step { step, stage: 0 }) } else { None };
                match (empties.is_empty(), next) {
                    (true, None) => Next::Pop,
                    (true, Some(f)) => Next::Then(f),
                    (false, None) => Next::Then(propose(Cause::Procedure, empties)),
                    (false, Some(f)) => Next::Call(f, propose(Cause::Procedure, empties)),
                }
            }
        }
    }

    // ---------------------------------------------------------------------------------------
    // State-based actions (704). K1: 704.5a, 704.5b, 704.5f, 704.5g.

    /// 704.3: every state-based action that applies, with its cause (704.5g destroys).
    pub(crate) fn sba_events(&self) -> Vec<(Cause, Event)> {
        let mut out = Vec::new();
        for p in self.state.turn_order_from(self.state.active()) {
            let pl = self.state.player(p);
            // 101.2: a player who can't lose isn't made to by a state-based action (Platinum Angel).
            if self.cant_lose(p) {
                continue;
            }
            let poison = pl.counters.iter().find(|(k, _)| k == "poison").map_or(0, |c| c.1);
            if pl.life <= 0 {
                out.push((Cause::Sba, Event::LoseGame { player: p, reason: LossReason::Life }));
            } else if pl.drew_from_empty {
                out.push((Cause::Sba, Event::LoseGame { player: p, reason: LossReason::EmptyLibrary }));
            } else if poison >= 10 {
                // 704.5c
                out.push((Cause::Sba, Event::LoseGame { player: p, reason: LossReason::Poison }));
            }
        }
        // 704.5d: a token in a zone other than the battlefield ceases to exist.
        let mut elsewhere: Vec<ObjectId> = self.state.exile().to_vec();
        for p in 0..self.state.players() {
            let pl = self.state.player(PlayerId(p));
            elsewhere.extend(pl.hand.iter().chain(&pl.graveyard).chain(&pl.library));
        }
        for id in elsewhere {
            if self.state.object(id).is_some_and(|o| o.token) {
                out.push((Cause::Sba, Event::CeaseToExist { object: id }));
            }
        }
        // 704.5q: a permanent with both +1/+1 and -1/-1 counters loses N of each, N the smaller.
        for &id in self.state.battlefield() {
            let n = self.counters_on(id, "+1/+1").min(self.counters_on(id, "-1/-1"));
            if n > 0 {
                for kind in ["+1/+1", "-1/-1"] {
                    out.push((
                        Cause::Sba,
                        Event::RemoveCounters { object: id, kind: alloc::string::String::from(kind), amount: n },
                    ));
                }
            }
        }
        // 704.5n: an Equipment attached illegally, or to nothing that's still there, becomes
        // unattached (it stays on the battlefield).
        for &id in self.state.battlefield() {
            let Some(to) = self.state.object(id).and_then(|o| o.attached) else { continue };
            let equipment = self.chars(id).is_some_and(|c| c.subtypes.iter().any(|s| s == "equipment"));
            if equipment && !self.attachment_legal(id, to) {
                out.push((Cause::Sba, Event::Unattach { object: id, from: to }));
            }
        }
        // 704.5i: a planeswalker with loyalty 0.
        for &id in self.state.battlefield() {
            if self.chars(id).is_some_and(|c| c.is(CardType::Planeswalker)) && self.counters_on(id, "loyalty") == 0 {
                out.push((Cause::Sba, move_to(id, Zone::Graveyard, Position::Top)));
            }
        }
        // 704.5m: an Aura attached to nothing, or to an illegal object or player.
        for &id in self.state.battlefield() {
            let Some(o) = self.state.object(id) else { continue };
            if let Some(set) = self.enchant_players(o.card) {
                let ctx = crate::interp::Ctx { this: id, you: self.controller(id), it: None };
                let ok = o.attached_player.is_some_and(|p| {
                    self.state.player(p).lost.is_none() && self.eval(ctx, &[], &set).players().contains(&p)
                });
                if !ok {
                    out.push((Cause::Sba, move_to(id, Zone::Graveyard, Position::Top)));
                }
                continue;
            }
            let Some(pred) = self.db.def(o.card).abilities.iter().find_map(|a| match a {
                tcg_ir::Ability::Enchant(p) => Some(p.clone()),
                _ => None,
            }) else {
                continue;
            };
            let ctx = crate::interp::Ctx { this: id, you: self.controller(id), it: None };
            let ok = o.attached.is_some_and(|t| {
                self.state.object(t).is_some_and(|x| x.zone == Zone::Battlefield) && self.matches(ctx, &[], t, &pred)
            });
            if !ok {
                out.push((Cause::Sba, move_to(id, Zone::Graveyard, Position::Top)));
            }
        }
        for (id, c) in self.creatures() {
            let toughness = c.toughness.unwrap_or(0);
            let damage = self.state.object(id).map_or(0, |o| o.damage);
            if toughness <= 0 {
                // 704.5f: put into its owner's graveyard (not destroyed: regeneration can't help).
                out.push((Cause::Sba, move_to(id, Zone::Graveyard, Position::Top)));
            } else if ((damage > 0 && i64::from(damage) >= i64::from(toughness))
                || self.state.object(id).is_some_and(|o| o.deathtouched))
                && !self.has_mod(id, &Mod::Indestructible)
            {
                // 704.5g lethal damage, 704.5h damage from a deathtouch source: destroyed (701.8;
                // regeneration can replace it).
                out.push((Cause::Destroy, move_to(id, Zone::Graveyard, Position::Top)));
            }
        }
        out
    }

    // ---------------------------------------------------------------------------------------
    // Combat

    /// 508.1a: untapped creatures the active player has controlled since the turn began.
    pub(crate) fn attack_candidates(&self, declared: &[(ObjectId, PlayerId)]) -> Vec<ObjectId> {
        let active = self.state.active();
        let turn = self.state.turn_number();
        self.creatures()
            .into_iter()
            .filter(|(id, c)| {
                let o = self.state.object(*id).expect("battlefield object");
                c.controller == active
                    && !o.tapped
                    && (o.control_turn < turn || c.has("haste"))
                    && !declared.iter().any(|d| d.0 == *id)
                    && !self.cant_attack(*id)
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// 508.1a: a "can't attack" rule applies; defender's only unless an effect lets the creature
    /// attack as though it didn't have defender (702.3b).
    fn cant_attack(&self, id: ObjectId) -> bool {
        let mods = self.legal_mods(Subject::Object(id));
        let has = |k: &Mod| mods.iter().any(|(m, _)| m == k);
        has(&Mod::CantAttack) || (has(&Mod::CantAttackDefender) && !has(&Mod::AttacksDespiteDefender))
    }

    fn finish_attackers(&mut self, declared: Vec<(ObjectId, PlayerId)>, at: Vec<(ObjectId, ObjectId)>) -> Next {
        if declared.is_empty() {
            return Next::Pop;
        }
        let mut events = Vec::new();
        for &(attacker, defender) in &declared {
            let planeswalker = at.iter().find(|x| x.0 == attacker).map(|x| x.1);
            events.push(Event::AttackerDeclared { attacker, defender, planeswalker });
        }
        // 508.1f: attacking causes the creatures to become tapped (702.20b: not with vigilance).
        events.extend(
            declared
                .iter()
                .filter(|(a, _)| !self.chars(*a).is_some_and(|c| c.has("vigilance")))
                .map(|&(object, _)| Event::Tap { object }),
        );
        Next::Then(propose(Cause::Procedure, events))
    }

    pub(crate) fn defending_player(&self) -> PlayerId {
        // 506.2: in a two-player game, the nonactive player.
        self.opponents(self.state.active()).first().copied().unwrap_or(self.state.active())
    }

    /// 509.1a: (blocker, attacker) pairs still possible.
    pub(crate) fn block_options(&self, declared: &[(ObjectId, ObjectId)]) -> Vec<(ObjectId, ObjectId)> {
        let defender = self.defending_player();
        let Some(combat) = self.state.combat() else { return Vec::new() };
        let mut out = Vec::new();
        for (id, c) in self.creatures() {
            let o = self.state.object(id).expect("battlefield object");
            if c.controller != defender || o.tapped {
                continue;
            }
            let own = self.legal_mods_env(Subject::Object(id));
            if own.iter().any(|(m, ..)| *m == Mod::CantBlock) {
                continue;
            }
            // 509.1a: one attacker each, plus any additional creatures it can block.
            let can_block: u32 = 1 + own
                .iter()
                .map(|(m, ctx, env)| match m {
                    Mod::BlockAdditional(n) => self.eval(*ctx, env, n).int().max(0) as u32,
                    _ => 0,
                })
                .sum::<u32>();
            if declared.iter().filter(|d| d.0 == id).count() as u32 >= can_block {
                continue;
            }
            for &(attacker, to) in &combat.attackers {
                // 509.1b: restrictions on what can block the attacker (flying 702.9b, protection
                // 702.16, landwalk 702.14, unblockable) and on what the blocker can block.
                let defender_lands = |t: &str| {
                    self.state.battlefield().iter().any(|&l| {
                        self.chars(l).is_some_and(|c| c.controller == defender && c.subtypes.iter().any(|s| s == t))
                    })
                };
                let allowed = self.legal_mods(Subject::Object(attacker)).iter().all(|(m, ctx)| match m {
                    Mod::BlockRestriction(p) => self.matches(*ctx, &[], id, p),
                    Mod::Protection(p) => !self.matches(*ctx, &[], id, p),
                    Mod::Unblockable => false,
                    Mod::Landwalk(t) => !defender_lands(t),
                    _ => true,
                }) && own.iter().all(|(m, ctx, _)| match m {
                    Mod::CanBlockOnly(p) => self.matches(*ctx, &[], attacker, p),
                    _ => true,
                });
                let again = declared.contains(&(id, attacker));
                if to == defender && self.state.object(attacker).is_some() && allowed && !again {
                    out.push((id, attacker));
                }
            }
        }
        out
    }

    fn finish_blockers(&mut self, declared: Vec<(ObjectId, ObjectId)>) -> Next {
        if declared.is_empty() {
            return Next::Pop;
        }
        let mut events: Vec<Event> =
            declared.iter().map(|&(blocker, attacker)| Event::BlockerDeclared { blocker, attacker }).collect();
        // 509.3c: each blocked attacker "becomes blocked" once, in the same batch.
        let mut blocked: Vec<ObjectId> = declared.iter().map(|d| d.1).collect();
        blocked.sort();
        blocked.dedup();
        events.extend(blocked.into_iter().map(|attacker| Event::AttackerBlocked { attacker }));
        // 509.3a: each blocker "blocks" once, however many attackers it blocks.
        let mut blockers: Vec<ObjectId> = declared.iter().map(|d| d.0).collect();
        blockers.sort();
        blockers.dedup();
        events.extend(blockers.into_iter().map(|blocker| Event::Blocks { blocker }));
        Next::Then(propose(Cause::Procedure, events))
    }

    /// 510.1: assignment, then 510.2: all combat damage in one batch.
    fn step_damage(&mut self, mut d: Damage) -> Next {
        let defender = self.defending_player();
        if let Some((attacker, blockers, left)) = d.dividing.take() {
            // 702.19b: with trample, lethal damage to every blocker first, the rest may go to the
            // player (lethal ignores deathtouch until K5).
            // (The source is a blocker dividing among attackers when it isn't attacking.)
            let attacking = self.state.combat().is_some_and(|c| c.attackers.iter().any(|a| a.0 == attacker));
            let trample = attacking && self.chars(attacker).is_some_and(|c| c.has("trample"));
            // 702.2c: with deathtouch, any nonzero amount is lethal.
            let deathtouch = self.chars(attacker).is_some_and(|c| c.has("deathtouch"));
            let lethal = |b: ObjectId| {
                let t = self.chars(b).and_then(|c| c.toughness).unwrap_or(0);
                let dmg = self.state.object(b).map_or(0, |o| o.damage as i32);
                let left = (t - dmg).max(0) as u32;
                if deathtouch { left.min(1) } else { left }
            };
            let need: u32 = blockers.iter().map(|&b| lethal(b)).sum();
            let tramples = trample && left >= need;
            if left > 0 && !blockers.is_empty() && (blockers.len() > 1 || tramples) {
                let (min, max) =
                    if tramples { (lethal(blockers[0]), left - (need - lethal(blockers[0]))) } else { (0, left) };
                let kind = DecisionKind::ChooseNumber { reason: Reason::CombatDamageTo(blockers[0]), min, max };
                let controller = self.controller(attacker);
                d.dividing = Some((attacker, blockers, left));
                return Next::Ask(Frame::Damage(d), controller, kind);
            }
            match (blockers.first(), left > 0) {
                (Some(&last), true) => d.assigned.push((attacker, DamageTarget::Object(last), left)),
                (None, true) if trample => {
                    if let Some(t) = self.attack_target(attacker, defender) {
                        d.assigned.push((attacker, t, left));
                    }
                }
                _ => {}
            }
            return Next::Keep(Frame::Damage(d));
        }
        while let Some(attacker) = (!d.todo.is_empty()).then(|| d.todo.remove(0)) {
            let power = self.power(attacker);
            if d.deals.as_ref().is_some_and(|x| !x.contains(&attacker)) {
                continue;
            }
            if self.state.object(attacker).is_none() || power <= 0 {
                continue; // 510.1a: 0 or less assigns no damage; a removed attacker deals none.
            }
            let combat = self.state.combat().expect("combat during combat damage");
            if !combat.blocked.contains(&attacker) {
                if let Some(t) = self.attack_target(attacker, defender) {
                    d.assigned.push((attacker, t, power as u32));
                }
                continue;
            }
            // 510.1c: blockers still blocking it.
            let blockers: Vec<ObjectId> = combat
                .blocks
                .iter()
                .filter(|(b, a)| *a == attacker && self.state.object(*b).is_some())
                .map(|(b, _)| *b)
                .collect();
            if !blockers.is_empty() {
                d.dividing = Some((attacker, blockers, power as u32));
                return Next::Keep(Frame::Damage(d));
            }
            // 702.19e: blocked, but no creatures block it: with trample, all to the player.
            if self.chars(attacker).is_some_and(|c| c.has("trample"))
                && let Some(t) = self.attack_target(attacker, defender)
            {
                d.assigned.push((attacker, t, power as u32));
            }
        }
        // Blockers deal their damage to the attacker they block; 510.1d: one blocking several
        // attackers divides its damage among them.
        let blocks = self.state.combat().map(|c| c.blocks.clone()).unwrap_or_default();
        let mut blockers: Vec<ObjectId> = blocks.iter().map(|b| b.0).collect();
        blockers.dedup();
        for blocker in blockers {
            let power = self.power(blocker);
            let deals = d.deals.as_ref().is_none_or(|x| x.contains(&blocker));
            if !deals || self.state.object(blocker).is_none() || power <= 0 || d.divided.contains(&blocker) {
                continue;
            }
            let attackers: Vec<ObjectId> = blocks
                .iter()
                .filter(|(b, a)| *b == blocker && self.state.object(*a).is_some())
                .map(|(_, a)| *a)
                .collect();
            d.divided.push(blocker);
            match attackers[..] {
                [] => {}
                [a] => d.assigned.push((blocker, DamageTarget::Object(a), power as u32)),
                _ => {
                    d.dividing = Some((blocker, attackers, power as u32));
                    return Next::Keep(Frame::Damage(d));
                }
            }
        }
        let events: Vec<Event> = d
            .assigned
            .iter()
            .map(|&(source, to, amount)| Event::Damage {
                source,
                to,
                amount,
                combat: true,
                deathtouch: self.chars(source).is_some_and(|c| c.has("deathtouch")),
                wither: self.chars(source).is_some_and(|c| c.has("wither")),
                infect: self.chars(source).is_some_and(|c| c.has("infect")),
                unpreventable: false,
            })
            .collect();
        if events.is_empty() { Next::Pop } else { Next::Then(propose(Cause::Procedure, events)) }
    }

    fn power(&self, id: ObjectId) -> i32 {
        self.chars(id).and_then(|c| c.power).unwrap_or(0)
    }

    pub(crate) fn controller(&self, id: ObjectId) -> PlayerId {
        self.chars(id).map_or(self.state.active(), |c| c.controller)
    }

    /// 514
    fn step_cleanup(&mut self, stage: u8) -> Next {
        let active = self.state.active();
        match stage {
            // 514.1: discard down to maximum hand size.
            0 => {
                let hand = self.hand(active);
                // 402.2: unless an effect says the player has no maximum hand size.
                let unlimited =
                    self.legal_mods(Subject::Player(self.state.active())).iter().any(|(m, _)| *m == Mod::NoMaxHandSize);
                if hand.len() > MAX_HAND && !unlimited {
                    let remaining = (hand.len() - MAX_HAND) as u32;
                    let kind = DecisionKind::ChooseObject {
                        reason: Reason::DiscardToHandSize,
                        from: hand,
                        remaining,
                        can_stop: false,
                    };
                    return Next::Ask(Frame::Cleanup { stage: 0 }, active, kind);
                }
                Next::Keep(Frame::Cleanup { stage: 1 })
            }
            // 514.2: damage wears off.
            1 => {
                let events: Vec<Event> = self
                    .state
                    .battlefield()
                    .iter()
                    .copied()
                    .filter(|&o| self.state.object(o).is_some_and(|x| x.damage > 0))
                    .map(|object| Event::DamageRemoved { object })
                    // ... and "until end of turn" effects end, in the same batch.
                    .chain(
                        self.state
                            .effects()
                            .iter()
                            .filter(|e| {
                                matches!(
                                    e.duration,
                                    tcg_ir::Duration::EndOfTurn | tcg_ir::Duration::NextTime { this_turn: true }
                                )
                            })
                            .map(|e| Event::EndEffect { id: e.id }),
                    )
                    // ... and "this turn" delayed triggers.
                    .chain(self.state.delayed().iter().filter(|d| d.this_turn).map(|d| Event::EndDelayed { id: d.id }))
                    .collect();
                let after = Frame::Cleanup { stage: 2 };
                if events.is_empty() { Next::Keep(after) } else { Next::Call(after, propose(Cause::Procedure, events)) }
            }
            // 514.3a: if state-based actions would be performed, they are, players get priority,
            // and another cleanup step follows.
            2 => {
                if self.sba_events().is_empty() {
                    return Next::Pop;
                }
                Next::Call(Frame::Cleanup { stage: 3 }, Frame::Priority { player: active, passes: 0, sba: true })
            }
            _ => Next::Call(
                Frame::Cleanup { stage: 0 },
                propose(Cause::Procedure, vec![Event::StepBegan { step: Step::Cleanup }]),
            ),
        }
    }

    // ---------------------------------------------------------------------------------------
    // Responses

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
                            Frame::Resolve { object, stage: 0 },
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
            (Frame::Triggers { choices: Some(v) }, Response::Number(n)) => self.put_trigger(v[n as usize]),
            (Frame::Priority { player, .. }, Response::PlayLand(card)) => {
                // 116.2a; 117.3c: the player receives priority again.
                Next::Call(
                    Frame::Priority { player, passes: 0, sba: true },
                    propose(Cause::PlayLand, vec![move_to(card, Zone::Battlefield, Position::Top)]),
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
            (Frame::Attackers { declared, at }, Response::Done) => self.finish_attackers(declared, at),
            // 704.5j: the rest are put into their owners' graveyards.
            (Frame::Legend { from }, Response::Object(keep)) => {
                let events = from
                    .into_iter()
                    .filter(|&o| o != keep)
                    .map(|o| move_to(o, Zone::Graveyard, Position::Top))
                    .collect();
                Next::Then(propose(Cause::Sba, events))
            }
            (Frame::Blockers { mut declared }, Response::Block { blocker, attacker }) => {
                declared.push((blocker, attacker));
                Next::Keep(Frame::Blockers { declared })
            }
            (Frame::Blockers { declared }, Response::Done) => self.finish_blockers(declared),
            (Frame::Damage(mut d), Response::Number(n)) => {
                let (attacker, mut blockers, left) = d.dividing.take().expect("dividing damage");
                let first = blockers.remove(0);
                if n > 0 {
                    d.assigned.push((attacker, DamageTarget::Object(first), n));
                }
                d.dividing = Some((attacker, blockers, left - n));
                Next::Keep(Frame::Damage(d))
            }
            (Frame::Cleanup { stage }, Response::Object(card)) => Next::Call(
                Frame::Cleanup { stage },
                propose(Cause::Cleanup, vec![move_to(card, Zone::Graveyard, Position::Top)]),
            ),
            (frame, r) => unreachable!("validated response {r:?} for frame {frame:?}"),
        }
    }

    // ---------------------------------------------------------------------------------------
    // Legal responses (canonical order: v0.5 B.5)

    pub(crate) fn legal_into(&self, frame: &Frame, kind: &DecisionKind, out: &mut Vec<Response>) {
        match kind {
            DecisionKind::ChoosePlayer { among, .. } => out.extend(among.iter().map(|&p| Response::Player(p))),
            DecisionKind::YesNo { .. } => out.extend([Response::Bool(false), Response::Bool(true)]),
            DecisionKind::ChooseObject { from, can_stop, .. } => {
                out.extend(from.iter().map(|&o| Response::Object(o)));
                if *can_stop {
                    out.push(Response::Done);
                }
                if let Frame::Pay(f) = frame {
                    self.legal_pay(f, out);
                    out.retain(|r| matches!(r, Response::Object(_) | Response::Cancel));
                    out.dedup();
                }
            }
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
            DecisionKind::ChooseNumber { min, max, .. } => out.extend((*min..=*max).map(Response::Number)),
            DecisionKind::Priority => {
                out.push(Response::Pass);
                if let Frame::Priority { player, .. } = frame {
                    out.extend(self.playable_lands(*player).into_iter().map(Response::PlayLand));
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
                    let defenders = self.opponents(self.state.active());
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
                    // 508.1d: a creature that attacks a player or planeswalker "if able" is offered
                    // only that attack, and the declaration can't end without it.
                    let mut required = false;
                    for a in self.attack_candidates(declared) {
                        let mods = self.legal_mods(Subject::Object(a));
                        let must = mods.iter().find_map(|(m, ctx)| match m {
                            Mod::MustAttack(Some(e)) => match self.eval(*ctx, &[], e) {
                                crate::value::Value::Player(p) if defenders.contains(&p) => {
                                    Some(Response::Attack { attacker: a, defender: p })
                                }
                                crate::value::Value::Object(w) if walkers.contains(&w) => {
                                    Some(Response::AttackPlaneswalker { attacker: a, planeswalker: w })
                                }
                                _ => None,
                            },
                            _ => None,
                        });
                        // "attacks each combat if able": any defender, but it must attack.
                        if must.is_none() && mods.iter().any(|(m, _)| *m == Mod::MustAttack(None)) {
                            required = true;
                        }
                        if let Some(r) = must {
                            required = true;
                            out.push(r);
                            continue;
                        }
                        out.extend(defenders.iter().map(|&d| Response::Attack { attacker: a, defender: d }));
                        out.extend(
                            walkers.iter().map(|&w| Response::AttackPlaneswalker { attacker: a, planeswalker: w }),
                        );
                    }
                    if !required {
                        out.push(Response::Done);
                    }
                } else {
                    out.push(Response::Done);
                }
            }
            DecisionKind::Declare(DeclareKind::Blockers) => {
                if let Frame::Blockers { declared } = frame {
                    // 509.1b–c: only pairs that can lead to a legal declaration; Done when legal.
                    let (pairs, done) = self.block_choices(declared);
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
        st.player(p)
            .hand
            .iter()
            .copied()
            .filter(|&o| st.object(o).is_some_and(|x| self.db.def(x.card).has_type(CardType::Land)))
            .filter(|_| self.land_check(p).is_ok())
            .collect()
    }

    /// Why `p` can't play a land now (305.1, 305.2), or `Ok`.
    pub(crate) fn land_check(&self, p: PlayerId) -> Result<(), crate::cast::Unplayable> {
        use crate::cast::Unplayable;
        let st = &self.state;
        // 305.2: one land per turn, plus additional land plays from effects.
        let extra: u32 = self
            .legal_mods(Subject::Player(p))
            .iter()
            .map(|(m, _)| match m {
                Mod::ExtraLandDrops(n) => *n,
                _ => 0,
            })
            .sum();
        if p != st.active() {
            Err(Unplayable::NotYourTurn)
        } else if !st.step().is_some_and(Step::is_main) {
            Err(Unplayable::NotMainPhase)
        } else if !st.stack().is_empty() {
            Err(Unplayable::LandStackNotEmpty)
        } else if st.player(p).lands_played > extra {
            Err(Unplayable::LandPlayed)
        } else {
            Ok(())
        }
    }

    // ---------------------------------------------------------------------------------------
    // Applying a batch (v0.5 §5.3.2, K1: no replacement, prevention, triggers)

    /// Steps 2–5 of v0.5 §5.3.2 for the final events of a batch (with their lineage).
    pub(crate) fn apply_events(&mut self, mut events: Vec<(Cause, Event, Option<crate::ids::EventId>)>) {
        // 122.1: counters aren't put on a permanent (or given to a player) that can't have them.
        let blocked = |mods: Vec<(Mod, crate::interp::Ctx)>, kind: &str| {
            mods.iter().any(|(m, _)| matches!(m, Mod::CantHaveCounters(k) if k.as_deref().is_none_or(|k| k == kind)))
        };
        events.retain(|(_, e, _)| match e {
            Event::PutCounters { object, kind, .. } => !blocked(self.legal_mods(Subject::Object(*object)), kind),
            Event::PutPlayerCounters { player, kind, .. } => !blocked(self.legal_mods(Subject::Player(*player)), kind),
            _ => true,
        });
        if events.is_empty() {
            return;
        }
        if let Some(limit) = self.state.count_batch() {
            self.state.end_on_limit(limit);
            return;
        }
        let before = self.before_batch(&events);
        let controllers = self.controllers();
        let log_from = self.state.log().len();
        let batch = self.state.new_batch();
        let expanded = events;
        // 608.2h: last known information from the projection as it was before the batch (M1).
        for (_, e, _) in &expanded {
            let id = match e {
                Event::Move { object, .. } | Event::AbilityRemoved { object } => *object,
                _ => continue,
            };
            if let (Some(o), Some(c)) = (self.state.object(id), self.chars(id))
                && matches!(o.zone, Zone::Battlefield | Zone::Stack)
            {
                let lki = crate::state::Lki {
                    card: o.card,
                    owner: o.owner,
                    controller: c.controller,
                    power: c.power,
                    toughness: c.toughness,
                    mana_value: c.mana_value,
                    attached_to: o.attached,
                    attachments: self
                        .state
                        .battlefield()
                        .iter()
                        .copied()
                        .filter(|&a| self.state.object(a).is_some_and(|x| x.attached == Some(id)))
                        .collect(),
                };
                self.state.remember_lki(id, lki);
            }
        }
        for (cause, event, lineage) in expanded {
            let mut env = self.state.envelope(batch, cause, event);
            if let Some(l) = lineage {
                env.lineage = l;
            }
            if let Err(limit) = self.state.apply(&self.db, env) {
                self.state.end_on_limit(limit);
                return;
            }
        }
        self.check_game_over();
        if self.state.outcome().is_none() {
            self.after_batch(log_from, controllers);
        }
        // Step 8: trigger matching.
        if let Some(b) = before
            && self.state.outcome().is_none()
        {
            self.match_triggers(log_from, batch, b);
        }
    }

    /// 104.2a, 104.4a: the game ends as soon as at most one player remains.
    pub(crate) fn check_game_over(&mut self) {
        if self.state.outcome().is_some() {
            return;
        }
        let alive = self.state.turn_order_from(PlayerId(0));
        let outcome = match alive.as_slice() {
            [] => Outcome::Draw,
            [winner] => Outcome::Win(*winner),
            _ => return,
        };
        let batch = self.state.new_batch();
        let env = self.state.envelope(batch, Cause::Procedure, Event::GameOver { outcome });
        let _ = self.state.apply(&self.db, env);
    }
}

pub(crate) fn move_to(object: ObjectId, to: Zone, position: Position) -> Event {
    Event::Move { object, card: None, from: to, to, position, tapped: false, controller: None, new: None }
}

// -------------------------------------------------------------------------------------------
// After a batch (v0.5 §5.3.2 steps 4 and 6)

/// The one-way conditions in a program's `effect` statements (S4).
fn whiles(stmts: &[tcg_ir::Stmt], out: &mut Vec<tcg_ir::Expr>) {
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

impl Game {
    /// Projected controllers of permanents.
    pub(crate) fn controllers(&self) -> Vec<(ObjectId, PlayerId)> {
        self.with_projection(|p| {
            self.state.battlefield().iter().filter_map(|id| p.chars.get(id).map(|c| (*id, c.controller))).collect()
        })
    }

    fn after_batch(&mut self, log_from: usize, before: Vec<(ObjectId, PlayerId)>) {
        use crate::value::Value;
        let mut out: Vec<(Cause, Event, Option<crate::ids::EventId>)> = Vec::new();
        // Step 4, 610.3: a source that left returns what it exiled, right away.
        let left: Vec<ObjectId> = self.state.log()[log_from..]
            .iter()
            .filter_map(|e| match e.env.event {
                Event::Move { object, from: Zone::Battlefield, .. } => Some(object),
                _ => None,
            })
            .collect();
        for (src, obj, auto) in self.state.links().to_vec() {
            if auto && left.contains(&src) && self.state.object(obj).is_some_and(|o| o.zone == Zone::Exile) {
                self.follow_up.push(move_to(obj, Zone::Battlefield, Position::Top));
            }
        }
        // Step 6, v0.5 §5.3.5: control changes from the projection diff.
        let after = self.controllers();
        for (id, from) in before {
            if let Some(&(_, to)) = after.iter().find(|(x, _)| *x == id)
                && to != from
            {
                out.push((Cause::Procedure, Event::ControlChanged { object: id, from, to }, None));
            }
        }
        // "Doesn't untap during its controller's next untap step": over once that step is.
        let upkeep_of: Vec<PlayerId> = self.state.log()[log_from..]
            .iter()
            .filter_map(|e| match e.env.event {
                Event::StepBegan { step: Step::Upkeep } => Some(self.state.active()),
                _ => None,
            })
            .collect();
        for e in self.state.effects().to_vec() {
            if let tcg_ir::Duration::ThroughNextUntapOf(p) = &e.duration
                && self.eval(e.ctx, &e.env, p).players().iter().any(|p| upkeep_of.contains(p))
            {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            }
        }
        // Delayed start (Gideon Jura): active from the player's next turn, over when it ends.
        let turn_began: Vec<PlayerId> = self.state.log()[log_from..]
            .iter()
            .filter_map(|e| match e.env.event {
                Event::TurnBegan { player, .. } => Some(player),
                _ => None,
            })
            .collect();
        for e in self.state.effects().to_vec() {
            let tcg_ir::Duration::DuringNextTurnOf(p) = &e.duration else { continue };
            if e.started && !turn_began.is_empty() {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            } else if !e.started && self.eval(e.ctx, &e.env, p).players().iter().any(|p| turn_began.contains(p)) {
                out.push((Cause::Procedure, Event::EffectStarted { id: e.id }, None));
            }
        }
        // Garruk's Horde: the top card of the library is revealed.
        for pl in 0..self.state.players() {
            let p = PlayerId(pl);
            if self.legal_mods(Subject::Player(p)).iter().any(|(m, _)| matches!(m, Mod::PlayFromTop(_)))
                && let Some(&top) = self.state.player(p).library.last()
                && self
                    .state
                    .object(top)
                    .is_some_and(|o| o.known_to != crate::ids::PlayerSet::all(self.state.players()))
            {
                out.push((
                    Cause::Procedure,
                    Event::Reveal { objects: vec![top], to: crate::ids::PlayerSet::all(self.state.players()) },
                    None,
                ));
            }
        }
        // "Until your next turn": ends as that turn begins.
        let began: Vec<PlayerId> = self.state.log()[log_from..]
            .iter()
            .filter_map(|e| match e.env.event {
                Event::TurnBegan { player, .. } => Some(player),
                _ => None,
            })
            .collect();
        for e in self.state.effects().to_vec() {
            if e.duration == tcg_ir::Duration::UntilYourNextTurn && began.contains(&e.ctx.you) {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            }
        }
        // One-way durations (611.2b, S4): end the first time the condition fails.
        for e in self.state.effects().to_vec() {
            if let tcg_ir::Duration::While(c) = &e.duration
                && !self.eval(e.ctx, &e.env, c).truthy()
            {
                out.push((Cause::Procedure, Event::EndEffect { id: e.id }, None));
            }
        }
        // ... watched from when the spell or ability was put on the stack: once its announcement
        // is complete (601.2i, 602.2), so not the top object while that is still in progress.
        let announcing = if self.state.in_scope() { self.state.stack().last().copied() } else { None };
        for &o in self.state.stack().to_vec().iter() {
            if Some(o) == announcing {
                continue;
            }
            let Some(obj) = self.state.object(o) else { continue };
            let Some(data) = self.state.stack_data(o).cloned() else { continue };
            if data.watch_failed {
                continue;
            }
            let (card, controller) = (obj.card, obj.controller);
            let def = self.db.def(card);
            if data.program.is_some() {
                continue;
            }
            let prog = match data.ability {
                Some((_, i)) => match def.abilities.get(i as usize).map(|a| a.unhidden()) {
                    Some(tcg_ir::Ability::Activated { program, .. } | tcg_ir::Ability::Triggered { program, .. }) => {
                        program
                    }
                    _ => continue,
                },
                None => match def.abilities.iter().find_map(|a| match a {
                    tcg_ir::Ability::Spell(p) => Some(p),
                    _ => None,
                }) {
                    Some(p) => p,
                    None => continue,
                },
            };
            let mut conds = Vec::new();
            whiles(&prog.body, &mut conds);
            if conds.is_empty() {
                continue;
            }
            let mut env = data.env.clone();
            env.resize(prog.binds.len().max(env.len()), Value::None);
            let this = data.ability.map_or(o, |(s, _)| s);
            let ctx = crate::interp::Ctx { this, you: controller, it: None };
            if conds.iter().any(|c| !self.eval(ctx, &env, c).truthy()) {
                out.push((Cause::Procedure, Event::WatchFailed { object: o }, None));
            }
        }
        if !out.is_empty() {
            self.apply_events(out);
        }
    }
}

impl Game {
    /// Whether an object has this legality modification.
    pub(crate) fn has_mod(&self, id: ObjectId, m: &Mod) -> bool {
        self.legal_mods(Subject::Object(id)).iter().any(|(x, _)| x == m)
    }
}

impl Game {
    /// 704.5j: a player controlling two or more legendary permanents with the same name.
    pub(crate) fn legend_violation(&self) -> Option<(PlayerId, Vec<ObjectId>)> {
        let legends: Vec<(ObjectId, crate::chars::Chars)> = self
            .state
            .battlefield()
            .iter()
            .filter_map(|&o| {
                self.chars(o).filter(|c| c.supertypes.contains(&tcg_ir::Supertype::Legendary)).map(|c| (o, c))
            })
            .collect();
        for (i, (_, a)) in legends.iter().enumerate() {
            let same: Vec<ObjectId> = legends[i..]
                .iter()
                .filter(|(_, b)| b.name == a.name && b.controller == a.controller)
                .map(|(o, _)| *o)
                .collect();
            if same.len() > 1 {
                return Some((a.controller, same));
            }
        }
        None
    }

    /// 506.4c, 508.1b: what an unblocked attacker deals its damage to: the planeswalker it
    /// attacks (nothing if that has left), else the defending player.
    pub(crate) fn attack_target(&self, attacker: ObjectId, defender: PlayerId) -> Option<DamageTarget> {
        match self.state.combat().and_then(|c| c.at_planeswalker.iter().find(|x| x.0 == attacker).map(|x| x.1)) {
            Some(pw) => self.state.battlefield().contains(&pw).then_some(DamageTarget::Object(pw)),
            None => Some(DamageTarget::Player(defender)),
        }
    }
}
