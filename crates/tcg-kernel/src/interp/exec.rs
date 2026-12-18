//! Running a program (arch: engine.interp.statements): statements one at a time, the questions they ask (choices, payments,
//! new targets 115.7), and the answers; what an action did is captured for `as`/`if paid`.

use super::*;

impl Game {
    pub(crate) fn step_program(&mut self, mut f: Box<ProgFrame>) -> Next {
        // 115.7: the next slot of a new-targets choice.
        if matches!(f.wait, Some(Wait::NewTarget { .. }))
            && let Some(n) = self.ask_new_target(&mut f)
        {
            return n;
        }
        // Resume: bind what a child frame produced.
        if matches!(f.wait, Some(Wait::Child { .. }))
            && let Some(Wait::Child { bind, kind, log_from, of }) = f.wait.take()
        {
            let joined = f.joined.take();
            let v = self.capture(kind, log_from, &of, joined);
            // 400.7j: an effect finds what it moved to a public zone; checked mode flags a capture
            // in a hidden zone for judgement (step 6, invariant 4).
            if matches!(kind, Capture::Moved) && self.state.checked() {
                let source = self
                    .state
                    .object(f.ctx.this)
                    .map(|o| o.card)
                    .or_else(|| self.state.lki(f.ctx.this).map(|l| l.card));
                for o in v.objects() {
                    self.state.note_capture(o, source, &self.db);
                }
            }
            if let Some(slot) = f.env.get_mut(bind as usize) {
                *slot = v;
            }
            // 118.12: what the cost's parts bound (the object sacrificed, the card exiled).
            if matches!(kind, Capture::Paid) {
                for (slot, v) in core::mem::take(&mut self.last_bound) {
                    if let Some(x) = f.env.get_mut(usize::from(slot)) {
                        *x = v;
                    }
                }
            }
        }
        loop {
            let Some(top) = f.work.last_mut() else { return Next::Pop };
            match top {
                Work::Run { frames } => {
                    if frames.is_empty() {
                        f.work.pop();
                        continue;
                    }
                    let child = frames.remove(0);
                    return Next::Call(Frame::Program(f), Frame::Program(Box::new(child)));
                }
                Work::EndTogether { capture, from } => {
                    let (mut capture, from) = (*capture, from.take());
                    f.work.pop();
                    let mut events = f.together.pop().unwrap_or_default();
                    // Two parts that move the same object move it once (the first part's way).
                    let mut moved: Vec<ObjectId> = Vec::new();
                    events.retain(|(_, e)| match e {
                        Event::Move { object, .. } if moved.contains(object) => false,
                        Event::Move { object, .. } => {
                            moved.push(*object);
                            true
                        }
                        _ => true,
                    });
                    if events.is_empty() {
                        if let Some(b) = capture {
                            f.env[b as usize] = Value::Objects(Vec::new());
                        }
                        continue;
                    }
                    // Inside another `together` (several fights at once): part of its one event.
                    if capture.is_none()
                        && from.is_none()
                        && let Some(outer) = f.together.last_mut()
                    {
                        outer.extend(events);
                        continue;
                    }
                    // 121.2: cards are drawn one at a time, after the batch's other events: a
                    // replacement of the draws sees those done (a hand exiled in the same
                    // instruction is empty by then).
                    let is_draw = |e: &(Cause, Event)| matches!(e.1, Event::Draw { .. });
                    let (log_from, mut of) = from.unwrap_or((self.state.log().len(), Acted::default()));
                    of.add(&events.iter().map(|(_, e)| e.clone()).collect::<Vec<_>>());
                    if events.iter().any(is_draw) && !events.iter().all(is_draw) {
                        let draws = events.iter().filter(|e| is_draw(e)).cloned().collect();
                        events.retain(|e| !is_draw(e));
                        f.together.push(draws);
                        f.work.push(Work::EndTogether { capture: capture.take(), from: Some((log_from, of.clone())) });
                    }
                    if let Some(b) = capture {
                        f.wait = Some(Wait::Child { bind: b, kind: Capture::Moved, log_from, of });
                    }
                    let child = f.propose_mixed(events);
                    return Next::Call(Frame::Program(f), child);
                }
                Work::ForEach { at, items, next, .. } => {
                    if (*next as usize) >= items.len() {
                        f.work.pop();
                        continue;
                    }
                    let item = items[*next as usize].clone();
                    *next += 1;
                    let at = at.clone();
                    let p = prog_of(self, &f.prog);
                    let (i, _) = *at.last().expect("for-each path");
                    let parent = &at[..at.len() - 1];
                    let Stmt::ForEach { bind, .. } = unwrap_as(&block_at(p, parent)[i as usize]) else {
                        unreachable!()
                    };
                    f.env[bind.0 as usize] = item;
                    let mut body = at.clone();
                    body.last_mut().expect("path").1 = 0;
                    f.work.push(Work::Block { path: body, next: 0 });
                    continue;
                }
                Work::Block { path, next } => {
                    let p = prog_of(self, &f.prog);
                    let block = block_at(p, path);
                    if (*next as usize) >= block.len() {
                        f.work.pop();
                        continue;
                    }
                    let i = *next;
                    *next += 1;
                    let at: Path = path.iter().copied().chain([(i, 0)]).collect();
                    let s = block[i as usize].clone();
                    if let Some(n) = self.exec(&mut f, &s, at, None) {
                        return n;
                    }
                }
            }
        }
    }

