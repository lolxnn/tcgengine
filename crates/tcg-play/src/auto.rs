//! Playing for the player: auto-pass (stopping where a player would want to act), auto-pay (lands
//! before creatures, colors first; it stops when it doesn't know), and the random agent.

use super::*;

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
    pub(super) fn auto_pay(&mut self) -> Result<(), String> {
        let mut search = true;
        for _ in 0..200 {
            match pay_pick_searching(self.game()?, true, &mut search) {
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

/// Positions the search of a way to finish a payment may visit from one step.
const SEARCH_BUDGET: u32 = 300;

/// One auto-pay step: the index of the legal response to make, or `None` when it doesn't know
/// what to do. With `lookahead`, a mana ability is preferred when finishing the payment
/// greedily after it (on a copy of the game) succeeds. `search`: whether the search may run; set
/// to false when it ran out of budget and found nothing (one payment's later steps then don't
/// search again).
pub(super) fn pay_pick_searching(g: &Game, lookahead: bool, search: &mut bool) -> Option<usize> {
    let mut known = Produces::new();
    let pick = pay_pick_with(g, lookahead, &mut known);
    if !lookahead {
        return pick;
    }
    // The pick is right when paying greedily after it finishes. Else a search of every way auto-pay
    // could go from here, its first step: greedy picks spent the {R} a spell needed on a filter's
    // {1} with a {G} at hand (Heated Debate), tapped Crystal Vein for {C} when only sacrificing it
    // for {C}{C} paid (Whetwheel): the spell abandoned, though payable (the audit, auto_audit.rs).
    let p = g.pending()?;
    let mut legal = Vec::new();
    g.legal(&mut legal);
    if let Some(i) = pick {
        let mut h = g.clone();
        if h.respond(p.id, legal[i].clone()).is_ok() && greedy_finishes(&mut h, &mut known) {
            return Some(i);
        }
    }
    if !*search {
        return pick;
    }
    let mut budget = SEARCH_BUDGET;
    let found = search_finish(g, &mut known, &mut budget);
    // A search that used its whole budget and found nothing won't do better one step further into
    // the same payment: each step searched again, and a payment auto-pay can't finish cost
    // hundreds of copies of the game per step (0.45 s to cast Rimeshield Frost Giant in
    // auto_pass_stops_are_predictable, a profile: search_finish was 46% of the run).
    if found.is_none() && budget == 0 {
        *search = false;
    }
    found.or(pick)
}

/// Paid: the cost is paid, or all its mana is and what's left is the player's (what to sacrifice,
/// exile, …; not a Phyrexian symbol, which a color could pay). Not while a filter's own cost is paid
/// inside it (its {1} paid is not the spell paid: that was taken for a finish, and the {R} the spell
/// needed spent on it).
fn paid(h: &Game) -> bool {
    if h.paying().is_none() {
        return true;
    }
    let Some(q) = h.pending() else { return false };
    h.payments().len() == 1
        && !matches!(q.kind, DecisionKind::ManaAbilities)
        && h.paying() == Some((0, [0; 5]))
        && h.paying_hybrid().is_empty()
        && !matches!(h.decision_context(), Some(DecisionContext::Pay { parts, .. })
            if parts.iter().any(|(_, x)| matches!(x, tcg_ir::CostPart::Phyrexian(_))))
}

/// The first step of a way to finish the payment by auto-pay's own moves (mana abilities, their
/// colors, spending, the cost's other parts but a Phyrexian symbol's life, a choice with nothing to
/// choose), found depth first within `budget` positions.
fn search_finish(g: &Game, known: &mut Produces, budget: &mut u32) -> Option<usize> {
    let p = g.pending()?;
    let mut legal = Vec::new();
    g.legal(&mut legal);
    let parts: Vec<(u32, tcg_ir::CostPart)> = match g.decision_context() {
        Some(DecisionContext::Pay { parts, .. }) => parts.to_vec(),
        _ => Vec::new(),
    };
    let mine = |r: &Response| match (&p.kind, r) {
        (DecisionKind::ManaAbilities, Response::ActivateMana { .. } | Response::Done) => true,
        (DecisionKind::ChooseNumber { reason: Reason::ManaColor { .. }, .. }, Response::Number(_)) => true,
        (DecisionKind::Pay { .. }, Response::Spend(_)) => true,
        (DecisionKind::Pay { .. }, Response::PayPart(i)) => {
            !parts.iter().any(|(j, x)| j == i && matches!(x, tcg_ir::CostPart::Phyrexian(_)))
        }
        (
            DecisionKind::ChooseObject { reason: Reason::Cost, from, remaining, can_stop: false },
            Response::Object(_),
        ) => from.len() as u32 <= *remaining,
        _ => false,
    };
    for (i, r) in legal.iter().enumerate().filter(|(_, r)| mine(r)) {
        if *budget == 0 {
            return None;
        }
        *budget -= 1;
        let mut h = g.clone();
        if h.respond(p.id, r.clone()).is_err() {
            continue;
        }
        if paid(&h) || greedy_finishes(&mut h.clone(), known) || search_finish(&h, known, budget).is_some() {
            return Some(i);
        }
    }
    None
}

/// What each mana ability was found to make, kept while one step looks ahead: finding it copies the
/// game, and the steps it looks ahead to ask about the same sources.
type Produces = Vec<(Response, Vec<usize>)>;

fn pay_pick_with(g: &Game, lookahead: bool, known: &mut Produces) -> Option<usize> {
    trace::PAY_PICK.bump();
    let p = g.pending()?;
    let (generic, colored) = g.paying()?;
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
    // Colors still missing after the pool, and whether anything is missing at all.
    let need: Vec<bool> = (0..5).map(|c| colored[c] > pool[c]).collect();
    let missing_colored: u32 = (0..5).map(|c| colored[c].saturating_sub(pool[c])).sum();
    let spare: u32 = (0..6).map(|c| pool[c].saturating_sub(if c < 5 { colored[c] } else { 0 })).sum();
    // 107.4e: the colors that pay a hybrid symbol the pool can't (`generic` counts the symbols, but
    // not any mana pays them: {C} for {G/W} was rolled back every turn, a watch mode report).
    let mut left: Vec<u32> = (0..5).map(|c| pool[c].saturating_sub(colored[c])).collect();
    let mut hybrid = [false; 5];
    for mask in g.paying_hybrid() {
        let mut colors = (0..5).filter(|c| mask & (1 << c) != 0);
        match colors.clone().find(|&c| left[c] > 0) {
            Some(c) => left[c] -= 1,
            None => colors.by_ref().for_each(|c| hybrid[c] = true),
        }
    }
    let missing_hybrid = hybrid.contains(&true);
    let short = missing_colored > 0 || missing_hybrid || spare < generic;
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
            let mut cands: Vec<(usize, Vec<usize>, bool)> = legal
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
                        Some((i, made, is_creature(source)))
                    }
                    _ => None,
                })
                .filter(|c| !c.1.is_empty())
                .collect();
            cands.sort_by_key(|c| (c.2, c.1.len()));
            let choice = if missing_colored > 0 {
                cands.iter().find(|c| c.1.iter().any(|&x| x < 5 && need[x])).map(|c| c.0)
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
            // Lookahead: the greedy choice first, then the other sources; the first after
            // which a greedy finish completes the payment (on a copy) is taken.
            let mut finishes = |i: usize| {
                trace::COPY.bump();
                let mut h = g.clone();
                h.respond(p.id, legal[i].clone()).is_ok() && greedy_finishes(&mut h, known)
            };
            let choice = if lookahead && short && choice.is_none_or(|c| !finishes(c)) {
                // None finishes: the greedy choice anyway (a Phyrexian symbol is the player's to pay),
                // but not a source with a cost of its own: that cost couldn't be paid, it was rolled
                // back, and auto-pay tried it again for ever (Crypt of the Eternals, watch mode).
                let filter = |i: &usize| cands.iter().any(|c| c.0 == *i && c.1.len() == 6);
                cands.iter().map(|c| c.0).find(|&i| finishes(i)).or(choice.filter(|i| !filter(i)))
            } else {
                choice
            };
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
            // Several owed colors: the first after which a greedy finish completes the payment
            // (on a copy). The first owed color in the list could starve a later symbol that only
            // this source makes (found with a five-color spell: the auto-pay test ran for minutes).
            let i = if lookahead && owed.len() > 1 {
                owed.iter().copied().find(|&i| {
                    let mut h = g.clone();
                    h.respond(p.id, Response::Number(i as u32)).is_ok() && greedy_finishes(&mut h, known)
                })
            } else {
                None
            };
            let i = i.or(owed.first().copied()).unwrap_or(0);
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

/// Whether paying greedily (no lookahead) from here completes the payment.
fn greedy_finishes(h: &mut Game, known: &mut Produces) -> bool {
    for _ in 0..100 {
        if paid(h) {
            return true;
        }
        let Some(q) = h.pending() else { return false };
        let Some(j) = pay_pick_with(h, false, known) else { return false };
        let mut l = Vec::new();
        h.legal(&mut l);
        if h.respond(q.id, l[j].clone()).is_err() {
            return false;
        }
    }
    false
}
