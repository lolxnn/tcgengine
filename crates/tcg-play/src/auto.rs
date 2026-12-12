//! Playing for the player: auto-pass (stopping where a player would want to act), auto-pay (lands
//! before creatures, colors first; it stops when it doesn't know), and the random agent.

use super::*;
use std::collections::HashSet;

impl Session {
    /// Pass priority (for whoever has it) until the step changes, or with `turn` the turn, or a
    /// decision other than priority comes up, or the stack changes.
    /// Auto-pass, with stops that don't depend on what a player happens to hold:
    /// - the active player always stops in both main phases (stack empty);
    /// - with something on the stack, a player who could respond stops, except right after
    ///   putting it there themselves (they hold priority only by choice);
    /// - any other step stops only if it is one of `stops` and the player has something to do.
    ///
    /// With `seat`, it stops at another player's decision (online play: each browser answers only for
    /// its own player).
    pub(super) fn auto(&mut self, pay: bool, pass: bool, stops: &[Step], seat: Option<PlayerId>) -> Result<(), String> {
        for k in 0..3000 {
            if seat.is_some() && self.game()?.pending().map(|p| p.decider) != seat {
                break;
            }
            trace::AUTO_ITER.bump();
            trace::doing(|| {
                let g = self.game().ok();
                format!(
                    "auto iteration {k}: turn {:?} step {:?}, stack {:?}, pending {:?}",
                    g.map(|g| g.turn_number()),
                    g.and_then(|g| g.step()),
                    g.map(|g| g.stack_len()),
                    g.and_then(|g| g.pending()).map(|p| format!("{:?}", p.kind).chars().take(120).collect::<String>())
                )
            });
            let before = self.answers.len();
            if pay {
                self.auto_pay()?;
            }
            if pass {
                let g = self.game()?;
                let Some(p) = g.pending() else { break };
                if matches!(p.kind, DecisionKind::Priority) {
                    let mut legal = Vec::new();
                    g.legal(&mut legal);
                    // 116.2d: ignoring a static effect is always on offer; it isn't a reason to stop.
                    let can_act = legal.iter().any(|r| {
                        !matches!(r, Response::Pass | Response::ActivateMana { .. } | Response::Ignore { .. })
                    });
                    let step = g.step();
                    let stop = if g.stack_len() > 0 {
                        can_act && !put_there_by(g, p.decider)
                    } else if p.decider == g.active_player()
                        && matches!(step, Some(Step::PrecombatMain | Step::PostcombatMain))
                    {
                        true
                    } else {
                        can_act && step.is_some_and(|s| stops.contains(&s))
                    };
                    if !stop {
                        let i = legal.iter().position(|r| *r == Response::Pass).ok_or("can't pass")?;
                        self.respond(i as u32)?;
                    }
                }
            }
            if self.answers.len() == before {
                break;
            }
        }
        Ok(())
    }

    pub(super) fn pass_until(&mut self, turn: bool) -> Result<(), String> {
        let g = self.game()?;
        let (t0, s0, k0) = (g.turn_number(), g.step(), g.stack_len());
        for _ in 0..2000 {
            let g = self.game()?;
            let Some(p) = g.pending() else { break };
            if !matches!(p.kind, DecisionKind::Priority) {
                break;
            }
            if g.stack_len() != k0 || g.turn_number() != t0 || (!turn && g.step() != s0) {
                break;
            }
            let mut legal = Vec::new();
            g.legal(&mut legal);
            let i = legal.iter().position(|r| *r == Response::Pass).ok_or("can't pass")? as u32;
            self.respond(i)?;
        }
        Ok(())
    }

    /// Pay the pending cost: activate mana abilities while the pool falls short, then spend.
    /// Pay the pending cost like a careful player: activate mana abilities for the colors still
    /// needed (lands before creatures), then generic; choose needed colors; spend colored mana on
    /// colored requirements first. Stops when it doesn't know what to do.
    ///
    /// The payment is planned first, all of it (`plan_payment`), then the plan is followed: a spell is
    /// auto-castable exactly when a plan is found. Without one, auto-pay does nothing and the player
    /// pays (tapping sources themselves; with that mana in the pool, a plan is usually found then).
    /// Once the mana is paid, what's left that has nothing to choose is answered too.
    /// The `marks` command: whether auto-pay does each option of the pending decision (`auto_castable`
    /// at priority, `auto_uses` while a cost is paid), with the number of answers so far.
    /// `only`: the option indices to mark (empty: every option that has one), so a page can ask for
    /// them one at a time and no single task holds them all. A mark whose plan ran out of its budget
    /// (`MARK_BUDGET`) is `null`.
    pub(super) fn marks(&mut self, only: &[usize]) -> Result<String, String> {
        let g = self.game()?;
        let n = self.answers.len();
        let Some(p) = g.pending() else { return Ok(format!("{{\"answers\":{n},\"marks\":[]}}")) };
        let mut legal = Vec::new();
        g.legal(&mut legal);
        let marks: Vec<String> = legal
            .iter()
            .enumerate()
            .filter(|(i, _)| only.is_empty() || only.contains(i))
            .filter_map(|(i, r)| {
                let auto = match (&p.kind, r) {
                    (DecisionKind::Priority, Response::Cast(_) | Response::Activate { .. }) => {
                        auto_castable_within(g, r, MARK_BUDGET)
                    }
                    (DecisionKind::ManaAbilities, Response::ActivateMana { .. }) if g.paying().is_some() => {
                        Some(auto_uses(g, r))
                    }
                    _ => return None,
                };
                Some(format!("[{i},{}]", auto.map_or("null".into(), |a| a.to_string())))
            })
            .collect();
        Ok(format!("{{\"answers\":{n},\"marks\":[{}]}}", marks.join(",")))
    }

    pub(super) fn auto_pay(&mut self) -> Result<(), String> {
        let mut st = PayState::default();
        for _ in 0..200 {
            match auto_pay_step(self.game()?, &mut st) {
                Some(i) => {
                    trace::AUTO_PAY.bump();
                    self.respond(i as u32)?
                }
                None => break,
            }
        }
        Ok(())
    }

    pub(super) fn agent_moves(&mut self, n: u32) -> Result<(), String> {
        for _ in 0..n {
            let g = self.game()?;
            if g.pending().is_none() {
                break;
            }
            let mut legal = Vec::new();
            g.legal(&mut legal);
            let i = self.agent.below(legal.len() as u64) as u32;
            self.respond(i)?;
        }
        Ok(())
    }
}

/// Whether the top of the stack is a spell `p` cast or an ability `p` activated: they hold priority
/// over it only by choice (117.3c), so auto-pass doesn't stop there. Not their triggered ability: it
/// went on the stack without their choosing, and they may want to respond to it (Urza's Saga's
/// chapter III: its first two abilities can still be activated before the Saga is sacrificed, 704.5s).
fn put_there_by(g: &Game, p: PlayerId) -> bool {
    let Some(top) = g.stack_top() else { return false };
    if g.view(Audience::Omniscient).stack.last().map(|o| o.controller) != Some(p) {
        return false;
    }
    g.log().iter().rev().filter(|e| !e.undone).any(|e| match &e.env.event {
        Event::Cast { spell } => *spell == top,
        Event::Activated { ability } => *ability == top,
        _ => false,
    })
}