    /// Execute one statement. `capture` is the binding of an enclosing `as`. Returns `Some` when
    /// the program suspends.
    pub(super) fn exec(&mut self, f: &mut Box<ProgFrame>, s: &Stmt, at: Path, capture: Option<u16>) -> Option<Next> {
        let (ctx, env) = (f.ctx, f.env.clone());
        match s {
            Stmt::Let { bind, expr } => {
                f.env[bind.0 as usize] = self.eval(ctx, &env, expr);
                None
            }
            Stmt::As { bind, stmt } => self.exec(f, stmt, at, Some(bind.0)),
            // 701.38a: a secret vote's votes, revealed together.
            Stmt::RevealVotes(into) => {
                let Value::Votes(v) = &f.env[into.0 as usize] else { return None };
                let events: Vec<Event> =
                    v.iter().map(|(voter, choice)| Event::Voted { voter: *voter, choice: choice.clone() }).collect();
                if events.is_empty() {
                    return None;
                }
                Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, events)))
            }
            // 701.38a: one vote, added to the vote's record (and made known, unless secret).
            Stmt::RecordVote { into, voter, choice, secret } => {
                let voter = self.eval(ctx, &env, voter).players().first().copied();
                let choice = match self.eval(ctx, &env, choice) {
                    Value::Objects(v) if v.len() == 1 => Value::Object(v[0]),
                    Value::Players(v) if v.len() == 1 => Value::Player(v[0]),
                    c @ (Value::Int(_) | Value::Object(_) | Value::Player(_)) => c,
                    _ => Value::None,
                };
                if let Some(voter) = voter
                    && choice != Value::None
                {
                    let slot = &mut f.env[into.0 as usize];
                    let mut votes = match core::mem::take(slot) {
                        Value::Votes(v) => v,
                        _ => Vec::new(),
                    };
                    votes.push((voter, choice.clone()));
                    *slot = Value::Votes(votes);
                    if !*secret {
                        let e = Event::Voted { voter, choice };
                        return Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, vec![e])));
                    }
                }
                None
            }
            Stmt::Choose { bind, from, by, count, ordered, onto, total, purpose, among, .. } => {
                let total = total.as_ref().map(|(k, e)| (*k, self.eval(ctx, &env, e).int()));
                let mut from = self.eval(ctx, &env, from).objects();
                // 201.2b: among objects "with different names", each has one.
                from.retain(|&o| self.among_alone(among, o));
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                let (n, can_stop) = match count {
                    Count::Exactly(e) => (self.eval(ctx, &env, e).int().max(0) as u32, false),
                    Count::UpTo(e) => (self.eval(ctx, &env, e).int().max(0) as u32, true),
                };
                let one = matches!(count, Count::Exactly(Expr::Int(1)));
                // 609.3: if fewer objects than required exist, all of them are chosen (unless their
                // order is being chosen, or they must be related: then as many as can be, 601.2c).
                if !can_stop && (from.len() as u32) <= n && !(*ordered && from.len() > 1) && among.is_empty() {
                    f.env[bind.0 as usize] = if one {
                        from.first().map_or(Value::None, |&o| Value::Object(o))
                    } else {
                        Value::Objects(from)
                    };
                    return None;
                }
                if n == 0 || from.is_empty() {
                    f.env[bind.0 as usize] = if one { Value::None } else { Value::Objects(Vec::new()) };
                    return None;
                }
                let order = ordered.then(|| onto.map(|p| p == tcg_ir::Place::Bottom));
                f.wait = Some(Wait::Choose {
                    bind: bind.0,
                    from,
                    chosen: Vec::new(),
                    remaining: n,
                    can_stop,
                    by,
                    one,
                    order,
                    total,
                    purpose: *purpose,
                    among: among.clone(),
                });
                Some(self.ask_wait(f))
            }
            Stmt::May { by, body } => {
                // 603.2h: an instance resolving after the "do this" was done does nothing
                // (Riveteers Ascendancy's ruling: several on the stack, one returns a creature).
                if matches!(body.first(), Some(Stmt::DidOnce))
                    && let Some((source, ability)) =
                        f.stack.and_then(|s| self.state.stack_data(s)).and_then(|d| d.ability)
                    && self.did_once_this_turn(source, ability)
                {
                    return None;
                }
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                f.wait = Some(Wait::May { at, capture });
                Some(Next::Ask(Frame::Program(f.clone()), by, DecisionKind::YesNo { reason: Reason::May }))
            }
            Stmt::If { cond, .. } => {
                let mut path = at;
                path.last_mut().expect("path").1 = if self.eval(ctx, &env, cond).truthy() { 0 } else { 1 };
                f.work.push(Work::Block { path, next: 0 });
                None
            }
            Stmt::ForEach { over, .. } => {
                let mut v = self.eval(ctx, &env, over);
                // 101.4: targeted players act and choose in turn order, whatever the order they were
                // targeted in (Priest of Forgotten Gods; found by a blind conversion).
                if let Value::Targets(ts) = &mut v
                    && ts.iter().all(|t| matches!(t, crate::protocol::TargetChoice::Player(_)))
                {
                    let order = self.state.turn_order_from(self.state.active());
                    ts.sort_by_key(|t| match t {
                        crate::protocol::TargetChoice::Player(p) => order.iter().position(|q| q == p),
                        _ => None,
                    });
                }
                let items: Vec<Value> = match v {
                    Value::Players(ps) => ps.into_iter().map(Value::Player).collect(),
                    Value::Objects(os) => os.into_iter().map(Value::Object).collect(),
                    Value::Targets(ts) => ts
                        .into_iter()
                        .map(|t| match t {
                            crate::protocol::TargetChoice::Object(o) => Value::Object(o),
                            crate::protocol::TargetChoice::Player(p) => Value::Player(p),
                        })
                        .collect(),
                    // A number of times (bounded like other magnitudes).
                    Value::Int(n) => (1..=n.clamp(0, self.state.limits().max_magnitude)).map(Value::Int).collect(),
                    _ => Vec::new(),
                };
                if let Some(b) = capture {
                    f.env[b as usize] = Value::Objects(Vec::new());
                }
                f.work.push(Work::ForEach { at, items, next: 0, acc: capture });
                None
            }
            // 603.2h: the resolving ability's "do this" is done this turn: a keyword action of its
            // source, named after the ability (read by `once_ok`).
            Stmt::DidOnce => {
                let (source, ability) = f.stack.and_then(|s| self.state.stack_data(s)).and_then(|d| d.ability)?;
                let e = Event::KeywordAction {
                    player: ctx.you,
                    action: crate::triggers::did_once(ability),
                    object: Some(source),
                    with: None,
                };
                if let Some(buf) = f.together.last_mut() {
                    buf.push((Cause::Effect, e));
                    return None;
                }
                Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, vec![e])))
            }
            Stmt::Yield(e) => {
                let add = self.eval(ctx, &env, e);
                let acc = f.work.iter().rev().find_map(|w| match w {
                    Work::ForEach { acc: Some(a), .. } => Some(*a),
                    _ => None,
                });
                if let Some(a) = acc {
                    // Players (`each-may`: those who chose to), or objects.
                    f.env[a as usize] = if let Value::Player(_) | Value::Players(_) = add {
                        let mut all = f.env[a as usize].players();
                        all.extend(add.players());
                        Value::Players(all)
                    } else {
                        let mut all = f.env[a as usize].objects();
                        all.extend(add.objects());
                        Value::Objects(all)
                    };
                }
                None
            }
            Stmt::Together(_) => {
                f.work.push(Work::EndTogether { capture, from: None });
                f.together.push(Vec::new());
                f.work.push(Work::Block { path: at, next: 0 });
                None
            }
            Stmt::Pay { by, optional, cost, .. } => {
                // Not paid, its parts bind nothing (also when the statement runs again in a loop).
                for b in tcg_ir::binds_of(&cost.parts) {
                    if let Some(slot) = f.env.get_mut(usize::from(b.0)) {
                        *slot = Value::None;
                    }
                }
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                // 118.3: a player can't pay a cost without the resources; an optional payment
                // they can't afford isn't offered (as if declined).
                // (118.12: a cost paid as this resolves, not a spell's or ability's. "Remove two oil
                // counters from this creature" is of this object, as `part_payable` reads it.)
                if *optional
                    && self.afford_env(by, ctx, &env, cost, Some(ctx.this), false) == crate::cast::Afford::Unpayable
                {
                    if let Some(b) = capture {
                        f.env[b as usize] = Value::Bool(false);
                    }
                    return None;
                }
                if *optional {
                    f.wait = Some(Wait::PayAsk { at, capture });
                    return Some(Next::Ask(Frame::Program(f.clone()), by, DecisionKind::YesNo { reason: Reason::May }));
                }
                Some(self.start_pay(f, at, capture, by))
            }
            // 611.2c: the affected sets are fixed now.
            Stmt::Effect { duration, rules } => {
                // 611.2b, S4: a one-way duration that doesn't hold now means the effect does
                // nothing; so does one that failed while the spell or ability was on the stack and
                // held again before it began to resolve. One that began again during the
                // resolution (Aquitect's Will's flood counter) applies.
                if let tcg_ir::Duration::While(c) = duration
                    && (f.while_regained || !self.eval(ctx, &env, c).truthy())
                {
                    return None;
                }
                let sets: Vec<Vec<ObjectId>> = rules
                    .iter()
                    .map(|r| match r {
                        // 702.26e: a phased-out permanent isn't included.
                        tcg_ir::Rule::Affect { set, .. } => {
                            let mut s = self.eval(ctx, &env, set).objects();
                            s.retain(|&o| !self.state.phased_out(o));
                            s
                        }
                        _ => Vec::new(),
                    })
                    .collect();
                let e = self.effect_event(f, duration, rules, sets, f.entering);
                if let Some(buf) = f.together.last_mut() {
                    buf.push((Cause::Effect, e));
                    return None;
                }
                Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, vec![e])))
            }
            Stmt::ChooseValue { bind, domain, by, of } => {
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                // 201.4: the names of real cards (not token definitions), of the given types: a face's own
                // types for its name (201.4b, d, f).
                let cards: Vec<CardId> = if *domain == tcg_ir::ValueDomain::CardName {
                    self.db.nameable().filter(|&c| of.as_ref().is_none_or(|p| def_matches(self.db.def(c), p))).collect()
                } else {
                    Vec::new()
                };
                f.wait = Some(Wait::Value { bind: bind.0, domain: *domain, by, cards });
                Some(self.ask_wait(f))
            }
            Stmt::ChoosePlayer { bind, from, by } => {
                let among = self.eval(ctx, &env, from).players();
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                match among.as_slice() {
                    [] => {
                        f.env[bind.0 as usize] = Value::None;
                        None
                    }
                    [one] => {
                        f.env[bind.0 as usize] = Value::Player(*one);
                        None
                    }
                    _ => {
                        f.wait = Some(Wait::Player { bind: bind.0 });
                        Some(Next::Ask(
                            Frame::Program(f.clone()),
                            by,
                            DecisionKind::ChoosePlayer { reason: Reason::Effect, among },
                        ))
                    }
                }
            }
            // 603.7a: the delayed trigger keeps this program's bindings.
            Stmt::Delayed { pattern, once, this_turn, next_turn, program } => {
                let e = Event::CreateDelayed {
                    source: ctx.this,
                    controller: ctx.you,
                    pattern: pattern.clone(),
                    once: *once,
                    this_turn: *this_turn,
                    only_turn: next_turn.then(|| self.state.turn_number() + 1),
                    program: program.clone(),
                    env: env.clone(),
                    id: None,
                    from: match &f.prog {
                        Prog::Ability(k) => Some(k.ability),
                        Prog::Rule(_) => None,
                    },
                };
                Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, vec![e])))
            }
            // 603.12: it triggers now (603.7 rules otherwise: its controller is the resolving
            // ability's, and it goes on the stack the next time a player would receive priority).
            Stmt::Reflexive { program } => {
                let card = self
                    .state
                    .object(ctx.this)
                    .map(|o| o.card)
                    .or_else(|| self.state.lki(ctx.this).map(|l| l.card))
                    .unwrap_or(crate::db::CardId(0));
                let e = Event::AbilityTriggered {
                    created: 0,
                    source: ctx.this,
                    card,
                    ability: u16::MAX,
                    controller: ctx.you,
                    env: env.clone(),
                    program: Some(program.clone()),
                    origin: match &f.prog {
                        Prog::Ability(k) => Some(crate::protocol::TriggerOrigin::Ability(k.ability)),
                        Prog::Rule(_) => None,
                    },
                    instance: u32::MAX,
                    among: Vec::new(),
                };
                Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, vec![e])))
            }
            // 702.85b: what the cascading player may do with the exiled cards "as you cascade",
            // each such effect of theirs in turn (in timestamp order, 613.7).
            Stmt::CascadeActions { player, exiled } => {
                let &player = self.eval(ctx, &env, player).players().first()?;
                let exiled = self.eval(ctx, &env, exiled).objects();
                let rules = self.with_projection(|p| p.as_you_cascade.clone());
                let frames: Vec<ProgFrame> = rules
                    .into_iter()
                    .filter(|(_, _, c, _)| c.you == player)
                    .map(|(program, bind, c, mut e)| {
                        e.resize(program.binds.len().max(e.len()).max(usize::from(bind.0) + 1), Value::None);
                        e[usize::from(bind.0)] = Value::Objects(exiled.clone());
                        ProgFrame::rule(Prog::Rule(program), c, e)
                    })
                    .collect();
                if !frames.is_empty() {
                    f.work.push(Work::Run { frames });
                }
                None
            }
            Stmt::ChooseRandom { bind, from, count } => {
                let among = self.eval(ctx, &env, from).objects();
                let count = self.eval(ctx, &env, count).int().max(0) as u32;
                f.wait = Some(Wait::Child {
                    bind: bind.0,
                    kind: Capture::RandomObjects,
                    log_from: self.state.log().len(),
                    of: Acted::default(),
                });
                let child = f.propose(Cause::Effect, vec![Event::RandomObjects { among, count, chosen: Vec::new() }]);
                Some(Next::Call(Frame::Program(f.clone()), child))
            }
            // 705
            Stmt::ChooseRandomPlayer { bind, from } => {
                let among = self.eval(ctx, &env, from).players();
                f.wait = Some(Wait::Child {
                    bind: bind.0,
                    kind: Capture::RandomPlayer,
                    log_from: self.state.log().len(),
                    of: Acted::default(),
                });
                let child = f.propose(Cause::Effect, vec![Event::RandomPlayer { among, chosen: None }]);
                Some(Next::Call(Frame::Program(f.clone()), child))
            }
            Stmt::ChooseNumber { bind, by, max, counters, options } => {
                let by = self.eval(ctx, &env, by).players().first().copied().unwrap_or(ctx.you);
                let max = self.eval(ctx, &env, max).int().max(0) as u32;
                // A choice with one option isn't asked.
                if max == 0 {
                    f.env[bind.0 as usize] = Value::Int(0);
                    return None;
                }
                f.wait = Some(Wait::Number { bind: bind.0 });
                let named = (!options.is_empty()).then(|| Reason::Options { labels: options.clone() });
                let reason = named
                    .or_else(|| {
                        counters.as_ref().and_then(|c| {
                            let object = self.eval(ctx, &env, &c.0).objects().first().copied()?;
                            let i = usize::try_from(self.eval(ctx, &env, &c.1).int()).ok()?;
                            let kind = self.counter_kinds_on(object).into_iter().nth(i)?;
                            Some(Reason::CounterAmount { object, kind })
                        })
                    })
                    .unwrap_or(Reason::Effect);
                Some(Next::Ask(Frame::Program(f.clone()), by, DecisionKind::ChooseNumber { reason, min: 0, max }))
            }
            Stmt::ChooseNewTargets { spell, by } => {
                let spell = self.eval(ctx, &env, spell).objects().first().copied()?;
                // 115.7d: the player the effect names, "you" unless it says another (demonstrate's
                // opponent's copy); never the spell's controller as such (Deflecting Swat on an
                // opponent's spell: its caster chose, 2026-11-29).
                let by =
                    by.as_ref().and_then(|p| self.eval(ctx, &env, p).players().first().copied()).unwrap_or(ctx.you);
                f.wait = Some(Wait::NewTarget { spell, slot: 0, by });
                self.ask_new_target(f)
            }
            Stmt::Remember(v) => {
                let mut value = self.eval(ctx, &env, v);
                // Objects add to those remembered already (702.82a: each instance of devour).
                if matches!(value, Value::Object(_) | Value::Objects(_)) {
                    let mut all = self.state.memory(ctx.this).map(Value::objects).unwrap_or_default();
                    all.extend(value.objects());
                    value = Value::Objects(all);
                }
                let e = Event::Remember { object: ctx.this, value };
                Some(Next::Call(Frame::Program(f.clone()), f.propose(Cause::Effect, vec![e])))
            }
            Stmt::Verb(v) => self.verb(f, v, capture),
        }
    }

    /// 508.4: ask `by` what the next creature put onto the battlefield attacking attacks; the
    /// statement runs again (its block's cursor steps back) once all `remaining` are chosen.
    pub(super) fn ask_attacked(
        &self,
        f: &mut Box<ProgFrame>,
        by: PlayerId,
        among: Vec<crate::protocol::TargetChoice>,
        remaining: u32,
    ) -> Next {
        if let Some(Work::Block { next, .. }) = f.work.last_mut() {
            *next -= 1;
        }
        f.wait = Some(Wait::Attacking);
        Next::Ask(Frame::Program(f.clone()), by, DecisionKind::Attacking { among, remaining })
    }

    /// 508.4: what each of `n` creatures put onto the battlefield attacking under this player's
    /// control attacks: during combat, a defending player or a planeswalker one controls, chosen by
    /// their controller (asked when there's more than one; `Err` is that question). 506.3b: none
    /// when they aren't the attacking player.
    #[allow(clippy::type_complexity)]
    pub(super) fn token_attacks(
        &self,
        f: &mut Box<ProgFrame>,
        under: Option<PlayerId>,
        attacking: bool,
        n: u32,
        fixed: Option<&Value>,
    ) -> Result<Vec<(PlayerId, Option<ObjectId>)>, alloc::boxed::Box<Next>> {
        let mut attacks = Vec::new();
        let under = under.filter(|p| *p == self.state.active());
        // `:attacks X`: each attacks that player or planeswalker (none when X is neither).
        if let Some(v) = fixed {
            if attacking && n > 0 && under.is_some() && self.state.in_combat_phase() {
                let t = match v {
                    // 508.4a: a player who has left the game isn't attacked, nor what is no longer a
                    // planeswalker a defending player controls.
                    Value::Player(p) => self.state.player(*p).lost.is_none().then_some((*p, None)),
                    Value::Object(w) => self
                        .attackable()
                        .contains(&crate::protocol::TargetChoice::Object(*w))
                        .then(|| (self.controller(*w), Some(*w))),
                    _ => None,
                };
                if let Some(t) = t {
                    attacks = alloc::vec![t; n as usize];
                }
            }
            return Ok(attacks);
        }
        if let Some(by) = under
            && attacking
            && self.state.in_combat_phase()
            && n > 0
        {
            let among = self.attackable();
            if among.len() > 1 && f.attacked.len() < n as usize {
                return Err(alloc::boxed::Box::new(self.ask_attacked(f, by, among, n - f.attacked.len() as u32)));
            }
            let chosen = core::mem::take(&mut f.attacked);
            for i in 0..n as usize {
                match chosen.get(i).or(among.first()).copied() {
                    Some(crate::protocol::TargetChoice::Player(p)) => attacks.push((p, None)),
                    Some(crate::protocol::TargetChoice::Object(w)) => attacks.push((self.controller(w), Some(w))),
                    None => {}
                }
            }
        }
        Ok(attacks)
    }

    /// 401.4: the cards put on the top or bottom of a library together, in the order they are put
    /// there (each after the previous one: the last ends outermost). The owner of two or more of them
    /// arranges them, one card at a time, owners in APNAP order (101.4); `Err` is the next question,
    /// after which the statement runs again (its block's cursor steps back).
    pub(super) fn library_order(
        &self,
        f: &mut Box<ProgFrame>,
        objs: Vec<ObjectId>,
        bottom: bool,
    ) -> Result<Vec<ObjectId>, alloc::boxed::Box<Next>> {
        let owner = |o: &ObjectId| self.state.object(*o).map(|x| x.owner);
        for p in self.state.turn_order_from(self.state.active()) {
            let left: Vec<ObjectId> =
                objs.iter().copied().filter(|o| owner(o) == Some(p) && !f.ordered.contains(o)).collect();
            // The last card of a library's group goes where the others leave it.
            if left.len() >= 2 {
                if let Some(Work::Block { next, .. }) = f.work.last_mut() {
                    *next -= 1;
                }
                f.wait = Some(Wait::Ordering);
                let remaining = left.len() as u32;
                let kind = DecisionKind::ChooseObject {
                    reason: Reason::Order { bottom: Some(bottom) },
                    from: left,
                    remaining,
                    can_stop: false,
                };
                return Err(alloc::boxed::Box::new(Next::Ask(Frame::Program(f.clone()), p, kind)));
            }
        }
        let mut out: Vec<ObjectId> = core::mem::take(&mut f.ordered);
        out.retain(|o| objs.contains(o));
        let rest: Vec<ObjectId> = objs.into_iter().filter(|o| !out.contains(o)).collect();
        out.extend(rest);
        Ok(out)
    }

    pub(super) fn ask_wait(&self, f: &mut Box<ProgFrame>) -> Next {
        match f.wait.clone() {
            Some(Wait::Choose { from, chosen, remaining, can_stop, by, order, total, purpose, among, .. }) => {
                let mut left = self.choosable(f, &from, &chosen, &among);
                // Related objects (601.2c): once none can be added, the choice is done.
                let mut can_stop = can_stop || (left.is_empty() && !among.is_empty());
                // "With total … N or less": only what can still keep the total within N (counting
                // the negative powers still to choose, 107.1b); done only while it is.
                if let Some((kind, cap)) = total {
                    let v = |o: &ObjectId| self.total_value(kind, *o);
                    let sum: i64 = chosen.iter().map(v).sum();
                    let negative: i64 = left.iter().map(v).filter(|n| *n < 0).sum();
                    left.retain(|o| sum + v(o) + (negative - v(o).min(0)) <= cap);
                    can_stop &= sum <= cap;
                }
                let reason = match (order, purpose) {
                    (Some(bottom), _) => Reason::Order { bottom },
                    (None, Some(p)) => Reason::For(p),
                    (None, None) => Reason::Effect,
                };
                let kind = DecisionKind::ChooseObject { reason, from: left, remaining, can_stop };
                Next::Ask(Frame::Program(f.clone()), by, kind)
            }
            Some(Wait::Value { domain, by, cards, .. }) => {
                let (reason, max) = match domain {
                    tcg_ir::ValueDomain::Color => (Reason::ChooseColor, 4),
                    tcg_ir::ValueDomain::CardName => {
                        let max = (cards.len() as u32).saturating_sub(1);
                        (Reason::CardName { cards }, max)
                    }
                    tcg_ir::ValueDomain::CreatureType => {
                        (Reason::CreatureType, (self.db.creature_types().len() as u32).saturating_sub(1))
                    }
                    tcg_ir::ValueDomain::PermanentType => (Reason::PermanentType, 5),
                };
                Next::Ask(Frame::Program(f.clone()), by, DecisionKind::ChooseNumber { reason, min: 0, max })
            }
            Some(Wait::Color { who, colors, .. }) => {
                let max = colors.len() as u32 - 1;
                Next::Ask(
                    Frame::Program(f.clone()),
                    who,
                    DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, min: 0, max },
                )
            }
            _ => unreachable!("ask without a waiting choice"),
        }
    }

    /// 118.12, 605.3a: a payment during resolution, inside its own journal scope.
    pub(super) fn start_pay(&mut self, f: &mut Box<ProgFrame>, at: Path, capture: Option<u16>, by: PlayerId) -> Next {
        let p = prog_of(self, &f.prog);
        let Stmt::Pay { cost, .. } = unwrap_as(&block_at(p, &at[..at.len() - 1])[at.last().expect("path").0 as usize])
        else {
            unreachable!("pay statement")
        };
        let mut cost = cost.clone();
        // Generic mana chosen during resolution ({X}) and a mana cost given by an expression (a
        // keyword's cost parameter, 702.21a ward {N}): fixed now, from this program's bindings
        // (the payment has none of its own).
        let env = f.env.clone();
        self.fix_computed_mana(f.ctx, &env, &mut cost);
        // A whole cost given by an expression (a keyword's cost parameter, 702.21a ward—[cost]):
        // its parts, written from the payer's point of view (`you` is the player paying).
        let mut ctx = f.ctx;
        if let [tcg_ir::CostPart::Given(e)] = cost.parts.as_slice() {
            cost = match self.eval(f.ctx, &env, e) {
                // (Its bindings are its own definition's, not this program's.)
                Value::Cost(c) => tcg_ir::Cost { mana: c.mana, parts: tcg_ir::unbound(&c.parts) },
                _ => tcg_ir::Cost::default(),
            };
            ctx.you = by;
        }
        let bind = capture.unwrap_or(u16::MAX);
        f.wait =
            Some(Wait::Child { bind, kind: Capture::Paid, log_from: self.state.log().len(), of: Acted::default() });
        self.state.open_scope();
        let mut pay = crate::cast::PayFrame::new(by, None, ctx, &cost, true, true);
        // The parts computed from this program's bindings (`(pay-life n)`) read them: the payment
        // had none, and paid 0 (Minion of the Wastes; found by XMage).
        pay.env = env;
        pay.wild = self.wild_mana(by, None);
        Next::Call(Frame::Program(f.clone()), Frame::Pay(Box::new(pay)))
    }

    pub(super) fn capture(
        &mut self,
        kind: Capture,
        log_from: usize,
        of: &Acted,
        joined: Option<crate::ids::EventId>,
    ) -> Value {
        match kind {
            Capture::Link(_) | Capture::LinkedOnly(_) => {
                let (source, auto) = match kind {
                    Capture::Link(s) => (s, true),
                    Capture::LinkedOnly(s) => (s, false),
                    _ => unreachable!(),
                };
                let moved = self.capture(Capture::Moved, log_from, of, joined);
                let links: Vec<_> = moved
                    .objects()
                    .into_iter()
                    .filter(|o| self.state.object(*o).is_some_and(|x| x.zone == Zone::Exile))
                    .map(|object| (Cause::Procedure, Event::Link { source, object, auto }, None))
                    .collect();
                if !links.is_empty() {
                    self.apply_events(links);
                }
                moved
            }
            Capture::Paid => Value::Bool(self.last_pay.take().unwrap_or(false)),
            Capture::Cast => Value::Objects(
                self.state.log()[log_from..]
                    .iter()
                    .find_map(|e| match e.env.event {
                        Event::Cast { spell } => Some(spell),
                        _ => None,
                    })
                    .into_iter()
                    .collect(),
            ),
            // Each object once, as it is now: a token by its move onto the battlefield (111.1).
            Capture::Moved => {
                let mut out = Vec::new();
                let mut made: Vec<ObjectId> = Vec::new();
                for e in self.state.log()[log_from..].iter().filter(|e| joined.is_none_or(|l| e.env.lineage == l)) {
                    match &e.env.event {
                        Event::Move { object, new: Some(n), .. }
                            if of.objects.contains(object) || made.contains(object) =>
                        {
                            out.push(*n);
                        }
                        Event::PutCounters { object, .. }
                            if of.countered.contains(object)
                                && !of.objects.contains(object)
                                && !out.contains(object) =>
                        {
                            out.push(*object);
                        }
                        Event::CreateTokens { created, .. } if of.tokens => made.extend(created),
                        Event::Draw { card: Some(c), .. } if of.draws => out.push(*c),
                        Event::Tap { object } | Event::Untap { object }
                            if of.turned.contains(object) && self.state.object(*object).is_some() =>
                        {
                            out.push(*object);
                        }
                        _ => {}
                    }
                }
                Value::Objects(out)
            }
            Capture::RandomObjects => self.state.log()[log_from..]
                .iter()
                .find_map(|e| match &e.env.event {
                    Event::RandomObjects { chosen, .. } => Some(Value::Objects(chosen.clone())),
                    _ => None,
                })
                .unwrap_or(Value::Objects(Vec::new())),
            Capture::RandomPlayer => self.state.log()[log_from..]
                .iter()
                .find_map(|e| match e.env.event {
                    Event::RandomPlayer { chosen: Some(p), .. } => Some(Value::Player(p)),
                    _ => None,
                })
                .unwrap_or_default(),
            Capture::Roll => Value::Int(i64::from(
                self.state.log()[log_from..]
                    .iter()
                    .find_map(|e| match e.env.event {
                        Event::DieRoll { result: Some(r), .. } => Some(r),
                        _ => None,
                    })
                    .unwrap_or(0),
            )),
            Capture::Phase => Value::Int(
                self.state.log()[log_from..]
                    .iter()
                    .find_map(|e| match &e.env.event {
                        Event::AddPhases { phases, first: Some(first) } => {
                            let i = phases.iter().position(|p| *p == tcg_ir::PhaseName::Combat)?;
                            Some(i64::from(*first) + i as i64)
                        }
                        _ => None,
                    })
                    .unwrap_or(0),
            ),
            Capture::Flip => Value::Bool(
                self.state.log()[log_from..]
                    .iter()
                    .any(|e| matches!(e.env.event, Event::CoinFlip { won: Some(true), .. })),
            ),
            Capture::Copied => self.state.log()[log_from..]
                .iter()
                .find_map(|e| match e.env.event {
                    Event::CopySpell { object: Some(o), .. } | Event::CopyCard { copy: Some(o), .. } => {
                        Some(Value::Object(o))
                    }
                    _ => None,
                })
                .unwrap_or_default(),
            // Not damage's results (120.3: the life lost, gained by lifelink).
            Capture::Damage | Capture::Life => Value::Int(
                self.state.log()[log_from..]
                    .iter()
                    .map(|e| match e.env.event {
                        Event::Damage { amount, .. } if matches!(kind, Capture::Damage) => i64::from(amount),
                        Event::LifeGain { amount, .. } | Event::LifeLoss { amount, .. }
                            if matches!(kind, Capture::Life) =>
                        {
                            i64::from(amount)
                        }
                        _ => 0,
                    })
                    .sum(),
            ),
        }
    }

    /// The objects of a choice still to be chosen: not chosen yet, and related as the choice says to
    /// each one chosen (601.2c).
    fn choosable(
        &self,
        f: &ProgFrame,
        from: &[ObjectId],
        chosen: &[ObjectId],
        among: &[tcg_ir::Among],
    ) -> Vec<ObjectId> {
        from.iter()
            .copied()
            .filter(|o| !chosen.contains(o))
            .filter(|&o| chosen.iter().all(|&c| self.among_ok(f.ctx, &f.env, among, o, c)))
            .collect()
    }

    /// 601.2c, 201.2b: whether two objects of one choice or target slot have every relation it
    /// asks for, each read as it is or, if it has left its zone, as it last existed (608.2h; the
    /// note on 601.2c cites the rulings). A pair one of which can't be read is not judged.
    pub(crate) fn among_ok(&self, ctx: Ctx, env: &[Value], among: &[tcg_ir::Among], a: ObjectId, b: ObjectId) -> bool {
        among.iter().all(|r| match r {
            tcg_ir::Among::Distinct(e) | tcg_ir::Among::Same(e) => {
                let key = |o: ObjectId| self.eval(Ctx { it: Some(o), ..ctx }, env, e);
                let (x, y) = (key(a), key(b));
                x == Value::None || y == Value::None || (x == y) == matches!(r, tcg_ir::Among::Same(_))
            }
            // 201.2b: "different names": no name in common (201.2a).
            tcg_ir::Among::DifferentNames => match (self.name_or_last(a), self.name_or_last(b)) {
                (Some(x), Some(y)) => {
                    !super::expressions::names_of(&x).any(|n| super::expressions::names_of(&y).any(|m| m == n))
                }
                _ => true,
            },
        })
    }

    /// 201.2b: among objects "with different names", each has at least one name.
    pub(crate) fn among_alone(&self, among: &[tcg_ir::Among], o: ObjectId) -> bool {
        !among.contains(&tcg_ir::Among::DifferentNames)
            || self.name_or_last(o).is_some_and(|n| super::expressions::names_of(&n).next().is_some())
    }

    /// An object's name, or its last known one (608.2h).
    fn name_or_last(&self, o: ObjectId) -> Option<alloc::string::String> {
        self.chars(o).map(|c| c.name.clone()).or_else(|| self.state.lki(o).map(|l| l.chars.name.clone()))
    }

    /// What an object adds to a total of chosen objects: its mana value or its power (107.1b: a
    /// negative power as it is; none counts 0).
    pub(crate) fn total_value(&self, kind: tcg_ir::TotalOf, o: ObjectId) -> i64 {
        let c = self.chars(o);
        match kind {
            tcg_ir::TotalOf::ManaValue => c.map_or(0, |c| i64::from(c.mana_value)),
            tcg_ir::TotalOf::Power => c.and_then(|c| c.power).map_or(0, i64::from),
        }
    }

    /// A response to a decision a program asked.
    pub(crate) fn handle_program(&mut self, mut f: Box<ProgFrame>, r: Response) -> Next {
        match (f.wait.take(), r) {
            (
                Some(Wait::Choose {
                    bind,
                    from,
                    mut chosen,
                    remaining,
                    can_stop,
                    by,
                    one,
                    order,
                    total,
                    purpose,
                    among,
                }),
                Response::Object(o),
            ) => {
                chosen.push(o);
                let left = self.choosable(&f, &from, &chosen, &among).len();
                if remaining > 1 && left > 0 {
                    f.wait = Some(Wait::Choose {
                        bind,
                        from,
                        chosen,
                        remaining: remaining - 1,
                        can_stop,
                        by,
                        one,
                        order,
                        total,
                        purpose,
                        among,
                    });
                    return self.ask_wait(&mut f);
                }
                f.env[bind as usize] = if one { Value::Object(o) } else { Value::Objects(chosen) };
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::Choose { bind, chosen, one, .. }), Response::Done) => {
                f.env[bind as usize] = if one {
                    chosen.first().map_or(Value::None, |&o| Value::Object(o))
                } else {
                    Value::Objects(chosen)
                };
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::May { at, capture }), Response::Bool(yes)) => {
                if let Some(b) = capture {
                    f.env[b as usize] = Value::Bool(yes);
                }
                if yes {
                    f.work.push(Work::Block { path: at, next: 0 });
                }
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::PayAsk { at, capture }), Response::Bool(yes)) => {
                if !yes {
                    if let Some(b) = capture {
                        f.env[b as usize] = Value::Bool(false);
                    }
                    return Next::Keep(Frame::Program(f));
                }
                let ctx = f.ctx;
                let p = prog_of(self, &f.prog);
                let parent = &at[..at.len() - 1];
                let Stmt::Pay { by, .. } = unwrap_as(&block_at(p, parent)[at.last().expect("path").0 as usize]) else {
                    unreachable!()
                };
                let by = by.clone();
                let env = f.env.clone();
                let by = self.eval(ctx, &env, &by).players().first().copied().unwrap_or(ctx.you);
                self.start_pay(&mut f, at, capture, by)
            }
            (Some(Wait::Attacking), Response::Target(t)) => {
                f.attacked.push(t);
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::Ordering), Response::Object(o)) => {
                f.ordered.push(o);
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::Player { bind }), Response::Player(p)) => {
                f.env[bind as usize] = Value::Player(p);
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::NewTarget { spell, slot, by }), Response::Target(t)) => {
                f.wait = Some(Wait::NewTarget { spell, slot: slot + 1, by });
                let current =
                    self.state.stack_data(spell).and_then(|d| d.targets.get(slot as usize).copied().flatten());
                if current == Some(t) {
                    return Next::Keep(Frame::Program(f));
                }
                let bind = self.spell_targets(spell).get(slot as usize).map_or(slot, |x| x.bind.0);
                let v = match t {
                    crate::protocol::TargetChoice::Object(o) => Value::Object(o),
                    crate::protocol::TargetChoice::Player(p) => Value::Player(p),
                };
                let events = vec![
                    Event::BecameTarget { object: spell, slot, target: t },
                    Event::Bound { object: spell, slot: bind, value: v },
                ];
                let child = f.propose(Cause::Effect, events);
                Next::Call(Frame::Program(f), child)
            }
            (Some(Wait::Retarget { spell, to, slots }), Response::Number(i)) => {
                let events = self.retarget_events(spell, to, &slots[i as usize..=i as usize]);
                if let Some(buf) = f.together.last_mut() {
                    buf.extend(events.into_iter().map(|e| (Cause::Effect, e)));
                    return Next::Keep(Frame::Program(f));
                }
                let child = f.propose(Cause::Effect, events);
                Next::Call(Frame::Program(f), child)
            }
            (Some(Wait::PlayFace { card, lands, casts, capture }), Response::Number(i)) => {
                let i = i as usize;
                let Some(&land) = lands.get(i) else {
                    return self.cast_free(&mut f, card, vec![casts[i - lands.len()]], capture);
                };
                let events = vec![self.play_land(f.ctx.you, card, land)];
                if let Some(b) = capture {
                    let of = Acted::of(&events);
                    f.wait = Some(Wait::Child { bind: b, kind: Capture::Moved, log_from: self.state.log().len(), of });
                }
                let child = f.propose(Cause::PlayLand, events);
                Next::Call(Frame::Program(f), child)
            }
            (Some(Wait::Number { bind }), Response::Number(n)) => {
                f.env[bind as usize] = Value::Int(i64::from(n));
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::Value { bind, domain, cards, .. }), Response::Number(n)) => {
                // A card name is stored as its card id.
                let v =
                    if domain == tcg_ir::ValueDomain::CardName { cards.get(n as usize).map_or(0, |c| c.0) } else { n };
                f.env[bind as usize] = Value::Int(i64::from(v));
                Next::Keep(Frame::Program(f))
            }
            (Some(Wait::Color { who, colors, amount, only, until }), Response::Number(i)) => {
                let color = colors[i as usize];
                let source = self.mana_source(f.ctx.this);
                let e = Event::AddMana { player: who, color, amount, source, only, until };
                let cause = f.mana_cause.unwrap_or(Cause::Effect);
                if let Some(buf) = f.together.last_mut() {
                    buf.push((cause, e));
                    return Next::Keep(Frame::Program(f));
                }
                let child = f.propose(cause, vec![e]);
                Next::Call(Frame::Program(f), child)
            }
            (w, r) => unreachable!("program response {r:?} while waiting for {w:?}"),
        }
    }

    /// 115.7: these target slots of the spell become that object: the target, and the binding the
    /// spell reads it from (as 707.10c).
    pub(super) fn retarget_events(&self, spell: ObjectId, to: ObjectId, slots: &[u16]) -> Vec<Event> {
        let binds = self.spell_targets(spell);
        let mut e = Vec::new();
        for &slot in slots {
            let bind = binds.get(slot as usize).map_or(slot, |x| x.bind.0);
            e.push(Event::BecameTarget { object: spell, slot, target: crate::protocol::TargetChoice::Object(to) });
            e.push(Event::Bound { object: spell, slot: bind, value: Value::Object(to) });
        }
        e
    }

    /// The target slots of a spell on the stack (its program's header), or of one that has left it, as
    /// it last existed there (608.2h).
    pub(crate) fn spell_targets(&self, spell: ObjectId) -> Vec<tcg_ir::Target> {
        let last = || self.state.lki(spell)?.spell.as_ref().map(|s| (&s.0, Some(&s.1)));
        let here = self.state.object(spell).map(|o| (o, self.state.stack_data(spell)));
        let Some((o, data)) = here.or_else(last) else { return Vec::new() };
        // The program it resolves with, as resolution finds it: a delayed trigger's own, an
        // ability's (found in census c3: Spellskite redirecting an ability read the spell ability
        // of its source's card), or the face the spell was cast as (716.3b, 709.3b).
        let delayed = data.and_then(|d| d.program.clone());
        let header = if let Some(p) = &delayed {
            &p.header
        } else if let Some((_, i)) = data.and_then(|d| d.ability) {
            &crate::interp::program_of(self, ProgKey { card: o.card, ability: i }).header
        } else if let Some((_, p)) = self.spell_program_of(o, data) {
            &p.header
        } else {
            // 303.4a: an Aura spell has the target of its enchant ability (a bestowed one too).
            return self.aura_targets(self.face_of(o, data));
        };
        // 700.2: the chosen mode's targets only, indexed as when it was cast.
        let mode =
            header.mode.and_then(|b| data.and_then(|d| d.env.get(b.0 as usize).cloned())).map(|v| v.int() as u32);
        header.targets.iter().filter(|t| crate::cast::mode_applies(t.mode, mode, header.modes_any)).cloned().collect()
    }

    /// 115.7: ask for the next slot's new target, or go on when all slots are done.
    pub(super) fn ask_new_target(&self, f: &mut Box<ProgFrame>) -> Option<Next> {
        let Some(Wait::NewTarget { spell, slot, by }) = f.wait.clone() else { return None };
        let slots = self.spell_targets(spell);
        let Some(t) = slots.get(slot as usize) else {
            f.wait = None;
            return None;
        };
        let Some(o) = self.state.object(spell).filter(|o| o.zone == Zone::Stack) else {
            f.wait = None;
            return None;
        };
        let data = self.state.stack_data(spell).cloned().unwrap_or_default();
        // An ability's `this` is its source (as when it resolves).
        let sctx = Ctx { this: data.ability.map_or(spell, |(s, _)| s), you: o.controller, it: None };
        let mut among = target_candidates(self, sctx, &data.env, &t.from);
        // 707.10c, 115.3: "another target" isn't what the earlier slots it names have now.
        let mut taken = Vec::new();
        for b in &t.other_than {
            if let Some(i) = slots.iter().position(|s| s.bind == *b) {
                taken.extend(data.targets.get(i).copied().flatten());
            }
        }
        // 115.7d: nor what would leave a later slot that must be another with no target it could have.
        for (i, s) in slots.iter().enumerate().skip(slot as usize + 1) {
            if s.other_than.contains(&t.bind)
                && let Some(later) = data.targets.get(i).copied().flatten()
                && target_candidates(self, sctx, &data.env, &s.from).iter().all(|x| *x == later)
            {
                taken.push(later);
            }
        }
        among.retain(|x| !taken.contains(x));
        // (It may stay as it is, even illegal, unless a changed target makes it so, 115.7d.)
        if let Some(cur) = data.targets.get(slot as usize).copied().flatten()
            && !among.contains(&cur)
            && !taken.contains(&cur)
        {
            among.push(cur);
        }
        if among.is_empty() {
            f.wait = None;
            return None;
        }
        Some(Next::Ask(Frame::Program(f.clone()), by, DecisionKind::ChooseTarget { slot, among, can_stop: false }))
    }

    /// 611.2c-d: the event by which a continuous effect of this program begins, affecting `sets`: its
    /// values are determined now. `follows`: the object it begins with as it enters (614.12a, 611.2e).
    pub(super) fn effect_event(
        &self,
        f: &ProgFrame,
        duration: &tcg_ir::Duration,
        rules: &[tcg_ir::Rule],
        sets: Vec<Vec<ObjectId>>,
        follows: Option<ObjectId>,
    ) -> Event {
        let (ctx, env) = (f.ctx, &f.env);
        let players: Vec<Vec<PlayerId>> = rules
            .iter()
            .map(|r| match r {
                tcg_ir::Rule::Affect { set, .. } => self.eval(ctx, env, set).players(),
                _ => Vec::new(),
            })
            .collect();
        let grant_args = self.grant_args_now(ctx, env, rules, &sets);
        // 611.2c: a variable in a continuous effect from a resolving spell or ability is
        // determined once, as it's created ("+X/+X where X is your devotion"); found in
        // census g2 (Aspect of Hydra's X followed devotion). A granted CDA stays live.
        // An expression reading the affected object (`it`) is per object: left live.
        let per_object = |e: &Expr| {
            struct ReadsIt(bool);
            impl tcg_ir::Visitor for ReadsIt {
                fn expr(&mut self, e: &Expr) {
                    self.0 |= matches!(e, Expr::It);
                }
            }
            let mut r = ReadsIt(false);
            tcg_ir::Visit::visit(e, &mut r);
            r.0
        };
        let lock = |e: &Expr| match e {
            Expr::Int(_) => e.clone(),
            _ if per_object(e) => e.clone(),
            _ => Expr::Int(self.eval(ctx, env, e).int()),
        };
        let rules: Vec<tcg_ir::Rule> = rules
            .iter()
            .map(|r| match r {
                tcg_ir::Rule::Affect { set, mods } => tcg_ir::Rule::Affect {
                    set: set.clone(),
                    mods: mods
                        .iter()
                        .map(|m| match m {
                            tcg_ir::Mod::ModifyPt(a, b) => tcg_ir::Mod::ModifyPt(lock(a), lock(b)),
                            tcg_ir::Mod::SetBasePt(a, b) => tcg_ir::Mod::SetBasePt(lock(a), lock(b)),
                            tcg_ir::Mod::SetBaseToughness(t) => tcg_ir::Mod::SetBaseToughness(lock(t)),
                            tcg_ir::Mod::SetBasePower(t) => tcg_ir::Mod::SetBasePower(lock(t)),
                            tcg_ir::Mod::MaxHandSize(n, c) => tcg_ir::Mod::MaxHandSize(lock(n), *c),
                            tcg_ir::Mod::CopyEntersWith(k, n, p) => {
                                tcg_ir::Mod::CopyEntersWith(k.clone(), lock(n), p.clone())
                            }
                            _ => m.clone(),
                        })
                        .collect(),
                },
                _ => r.clone(),
            })
            .collect();
        // 707.2c: a copy effect's copiable values are fixed as it begins.
        let copied = rules.iter().find_map(|r| match r {
            tcg_ir::Rule::Affect { mods, .. } => mods.iter().find_map(|m| match m {
                tcg_ir::Mod::CopyOf(e, _) => {
                    self.eval(ctx, env, e).objects().first().and_then(|&o| self.copiable_values(o))
                }
                _ => None,
            }),
            _ => None,
        });
        let copy = self.chars_or_lki(ctx.this).map(|c| c.card).filter(|&c| {
            let printed = self.state.object(ctx.this).map(|o| o.card);
            printed.or_else(|| self.state.lki(ctx.this).map(|l| l.card)) != Some(c)
                && matches!(&f.prog, Prog::Ability(key) if key.card == c)
        });
        Event::CreateEffect {
            source: ctx.this,
            card: copy,
            controller: ctx.you,
            duration: duration.clone(),
            rules,
            sets,
            players,
            env: env.clone(),
            x: self.eval(ctx, env, &Expr::X).int().max(0) as u32,
            grant_args,
            follows,
            id: None,
            copied: copied.map(alloc::boxed::Box::new),
        }
    }

    /// 611.2c: a resolving effect's grant arguments, evaluated for each affected object now.
    pub(super) fn grant_args_now(
        &self,
        ctx: Ctx,
        env: &[Value],
        rules: &[tcg_ir::Rule],
        sets: &[Vec<ObjectId>],
    ) -> Vec<(u32, u32, ObjectId, Vec<Value>)> {
        let mut out = Vec::new();
        for (ri, r) in rules.iter().enumerate() {
            let tcg_ir::Rule::Affect { mods, .. } = r else { continue };
            for (mi, m) in mods.iter().enumerate() {
                let es: &[Expr] = match m {
                    tcg_ir::Mod::AddAbility(a) => match a.as_ref() {
                        tcg_ir::Ability::Keyword(_, es) => es,
                        _ => continue,
                    },
                    tcg_ir::Mod::Grant { args, .. } => args,
                    _ => continue,
                };
                if es.is_empty() {
                    continue;
                }
                for &o in sets.get(ri).map_or(&[][..], |v| v.as_slice()) {
                    let c = Ctx { it: Some(o), ..ctx };
                    let value = |e: &Expr| self.half_cost(o, e).unwrap_or_else(|| self.eval(c, env, e));
                    out.push((ri as u32, mi as u32, o, es.iter().map(value).collect()));
                }
            }
        }
        out
    }
}