/// One auto-pay run's plan: what is left of it, and how many plans were made.
#[derive(Default)]
pub(super) struct PayState {
    plan: Option<std::collections::VecDeque<Response>>,
    plans: u32,
    /// The last plan's outcome when it found none (`Plan::None` or `Plan::GaveUp`).
    pub(super) failed: Option<bool>,
    /// Positions a plan may visit (`None`: `PLAN_BUDGET`; a mark's: `MARK_BUDGET`).
    pub(super) budget: Option<u32>,
}

/// Auto-pay's next answer while a cost is paid, or `None`: nothing left that auto-pay answers, or no
/// plan (the player pays). Session::auto_pay and the audit both run it.
pub(super) fn auto_pay_step(g: &Game, st: &mut PayState) -> Option<usize> {
    g.pending()?;
    g.paying()?;
    let mut legal = Vec::new();
    g.legal(&mut legal);
    let planned = st.plan.as_mut().and_then(|q| q.pop_front()).and_then(|r| legal.iter().position(|x| *x == r));
    if planned.is_some() {
        return planned;
    }
    if st.plan.as_ref().is_some_and(|q| q.is_empty()) || paid(g) {
        // The plan is done: the cost's parts left that have nothing to choose.
        st.plan = Some(Default::default());
        return pay_pick_with(g, &mut Produces::new());
    }
    // No plan yet, or one that stopped matching the game (it can't, the game being deterministic;
    // if it did, a new one, a few times at most).
    if st.plans >= 3 {
        return None;
    }
    st.plans += 1;
    match plan_payment_within(g, st.budget.unwrap_or(PLAN_BUDGET)) {
        Plan::Found(steps) => {
            let mut q: std::collections::VecDeque<Response> = steps.into();
            let first = q.pop_front();
            st.plan = Some(q);
            first.and_then(|r| legal.iter().position(|x| *x == r))
        }
        Plan::None => {
            st.failed = Some(false);
            None
        }
        Plan::GaveUp => {
            st.failed = Some(true);
            None
        }
    }
}

/// Positions a mark's plan may visit (`marks`): enough to find a plan where one is plain, and a
/// bound on the work after each answer (a mark's full search took 0.3 s, profiled 2026-11-29). Out of
/// budget, the mark is unknown, and the card is drawn as any other; auto-pay itself, when the player
/// casts, plans with `PLAN_BUDGET`.
pub(super) const MARK_BUDGET: u32 = 150;

/// Whether casting or activating `r` from here is auto-castable: started on a copy, its other choices
/// answered with the first legal one (targets, modes, X), auto-pay finds a whole plan for its cost,
/// within `budget` positions (`None`: it ran out). What the page marks (a spell the player pays: a
/// source with a price, or a choice in the cost) and what the computer starts.
pub(super) fn auto_castable_within(g: &Game, r: &Response, budget: u32) -> Option<bool> {
    let Some(p) = g.pending() else { return Some(false) };
    let stack = g.stack_len();
    trace::COPY.bump();
    let mut h = g.clone();
    if h.respond(p.id, r.clone()).is_err() {
        return Some(false);
    }
    for _ in 0..40 {
        let Some(q) = h.pending().cloned() else { return Some(false) };
        if h.paying().is_some() {
            // Auto-pay's own steps, as Session::auto_pay takes them: auto-castable when they pay it
            // all. Stopping at a choice of the player's (Phyrexian life, which creature to sacrifice)
            // isn't: it was marked auto-castable, and the computer started it.
            let mut st = PayState { budget: Some(budget), ..PayState::default() };
            for _ in 0..200 {
                let Some(i) = auto_pay_step(&h, &mut st) else { break };
                let Some(q) = h.pending().map(|q| q.id) else { break };
                let mut legal = Vec::new();
                h.legal(&mut legal);
                if h.respond(q, legal[i].clone()).is_err() {
                    return Some(false);
                }
            }
            if st.failed == Some(true) {
                return None;
            }
            return Some(h.paying().is_none() && h.stack_len() > stack);
        }
        if matches!(q.kind, DecisionKind::Priority) {
            // Back at priority: cast with nothing to pay ({0}), or rolled back.
            return Some(h.stack_len() > stack);
        }
        let mut legal = Vec::new();
        h.legal(&mut legal);
        let Some(a) = legal.into_iter().find(|x| *x != Response::Cancel && *x != Response::Pass) else {
            return Some(false);
        };
        if h.respond(q.id, a).is_err() {
            return Some(false);
        }
    }
    Some(false)
}

/// Whether auto-pay would use this mana ability here: not when it does more than tap its source
/// (`side_effects`), which makes it the player's (the payment step marks it).
pub(super) fn auto_uses(g: &Game, r: &Response) -> bool {
    !probe(g, r).2
}

/// Positions a payment's plan may visit (each a copy of the game).
pub(super) const PLAN_BUDGET: u32 = 4000;

/// A way to finish the payment by auto-pay's own moves, or why there is none.
pub(super) enum Plan {
    /// The answers, in order, from the position the plan was made in.
    Found(Vec<Response>),
    /// Every position was tried: auto-pay can't finish this payment (the player may, with choices
    /// auto-pay doesn't make: paying life for a Phyrexian symbol, which sources to tap).
    None,
    /// The budget ran out first.
    GaveUp,
}

/// The whole payment from here (601.2g–h): a depth-first search over auto-pay's own moves (mana
/// abilities, their colors, spending, the cost's parts with nothing to choose), the careful
/// player's pick (`pay_pick_with`) first, then the sources that make fewer colors (flexible ones
/// kept for later). Tapping A then B and B then A reach the same position: positions already
/// proved hopeless are kept (by the rules state and what the payment still owes), and of several
/// untapped sources alike only one is tried. A step-by-step greedy payer with a search per step
/// spent hundreds of copies of the game on every step of a payment it couldn't finish (0.45 s for
/// Rimeshield Frost Giant, profiled with samply), and gave up on payable spells the audit found.
/// At most `budget` positions are visited (`PLAN_BUDGET` to pay, `MARK_BUDGET` for a mark).
pub(super) fn plan_payment_within(g: &Game, budget: u32) -> Plan {
    // 107.4f: a Phyrexian symbol is paid with mana when a plan can, life (the player's choice) only
    // when none can: first a plan that pays all with mana, then one that leaves only life to pay.
    // (Accepting "only life left" at once let a plan spend the {G} Birthing Pod's {G/P} needed on its
    // {3}, leaving the player to pay 2 life with Foul Orchard right there.)
    let mut gave_up = false;
    for life in [false, true] {
        let mut s = Planner { known: Vec::new(), probes: Vec::new(), hopeless: HashSet::new(), left: budget, life };
        let mut steps = Vec::new();
        match s.solve(g, &mut steps) {
            Some(true) => return Plan::Found(steps),
            Some(false) => {}
            None => gave_up = true,
        }
        // Without a Phyrexian symbol, the second pass is the first one again.
        let phyrexian = matches!(g.decision_context(), Some(DecisionContext::Pay { parts, .. })
            if parts.iter().any(|(_, x)| matches!(x, tcg_ir::CostPart::Phyrexian(_))));
        if !phyrexian {
            break;
        }
    }
    if gave_up { Plan::GaveUp } else { Plan::None }
}

/// A payment's position as the plan tells them apart: the rules state, and what the payment (and any
/// payment inside it) still owes and asks.
fn position(g: &Game) -> (tcg_base::Hash128, String) {
    (g.state_hash(), format!("{:?}|{:?}|{:?}", g.payments(), g.paying_hybrid(), g.pending().map(|p| &p.kind)))
}

/// Where a source is probed: the payment's depth and what it pays for. A source probed for the
/// spell's payment isn't the same inside a filter's own payment, where restricted mana (106.6) may
/// pay or not (the Crafter's {C}, spendable on the filter, not on the spell from a hand).
type ProbeAt = (usize, Option<ObjectId>);

fn probe_at(g: &Game) -> ProbeAt {
    let of = match g.decision_context() {
        Some(DecisionContext::Pay { source, .. }) => source,
        _ => None,
    };
    (g.payments().len(), of)
}

/// One probe: the colors it makes, how much (when known), and whether it has a price (the player's).
type Probed = (Response, ProbeAt, Vec<usize>, Option<u32>, bool);

struct Planner {
    /// `pay_pick_with`'s cache of what sources make, for each place probed.
    known: Vec<(ProbeAt, Produces)>,
    /// The planner's own probe of each mana ability (`produces`), for each place probed.
    probes: Vec<Probed>,
    /// Positions proved hopeless: no way on from them finishes the payment.
    hopeless: HashSet<(tcg_base::Hash128, String)>,
    /// Positions left in the budget.
    left: u32,
    /// Whether a payment that leaves only Phyrexian life to pay (the player's choice) ends the plan.
    life: bool,
}

impl Planner {
    /// Whether the payment can be finished from `g`, its answers appended to `steps`; `None`: the
    /// budget ran out.
    fn solve(&mut self, g: &Game, steps: &mut Vec<Response>) -> Option<bool> {
        if paid(g) || (self.life && only_life_left(g)) {
            return Some(true);
        }
        let key = position(g);
        if self.hopeless.contains(&key) {
            return Some(false);
        }
        if self.left == 0 {
            return None;
        }
        self.left -= 1;
        let Some(p) = g.pending() else { return Some(false) };
        let mut gave_up = false;
        for r in self.moves(g) {
            trace::COPY.bump();
            let mut h = g.clone();
            if h.respond(p.id, r.clone()).is_err() {
                continue;
            }
            steps.push(r);
            match self.solve(&h, steps) {
                Some(true) => return Some(true),
                Some(false) => {}
                None => gave_up = true,
            }
            steps.pop();
        }
        if gave_up {
            return None;
        }
        self.hopeless.insert(key);
        Some(false)
    }

    /// Auto-pay's moves from `g`, in the order tried.
    fn moves(&mut self, g: &Game) -> Vec<Response> {
        let Some(p) = g.pending() else { return Vec::new() };
        let mut legal = Vec::new();
        g.legal(&mut legal);
        let parts: Vec<(u32, tcg_ir::CostPart)> = match g.decision_context() {
            Some(DecisionContext::Pay { parts, .. }) => parts.to_vec(),
            _ => Vec::new(),
        };
        let mine = |r: &Response| match (&p.kind, r) {
            (DecisionKind::ManaAbilities, Response::ActivateMana { .. } | Response::Done) => true,
            (DecisionKind::ChooseNumber { reason: Reason::ManaColor { .. }, .. }, Response::Number(_)) => true,
            // A color a mana ability's effect chooses while resolving (Nykthos' "choose a color").
            (DecisionKind::ChooseNumber { reason: Reason::ChooseColor, .. }, Response::Number(_)) => true,
            (DecisionKind::Pay { .. }, Response::Spend(_)) => true,
            // 107.4f: paying life for a Phyrexian symbol is the player's decision.
            (DecisionKind::Pay { .. }, Response::PayPart(i)) => {
                !parts.iter().any(|(j, x)| j == i && matches!(x, tcg_ir::CostPart::Phyrexian(_)))
            }
            (
                DecisionKind::ChooseObject { reason: Reason::Cost, from, remaining, can_stop: false },
                Response::Object(_),
            ) => from.len() as u32 <= *remaining,
            _ => false,
        };
        let first = pay_pick_with(g, self.known_at(g)).map(|i| legal[i].clone());
        let missing: Vec<usize> = shortfall(g)
            .map(|sf| (0..6).filter(|&c| sf.need[c] || (c < 5 && sf.hybrid[c])).collect())
            .unwrap_or_default();
        let mut out: Vec<Response> = first.iter().cloned().collect();
        let mut rest: Vec<(bool, usize, Response)> = Vec::new();
        let mut alike: Vec<(String, String, Vec<usize>)> = Vec::new();
        // How flexible each source is: every color its mana abilities make, together. A land with basic
        // land types has one ability per color (305.6): each made one color, and Breeding Pool was
        // tapped before a Forest.
        let mut width: Vec<(ObjectId, Vec<usize>)> = Vec::new();
        for r in legal.iter().filter(|r| matches!(r, Response::ActivateMana { .. })) {
            let Response::ActivateMana { source, .. } = r else { continue };
            let made = self.produces(g, r);
            match width.iter_mut().find(|(s, _)| s == source) {
                Some((_, cs)) => cs.extend(made.into_iter().filter(|c| !cs.contains(c)).collect::<Vec<_>>()),
                None => width.push((*source, made)),
            }
        }
        let width_of = |s: &ObjectId| width.iter().find(|(x, _)| x == s).map_or(0, |(_, cs)| cs.len());
        for r in legal.iter().filter(|r| mine(r) && Some(*r) != first.as_ref()) {
            match r {
                Response::ActivateMana { source, ability } => {
                    let made = self.produces(g, r);
                    // Nothing this payment can spend (106.6): tapping it can't help.
                    if made.is_empty() {
                        continue;
                    }
                    // Of several untapped sources alike (the same card, ability and mana), one.
                    let name = g.chars(*source).map(|c| c.name.clone()).unwrap_or_default();
                    let sig = (name, format!("{ability:?}"), made.clone());
                    if alike.contains(&sig) {
                        continue;
                    }
                    if let Some(Response::ActivateMana { source: f, ability: fa }) = &first
                        && g.chars(*f).map(|c| c.name.clone()).unwrap_or_default() == sig.0
                        && format!("{fa:?}") == sig.1
                        && self.produces(g, first.as_ref().expect("first")) == sig.2
                    {
                        continue;
                    }
                    // Whether it makes a color still missing (a colored or hybrid symbol's).
                    let useful = missing.iter().any(|c| made.contains(c));
                    rest.push((!useful, width_of(source), r.clone()));
                    alike.push(sig);
                }
                _ => rest.push((false, 0, r.clone())),
            }
        }
        // The sources making a color still missing first, then the rest; fewer colors first: the
        // plan is found soon (Kitchen Finks' {G/W}{G/W} from Rabanastre and Hidden Grotto's filter,
        // tried after every set of the lands making neither), and the flexible sources stay
        // untapped when a plan without them exists (the first plan found is taken).
        rest.sort_by_key(|(useless, colors, _)| (*useless, *colors));
        out.extend(rest.into_iter().map(|(_, _, r)| r));
        // A source whose use does more than tap it is the player's (`side_effects`), the careful
        // player's pick included.
        if let Some(f @ Response::ActivateMana { .. }) = &first {
            self.produces(g, f);
        }
        let mine: Vec<bool> = out.clone().iter().map(|r| !self.players(g, r)).collect();
        let mut k = mine.into_iter();
        out.retain(|_| k.next().unwrap_or(true));
        // "Choose a color" in a mana ability (Nykthos, Shrine to Nyx: W U B R G as 0–4): the colors
        // owed first, then every other: what it then adds may depend on the color (the devotion to
        // it), so the colors aren't alike even for generic mana (only white was tried, which made
        // nothing with devotion to red).
        if let DecisionKind::ChooseNumber { reason: Reason::ChooseColor, .. } = &p.kind
            && let Some(sf) = shortfall(g)
        {
            let owed = |i: u32| (i as usize) < 5 && (sf.need[i as usize] || sf.hybrid[i as usize]);
            out.sort_by_key(|r| !matches!(r, Response::Number(i) if owed(*i)));
        }
        // Spending (601.2h): the careful player's pick (owed colors first, then colorless, then a
        // color no payment needs) when there is one; the order of spending and of the cost's other
        // parts reaches the same end, and trying every order multiplied the positions.
        // Not inside a filter's own payment (605.3a), where which mana pays it matters to the cost
        // outside: Hidden Grotto's {1} paid with the only {W} that Kitchen Finks' {G/W} needed.
        if matches!(p.kind, DecisionKind::Pay { .. }) && first.is_some() && g.payments().len() == 1 {
            out.truncate(1);
        }
        // A color for mana: the colors owed, then one other (for generic mana the colors not owed are
        // alike; five ways per any-color source multiplied the positions).
        if let DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, .. } = &p.kind
            && let Some(sf) = shortfall(g)
        {
            let phyrexian: Vec<usize> = parts
                .iter()
                .filter_map(|(_, x)| match x {
                    tcg_ir::CostPart::Phyrexian(c) => Some(*c as usize),
                    _ => None,
                })
                .collect();
            let owed = |c: usize| c < 5 && (sf.need[c] || sf.hybrid[c] || phyrexian.contains(&c));
            let mut other = false;
            out.retain(|r| match r {
                Response::Number(i) => {
                    let c = colors.get(*i as usize).map_or(5, |&c| c as usize);
                    owed(c) || !std::mem::replace(&mut other, true)
                }
                _ => true,
            });
        }
        if matches!(p.kind, DecisionKind::ManaAbilities)
            && let Some(sf) = shortfall(g)
        {
            let phyrexian = parts.iter().any(|(_, x)| matches!(x, tcg_ir::CostPart::Phyrexian(_)));
            // 107.4f: the colors of Phyrexian symbols the pool doesn't pay yet (after what the colored
            // symbols take).
            let phyrexian_open: Vec<usize> = match g.paying() {
                Some((_, colored)) => {
                    let pool = g.paying_pool(p.decider);
                    (0..5)
                        .filter(|&c| {
                            let n =
                                parts.iter().filter(|(_, x)| *x == tcg_ir::CostPart::Phyrexian(c as u8)).count() as u32;
                            n > pool[c].saturating_sub(colored[c])
                        })
                        .collect()
                }
                None => Vec::new(),
            };
            if !sf.short && phyrexian_open.is_empty() {
                // The pool pays it all: more mana changes nothing (a filter's or Nykthos' tap only
                // multiplied the positions: Rimeshield Frost Giant's search ran out of budget).
                out.retain(|r| !matches!(r, Response::ActivateMana { .. }));
            } else if !sf.short {
                // All paid but Phyrexian symbols: only a source making one of their colors helps, and
                // stopping stays a way (the rest is life, the player's choice, on the plan's second
                // pass). Stopping was refused: every other source was tapped first (all five lands
                // for {B/P}).
                let keep: Vec<bool> = out
                    .clone()
                    .iter()
                    .map(|r| {
                        !matches!(r, Response::ActivateMana { .. })
                            || self.produces(g, r).iter().any(|c| phyrexian_open.contains(c))
                    })
                    .collect();
                let mut k = keep.into_iter();
                out.retain(|_| k.next().unwrap_or(true));
                // Mana first, stopping last.
                out.sort_by_key(|r| *r == Response::Done);
            } else {
                // Short: stopping now can't pay.
                out.retain(|r| *r != Response::Done);
                // Not enough mana in all the sources left (each counted once, at its largest
                // ability): hopeless. A source whose amount can't be known counts as any amount.
                if !phyrexian && let Some((generic, colored)) = g.paying() {
                    let pool = g.paying_pool(p.decider);
                    let mut by_source: Vec<(ObjectId, Option<u32>, Vec<usize>)> = Vec::new();
                    // Every source auto-pay may use, not only the moves (of several alike, one is a
                    // move; all count); the player's sources don't.
                    for r in legal.iter().filter(|r| matches!(r, Response::ActivateMana { .. })) {
                        let Response::ActivateMana { source, .. } = r else { continue };
                        let (made, n, priced) = self.probed(g, r);
                        if priced {
                            continue;
                        }
                        match by_source.iter_mut().find(|(s, _, _)| s == source) {
                            Some((_, m, colors)) => {
                                *m = m.zip(n).map(|(a, b)| a.max(b));
                                colors.extend(made);
                            }
                            None => by_source.push((*source, n, made)),
                        }
                    }
                    let most = |pred: &dyn Fn(&[usize]) -> bool| -> Option<u32> {
                        by_source.iter().filter(|(_, _, c)| pred(c)).try_fold(0u32, |t, (_, n, _)| n.map(|n| t + n))
                    };
                    let total_owed = generic + colored.iter().sum::<u32>();
                    let total_have: u32 = pool.iter().sum();
                    let enough_total = most(&|_| true).is_none_or(|m| total_have + m >= total_owed);
                    // Every set of colors (Hall's condition), not each color alone: {G}{G}{W}{W} from a
                    // {G} source, a {W} one and one making {G} or {W} is short though each color
                    // alone isn't (2026-11-30: a search of 3,459 positions to find it, Ghalta and
                    // Mavren). Each source counts once toward a set, at its largest amount.
                    let enough_colors = (1u32..32).all(|set| {
                        let in_set = |c: usize| set & (1 << c) != 0;
                        let owed: u32 = (0..5).filter(|&c| in_set(c)).map(|c| colored[c]).sum();
                        let have: u32 = (0..5).filter(|&c| in_set(c)).map(|c| pool[c]).sum();
                        owed <= have
                            || most(&|cs| cs.iter().any(|&c| c < 5 && in_set(c))).is_none_or(|m| have + m >= owed)
                    });
                    // 107.4c: {C} symbols, only from colorless mana.
                    let colorless = g.paying_colorless();
                    let enough_colors = enough_colors
                        && (colorless <= pool[5]
                            || most(&|cs| cs.contains(&5)).is_none_or(|m| pool[5] + m >= colorless));
                    // 107.4e: each hybrid symbol needs mana of one of its colors. (107.4h: with {S} in the
                    // cost, every symbol is matched this way; {S} and {C} masks name no color and
                    // count with the total only: which sources are snow, the kernel's spends judge.)
                    let masks: Vec<u8> = g.paying_hybrid().into_iter().filter(|m| m & 0x1f != 0).collect();
                    let any_of = (0..5).filter(|&c| masks.iter().any(|m| m & (1 << c) != 0)).collect::<Vec<usize>>();
                    let have_hybrid: u32 = any_of.iter().map(|&c| pool[c]).sum();
                    let enough_hybrid = masks.is_empty()
                        || most(&|cs| cs.iter().any(|c| any_of.contains(c)))
                            .is_none_or(|m| have_hybrid + m >= masks.len() as u32);
                    if !enough_total || !enough_colors || !enough_hybrid {
                        return Vec::new();
                    }
                }
            }
            if sf.short && !sf.generic_short && !sf.hybrid.contains(&true) && !phyrexian {
                // Only colors are missing: a source that doesn't make a missing color can't help ({B}{B}
                // owed: every set of the lands making {C} and {G} was tried). A filter's own cost is
                // paid inside its activation (605.3a), where the plan looks at that payment's
                // shortfall: tapping a source for it here first reaches the same positions.
                let keep: Vec<bool> = out
                    .clone()
                    .iter()
                    .map(|r| {
                        !matches!(r, Response::ActivateMana { .. })
                            || self.produces(g, r).iter().any(|&c| c < 6 && sf.need[c])
                    })
                    .collect();
                let mut k = keep.into_iter();
                out.retain(|_| k.next().unwrap_or(true));
            }
            if sf.need.iter().chain(sf.hybrid.iter()).any(|&x| x) {
                // A color owed that no source here makes, nor the pool: hopeless.
                let makes: Vec<usize> = out
                    .clone()
                    .iter()
                    .filter(|r| matches!(r, Response::ActivateMana { .. }))
                    .flat_map(|r| self.produces(g, r))
                    .collect();
                let owed = (0..6).filter(|&c| sf.need[c]).all(|c| makes.contains(&c))
                    && (!sf.hybrid.contains(&true) || (0..5).any(|c| sf.hybrid[c] && makes.contains(&c)));
                if !owed {
                    return Vec::new();
                }
            }
        }
        out
    }

    /// A mana ability's probe here, found once per place in a plan.
    fn probed(&mut self, g: &Game, r: &Response) -> (Vec<usize>, Option<u32>, bool) {
        let at = probe_at(g);
        if let Some((_, _, made, amount, side)) = self.probes.iter().find(|(k, a, ..)| k == r && *a == at) {
            return (made.clone(), *amount, *side);
        }
        let (made, amount, side) = probe(g, r);
        self.probes.push((r.clone(), at, made.clone(), amount, side));
        (made, amount, side)
    }

    /// What a mana ability makes here (`probe`).
    fn produces(&mut self, g: &Game, r: &Response) -> Vec<usize> {
        self.probed(g, r).0
    }

    /// Whether using it is the player's decision (`side_effects`): never a move.
    fn players(&mut self, g: &Game, r: &Response) -> bool {
        self.probed(g, r).2
    }

    /// `pay_pick_with`'s cache for this place.
    fn known_at(&mut self, g: &Game) -> &mut Produces {
        let at = probe_at(g);
        let i = match self.known.iter().position(|(a, _)| *a == at) {
            Some(i) => i,
            None => {
                self.known.push((at, Produces::new()));
                self.known.len() - 1
            }
        };
        &mut self.known[i].1
    }
}

/// Whether a mana ability did more than tap `source` and add mana: anything else is the player's
/// decision, never auto-pay's (the owner, 2026-11-29: auto-pay doesn't rule over the player's
/// intentions). A sacrifice (a Treasure, Lotus Petal), life lost or damage dealt (a painland, City
/// of Brass), counters removed, a card discarded or exiled, another permanent tapped (Survivors'
/// Encampment's creature), or a creature tapped at all (it could attack or block): the player taps
/// that source themselves, and auto-pay finishes from the pool.
fn side_effects(before: &View, after: &View, source: ObjectId) -> bool {
    type Counters = Vec<(String, u32)>;
    // A player: life, library, hand, graveyard, counters (poison, energy, …).
    let players = |v: &View| -> Vec<(i64, u32, usize, usize, Counters)> {
        v.players.iter().map(|p| (p.life, p.library, p.hand.len(), p.graveyard.len(), p.counters.clone())).collect()
    };
    // A permanent: tapped (the source's own tap aside), counters, damage.
    let permanents = |v: &View| -> Vec<(ObjectId, bool, Counters, u32)> {
        v.battlefield.iter().map(|o| (o.id, o.tapped && o.id != source, o.counters.clone(), o.damage)).collect()
    };
    players(before) != players(after)
        || permanents(before) != permanents(after)
        || before.exile.len() != after.exile.len()
        || before.stack.len() != after.stack.len()
}

/// What a mana ability does here, tried on a copy to the end: the colors it can make that this
/// payment can spend (106.6), and how much it adds (`None`: can't be known). An ability whose own
/// cost asks for mana (605.3a: a filter's {1}) makes any color, any amount, as other mana pays it. A
/// cost that isn't mana (tapping a creature, sacrificing it) is paid with the first choice; colors
/// are those offered, and the amount is what the first adds. Mana this payment can't spend
/// (Cavern of Souls' for another creature type) counts as nothing. Third: whether using it does
/// more than tap the source and add mana (`side_effects`), which makes it the player's to use.
pub(super) fn probe(g: &Game, r: &Response) -> (Vec<usize>, Option<u32>, bool) {
    let Some(p) = g.pending() else { return (Vec::new(), Some(0), false) };
    let source = match r {
        Response::ActivateMana { source, .. } => Some(*source),
        _ => None,
    };
    // A creature tapped for mana could have attacked or blocked: the player's, whatever it makes
    // (checked first: a creature filter, Viridian Acolyte's "{1}, {T}", was missed past its cost).
    let creature = source.is_some_and(|s| g.chars(s).is_some_and(|c| c.types.contains(&tcg_ir::CardType::Creature)));
    trace::COPY.bump();
    let mut h = g.clone();
    if h.respond(p.id, r.clone()).is_err() {
        return (Vec::new(), Some(0), false);
    }
    let (made, amount, side) =
        probe_rest(g, h, g.payments().len(), g.paying_pool(p.decider), p.decider, source, 0, None);
    (made, amount, side || creature)
}

/// `probe` from a copy where the ability was activated: its other questions answered (a cost that
/// isn't mana with the first choice, a color of mana with the first, "choose a color" with each),
/// then what it added measured against `pool` and the game compared with `before`. `filter`: the
/// filter's state when its own cost was already paid on this copy (a color's probe, below).
#[allow(clippy::too_many_arguments)]
fn probe_rest(
    before: &Game,
    mut h: Game,
    outer: usize,
    pool: [u32; 6],
    who: PlayerId,
    source: Option<ObjectId>,
    depth: u8,
    filter: Option<(bool, u32)>,
) -> (Vec<usize>, Option<u32>, bool) {
    let mut colors: Option<Vec<usize>> = None;
    // 605.3a: a filter, whose own cost asks for mana: whether that cost has a price (anything but {T}:
    // Chromatic Star's sacrifice was missed once, and auto-pay sacrificed it), and the mana every
    // payment inside it cost. Its cost is paid on the copy as the careful player would, from the
    // other sources, to see what the filter adds. (Read as "any color, any amount", a "{1}, {T}: Add
    // {W}{U}" artifact made every Hall's-condition bound pass: 2,926 positions to find that {4}{G}{G}
    // had one {G} source auto-pay may use, 2026-12-02.)
    let mut filter = filter;
    let mut depth_seen = outer;
    let mut known: Vec<(usize, Produces)> = Vec::new();
    let mut inner_made = 0u32;
    for _ in 0..40 {
        let Some(q) = h.pending().cloned() else { break };
        let inner = h.payments();
        if inner.len() > depth_seen {
            // A payment begun inside: its whole cost, once.
            let cost = inner.last().map_or(0, |(n, c)| n + c.iter().sum::<u32>());
            if filter.is_none() && cost > 0 {
                let priced = matches!(h.decision_context(), Some(DecisionContext::Pay { parts, .. })
                    if parts.iter().any(|(_, x)| !matches!(x, tcg_ir::CostPart::Tap)));
                filter = Some((priced, 0));
            }
            if let Some((_, spent)) = &mut filter {
                *spent += cost;
            }
        }
        depth_seen = inner.len();
        if inner.len() > outer && filter.is_some() {
            let priced = filter.is_some_and(|(p, _)| p);
            let i = match known.iter().position(|(d, _)| *d == inner.len()) {
                Some(i) => i,
                None => {
                    known.push((inner.len(), Produces::new()));
                    known.len() - 1
                }
            };
            let mut legal = Vec::new();
            h.legal(&mut legal);
            let answer = match pay_pick_with(&h, &mut known[i].1) {
                Some(k) => legal[k].clone(),
                // The other sources can't pay it here: any color, any amount.
                None if matches!(q.kind, DecisionKind::ManaAbilities | DecisionKind::Pay { .. }) => {
                    return ((0..6).collect(), None, priced);
                }
                None => match legal.into_iter().find(|x| *x != Response::Cancel) {
                    Some(x) => x,
                    None => return ((0..6).collect(), None, priced),
                },
            };
            // Mana a source tapped for the filter's own cost adds (not the filter's: it is spent on
            // that cost).
            let taps = matches!(answer, Response::ActivateMana { .. })
                || matches!(q.kind, DecisionKind::ChooseNumber { reason: Reason::ManaColor { .. }, .. });
            let units = h.mana_units(who).len();
            if h.respond(q.id, answer).is_err() {
                return ((0..6).collect(), None, priced);
            }
            if taps && h.payments().len() > outer {
                inner_made += h.mana_units(who).len().saturating_sub(units) as u32;
            }
            continue;
        }
        // "Choose a color" as it resolves (Nyx Lotus, Nykthos): what it makes may depend on the color
        // (the devotion to it), so each is tried: the colors that make something, at the most any
        // makes. (Taken as the payment's own question, the probe stopped there and saw nothing:
        // Nyx Lotus was never used.) Also after a filter's own cost (605.3a: "{2}, {T}: Choose a color"),
        // the filter's spend carried into each color's probe: read as "any color, any amount", it made
        // every Hall's-condition bound pass and every owed color look made, and a {3}{R}{R} plan
        // searched 1,976 positions (2026-12-03).
        if let DecisionKind::ChooseNumber { reason: Reason::ChooseColor, .. } = q.kind {
            if depth > 1 {
                return ((0..6).collect(), None, filter.is_some_and(|(p, _)| p));
            }
            let mut legal = Vec::new();
            h.legal(&mut legal);
            let (mut made, mut most, mut side) = (Vec::new(), Some(0u32), false);
            for a in legal.into_iter().filter(|x| matches!(x, Response::Number(_))) {
                trace::COPY.bump();
                let mut k = h.clone();
                if k.respond(q.id, a).is_err() {
                    continue;
                }
                let (m, n, s) = probe_rest(before, k, outer, pool, who, source, depth + 1, filter);
                for c in m {
                    if !made.contains(&c) {
                        made.push(c);
                    }
                }
                most = most.zip(n).map(|(a, b)| a.max(b));
                side |= s;
            }
            return (made, most, side);
        }
        // Back at the payment's own level (asking for more mana, or already to spend it: the pool
        // covers the cost), with no color left to choose: the ability is done.
        let choosing_color = matches!(q.kind, DecisionKind::ChooseNumber { reason: Reason::ManaColor { .. }, .. });
        if inner.len() <= outer && !choosing_color {
            break;
        }
        let answer = match &q.kind {
            DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors: cs }, .. } => {
                colors.get_or_insert_with(|| cs.iter().map(|&c| c as usize).collect());
                Response::Number(0)
            }
            _ => {
                let mut legal = Vec::new();
                h.legal(&mut legal);
                match legal.into_iter().find(|x| *x != Response::Cancel) {
                    Some(x) => x,
                    None => return (Vec::new(), Some(0), false),
                }
            }
        };
        if h.respond(q.id, answer).is_err() {
            return (Vec::new(), Some(0), false);
        }
    }
    let done = h.payments().len() <= outer
        && !matches!(
            h.pending().map(|q| &q.kind),
            Some(DecisionKind::ChooseNumber { reason: Reason::ManaColor { .. }, .. })
        );
    if !done {
        // Still asking after all those answers: unknown.
        return ((0..6).collect(), None, filter.is_some_and(|(p, _)| p));
    }
    let after = h.paying_pool(who);
    if let Some((priced, spent)) = filter {
        // What it added is at most the pool's growth plus the mana spent inside it that was in the pool
        // before (the spend may have taken mana already there, of a color the filter also makes); mana
        // made inside, by the sources tapped for its cost, isn't the filter's (counted as the filter's,
        // a "{1}, {T}: Add one mana of any color" made two, and {5}{G}{G} with one green source passed
        // every bound: 4,000 positions, 2026-12-12). Its colors at most those offered, those the pool
        // gained, and those it had (spent there, then made again).
        let from_pool = spent.saturating_sub(inner_made);
        let grew = (after.iter().sum::<u32>() + from_pool).saturating_sub(pool.iter().sum::<u32>());
        let mut made: Vec<usize> = colors.unwrap_or_default();
        made.extend((0..6).filter(|&c| (after[c] > pool[c] || pool[c] > 0) && !made.contains(&c)).collect::<Vec<_>>());
        made.sort_unstable();
        return (made, Some(grew), priced);
    }
    let added: u32 = (0..6).map(|c| after[c].saturating_sub(pool[c])).sum();
    let made: Vec<usize> = match colors {
        // The colors offered, if the first one's mana is spendable here (the others alike, 106.6).
        Some(cs) if added > 0 => cs,
        Some(_) => Vec::new(),
        None => (0..6).filter(|&c| after[c] > pool[c]).collect(),
    };
    let side =
        source.is_some_and(|s| side_effects(&before.view(Audience::Omniscient), &h.view(Audience::Omniscient), s));
    (made, Some(added), side)
}

/// 107.4f: all the mana is paid and only Phyrexian symbols are left, which no mana in the pool can
/// pay: paying 2 life for each is the player's decision (Vault Skirge's {B/P} without a {B} source).
/// Auto-pay has done its part; the player is asked.
pub(super) fn only_life_left(g: &Game) -> bool {
    let Some(p) = g.pending() else { return false };
    let Some(DecisionContext::Pay { parts, .. }) = g.decision_context() else { return false };
    let pool = g.paying_pool(p.decider);
    matches!(p.kind, DecisionKind::Pay { .. })
        && g.payments().len() == 1
        && g.paying_mana_paid()
        && !parts.is_empty()
        && parts.iter().all(|(_, x)| matches!(x, tcg_ir::CostPart::Phyrexian(c) if pool[*c as usize] == 0))
}

/// Paid: the cost is paid, or all its mana is and what's left is the player's (what to sacrifice,
/// exile, …; not a Phyrexian symbol, which a color could pay). Not while a filter's own cost is paid
/// inside it (its {1} paid is not the spell paid: that was taken for a finish, and the {R} the spell
/// needed spent on it).
pub(super) fn paid(h: &Game) -> bool {
    if h.paying().is_none() {
        return true;
    }
    let Some(q) = h.pending() else { return false };
    h.payments().len() == 1
        && !matches!(q.kind, DecisionKind::ManaAbilities)
        // 107.4e: hybrid symbols stay listed once paid; the kernel matches them with the mana spent.
        && h.paying_mana_paid()
        && !matches!(h.decision_context(), Some(DecisionContext::Pay { parts, .. })
        if parts.iter().any(|(_, x)| matches!(x, tcg_ir::CostPart::Phyrexian(_))))
}

/// What each mana ability was found to make, kept for one plan: finding it copies the game, and the
/// plan's positions ask about the same sources.
type Produces = Vec<(Response, Vec<usize>)>;

/// The careful player's next answer (lands before creatures, colors first, flexible sources last),
/// or `None` when it doesn't know: the plan's first try at each position, and the finish of a cost
/// once its mana is paid.
/// What the pool still lacks for the cost being paid.
struct Shortfall {
    /// Colors owed that the pool can't pay (W U B R G, then C: a {C} symbol, 107.4c, which only
    /// colorless mana pays).
    need: Vec<bool>,
    /// Colors that would pay a hybrid symbol the pool can't (107.4e).
    hybrid: [bool; 5],
    /// Anything missing at all: a color, a hybrid symbol or generic mana.
    short: bool,
    /// Generic mana missing (after the colors owed are set aside).
    generic_short: bool,
}

/// 106.4, 106.6: what the pool (with the restricted mana this payment can spend) still lacks.
fn shortfall(g: &Game) -> Option<Shortfall> {
    let p = g.pending()?;
    let (generic, colored) = g.paying()?;
    let pool = g.paying_pool(p.decider);
    // 107.4c: {C} symbols (counted in `generic` by `paying`) take colorless mana first; mana of a color
    // can't pay them (with {W} floating, {C}{C} owed read "1 spare" and no source was tapped).
    let colorless = g.paying_colorless();
    let generic = generic.saturating_sub(colorless);
    let mut need: Vec<bool> = (0..5).map(|c| colored[c] > pool[c]).collect();
    need.push(colorless > pool[5]);
    let missing_colored: u32 =
        (0..5).map(|c| colored[c].saturating_sub(pool[c])).sum::<u32>() + colorless.saturating_sub(pool[5]);
    let spare: u32 =
        (0..5).map(|c| pool[c].saturating_sub(colored[c])).sum::<u32>() + pool[5].saturating_sub(colorless);
    let mut left: Vec<u32> = (0..5).map(|c| pool[c].saturating_sub(colored[c])).collect();
    let mut hybrid = [false; 5];
    for mask in g.paying_hybrid() {
        let mut colors = (0..5).filter(|c| mask & (1 << c) != 0);
        match colors.clone().find(|&c| left[c] > 0) {
            Some(c) => left[c] -= 1,
            None => colors.by_ref().for_each(|c| hybrid[c] = true),
        }
    }
    let short = missing_colored > 0 || hybrid.contains(&true) || spare < generic;
    Some(Shortfall { need, hybrid, short, generic_short: spare < generic })
}

fn pay_pick_with(g: &Game, known: &mut Produces) -> Option<usize> {
    trace::PAY_PICK.bump();
    let p = g.pending()?;
    let (_, colored) = g.paying()?;
    // 106.6: restricted mana this payment can spend counts (Cavern of Souls' {G} for its creature
    // spell: without it the {G} looked missing, and the search tapped both Mountains too).
    let pool = g.paying_pool(p.decider);
    // 107.4f: Phyrexian symbols still owed, by color: paid with mana when a source makes it;
    // paying 2 life instead is the player's decision, never auto-pay's.
    let parts: Vec<(u32, tcg_ir::CostPart)> = match g.decision_context() {
        Some(DecisionContext::Pay { parts, .. }) => parts.to_vec(),
        _ => Vec::new(),
    };
    let phyrexian: Vec<u32> =
        (0..5u8).map(|c| parts.iter().filter(|(_, x)| *x == tcg_ir::CostPart::Phyrexian(c)).count() as u32).collect();
    // Colors still missing after the pool, and whether anything is missing at all. 107.4e: the
    // colors that pay a hybrid symbol the pool can't (`generic` counts the symbols, but not any mana
    // pays them: {C} for {G/W} was rolled back every turn, a watch mode report).
    let Shortfall { need, hybrid, short, .. } = shortfall(g)?;
    let missing_colored = need.iter().filter(|&&x| x).count();
    let missing_hybrid = hybrid.contains(&true);
    let mut legal = Vec::new();
    g.legal(&mut legal);
    let is_creature = |o: &ObjectId| g.chars(*o).is_some_and(|c| c.types.contains(&tcg_ir::CardType::Creature));
    match &p.kind {
        DecisionKind::ManaAbilities => {
            // What each mana ability can make, found by trying it on a copy (a snapshot
            // is cheap, P3): the pool difference, or the colors it lets the player choose.
            let produces = |r: &Response| -> Vec<usize> {
                trace::COPY.bump();
                let mut h = g.clone();
                if h.respond(p.id, r.clone()).is_err() {
                    return Vec::new();
                }
                if let Some(DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, .. }) =
                    h.pending().map(|q| &q.kind)
                {
                    return colors.iter().map(|&c| c as usize).collect();
                }
                // What it added. Else, an ability with a cost of its own (a filter: "{1}, {T}:
                // Add one mana of any color") asks for that payment first: count it as any color;
                // it's tried last (sorted by the number of colors). The pool is read first: after
                // a plain tap the player is still activating mana abilities too (that test alone
                // made every land "any color").
                let after = h.paying_pool(p.decider);
                let made: Vec<usize> = (0..6).filter(|&c| after[c] > pool[c]).collect();
                if made.is_empty()
                    && matches!(
                        h.pending().map(|q| &q.kind),
                        Some(DecisionKind::ManaAbilities | DecisionKind::Pay { .. })
                    )
                {
                    return (0..6).collect();
                }
                made
            };
            // Candidates: (index, colors, from a creature). Lands first, then sources
            // making fewer colors (keep flexible ones for later).
            let cands: Vec<(usize, Vec<usize>, bool, ObjectId)> = legal
                .iter()
                .enumerate()
                .filter_map(|(i, r)| match r {
                    Response::ActivateMana { source, .. } => {
                        let made = match known.iter().find(|(k, _)| k == r) {
                            Some((_, made)) => made.clone(),
                            None => {
                                let made = produces(r);
                                known.push((r.clone(), made.clone()));
                                made
                            }
                        };
                        Some((i, made, is_creature(source), *source))
                    }
                    _ => None,
                })
                .filter(|c| !c.1.is_empty())
                .collect();
            // A source's flexibility is every color its abilities make together (a land with basic land
            // types has one ability per color, 305.6: a Breeding Pool isn't a Forest).
            let width = |s: ObjectId| {
                let mut cs: Vec<usize> = Vec::new();
                for c in cands.iter().filter(|c| c.3 == s) {
                    cs.extend(c.1.iter().filter(|x| !cs.contains(x)).copied().collect::<Vec<_>>());
                }
                cs.len()
            };
            let widths: Vec<usize> = cands.iter().map(|c| width(c.3)).collect();
            let mut keyed: Vec<_> = cands.into_iter().zip(widths).collect();
            keyed.sort_by_key(|(c, w)| (c.2, *w));
            let cands: Vec<(usize, Vec<usize>, bool, ObjectId)> = keyed.into_iter().map(|(c, _)| c).collect();
            let choice = if missing_colored > 0 {
                cands.iter().find(|c| c.1.iter().any(|&x| x < 6 && need[x])).map(|c| c.0)
            } else if missing_hybrid {
                cands.iter().find(|c| c.1.iter().any(|&x| x < 5 && hybrid[x])).map(|c| c.0)
            } else if short {
                cands.first().map(|c| c.0)
            } else {
                // A Phyrexian symbol whose color a source can make (and the pool lacks).
                cands
                    .iter()
                    .find(|c| c.1.iter().any(|&x| x < 5 && phyrexian[x] > pool[x].saturating_sub(colored[x])))
                    .map(|c| c.0)
            };
            // A color still owed that no source makes: the payment can't finish; stop (the
            // player cancels). Without this the lookahead below took any source whose copy
            // "finished" by abandoning the payment, tapping lands for nothing.
            if (missing_colored > 0 || missing_hybrid) && choice.is_none() {
                return None;
            }
            // (Whether this choice leads to a finished payment is the plan's question: it tries
            // the other sources when it doesn't.)
            choice.or_else(|| (!short).then(|| legal.iter().position(|r| *r == Response::Done)).flatten())
        }
        DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, .. } => {
            let among = |wanted: &[bool]| -> Vec<usize> {
                (0..colors.len()).filter(|&i| (colors[i] as usize) < 5 && wanted[colors[i] as usize]).collect()
            };
            let mut owed = among(&need);
            if owed.is_empty() {
                owed = among(&hybrid);
            }
            // Several owed colors: the first one; the plan tries the others when it starves a later
            // symbol that only this source makes (a five-color spell).
            let i = owed.first().copied().unwrap_or(0);
            legal.iter().position(|r| *r == Response::Number(i as u32))
        }
        // A cost's choice with nothing to choose: every candidate must be taken ("Sacrifice this
        // artifact", the only creature to sacrifice). It is part of paying the cost (601.2h), and there
        // is nothing to ask (as the language's `choose` takes all when there are no more than it
        // needs); the kernel still records the decision, answered here.
        DecisionKind::ChooseObject { reason: Reason::Cost, from, remaining, can_stop: false }
            if from.len() as u32 <= *remaining =>
        {
            legal.iter().position(|r| matches!(r, Response::Object(_)))
        }
        DecisionKind::Pay { colored: owed, .. } => {
            // A spend option's color: a color, or a particular unit's (106.3, 106.6).
            let units = g.mana_units(p.decider);
            let color = |r: &Response| match r {
                Response::Spend(c) if *c < 6 => Some(*c as usize),
                Response::Spend(c) => units.get(usize::from(*c - 6)).map(|u| u.0 as usize),
                _ => None,
            };
            // The colors the payments this one is inside still owe (a filter's {1} is paid inside the
            // spell's payment: the {W} that spell needs isn't for it, Angel's Mercy and Talon Gates).
            let all = g.payments();
            let outer: Vec<u32> = (0..5).map(|c| all.iter().rev().skip(1).map(|o| o.1[c]).sum()).collect();
            // Mana of a color still owed; else colorless; else a color no payment needs; else mana no
            // colored symbol of this one needs; else any.
            legal
                .iter()
                .position(|r| color(r).is_some_and(|c| c < 5 && owed[c] > 0))
                .or_else(|| legal.iter().position(|r| color(r) == Some(5)))
                .or_else(|| legal.iter().position(|r| color(r).is_some_and(|c| c < 5 && owed[c] == 0 && outer[c] == 0)))
                .or_else(|| legal.iter().position(|r| color(r).is_some_and(|c| c == 5 || owed[c] == 0)))
                .or_else(|| legal.iter().position(|r| matches!(r, Response::Spend(_))))
                // Other parts (tapping, sacrificing, …) start their own choices; a Phyrexian symbol
                // left over would be paid with life, which is the player's choice.
                .or_else(|| {
                    legal.iter().position(|r| {
                        matches!(r, Response::PayPart(i)
                        if !parts.iter().any(|(j, x)| j == i && matches!(x, tcg_ir::CostPart::Phyrexian(_))))
                    })
                })
        }
        _ => None,
    }
}
