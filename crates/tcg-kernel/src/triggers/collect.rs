//! Collecting triggered abilities after a batch (603.2, 603.10): each event against the listeners,
//! looking back for leaves-the-battlefield events (603.10a), with the trigger modifiers (603.2d).

use super::*;

/// 603.2h: the keyword action recording that a triggered ability's "do this only once each turn"
/// was done (`Stmt::DidOnce`).
pub(crate) fn did_once(ability: u16) -> alloc::string::String {
    alloc::format!("did-once-{ability}")
}
/// What the trigger matching of one batch needs from before it was applied.
pub(crate) struct Before {
    /// Empty unless an event of the batch is one some ability looks back at (603.10a-g).
    pub(super) listeners: Vec<Listener>,
    pub(super) projection: alloc::sync::Arc<crate::chars::Projection>,
}
/// 603.10: whether a pattern that matches this event looks back in time: the abilities, the
/// characteristics and the continuous effects just before the event count.
pub(super) fn looks_back(p: &EventPattern, e: &Event) -> bool {
    match e {
        // 603.10a: leaving the battlefield.
        Event::Move { from: Zone::Battlefield, .. } => !from_anywhere(p),
        Event::LeftGame { from: Zone::Battlefield, .. } => true,
        // 603.10a: a card leaving a graveyard (not an ability about entering the battlefield from
        // one, 603.6a), and an object all players can see put into a hand or library.
        Event::Move { from, to, .. } if p.kind == EventKind::Move => {
            *from == Zone::Graveyard
                && p.from == Some(tcg_ir::ZoneName::Graveyard)
                && p.to != Some(tcg_ir::ZoneName::Battlefield)
                || matches!(from, Zone::Graveyard | Zone::Exile | Zone::Stack | Zone::Command)
                    && matches!(to, Zone::Hand | Zone::Library)
        }
        // 603.10c
        Event::Unattach { .. } | Event::Attach { from: Some(_), .. } => p.kind == EventKind::Unattached,
        // 603.10d
        Event::ControlChanged { .. } => p.kind == EventKind::ControlLost,
        // 603.10f
        Event::LoseGame { .. } => true,
        _ => false,
    }
}
/// 603.6c: an ability that triggers when a card is put into a zone "from anywhere" is never a
/// leaves-the-battlefield ability.
pub(crate) fn from_anywhere(p: &EventPattern) -> bool {
    p.kind == EventKind::Move && p.from.is_none() && p.to.is_some()
}
/// Whether some pattern looks back at this event (`looks_back`): always (`Some(true)`), depending
/// on the pattern (`Some(false)`), or none does.
pub(super) fn looked_back_at(e: &Event) -> Option<bool> {
    match e {
        Event::LeftGame { from: Zone::Battlefield, .. } | Event::LoseGame { .. } => Some(true),
        Event::Move { from: Zone::Battlefield | Zone::Graveyard, .. }
        | Event::Move { from: Zone::Exile | Zone::Stack | Zone::Command, to: Zone::Hand | Zone::Library, .. }
        | Event::Unattach { .. }
        | Event::Attach { from: Some(_), .. }
        | Event::ControlChanged { .. } => Some(false),
        _ => None,
    }
}
/// 726.2: "that player draws a card" (the controller is the monarch it triggered for).
pub(super) fn monarch_draw() -> tcg_ir::Program {
    use tcg_ir::{Expr, Stmt, Verb};
    tcg_ir::Program {
        header: tcg_ir::Header::default(),
        body: alloc::vec![Stmt::Verb(Verb::Draw { who: Expr::You, n: Expr::Int(1) })],
        binds: Vec::new(),
    }
}
/// 726.2: "its controller becomes the monarch" (binding 0: the creature, read through last known
/// information if it has left).
pub(super) fn monarch_steal() -> tcg_ir::Program {
    use tcg_ir::{Bind, BindKind, Expr, Stmt, Verb};
    tcg_ir::Program {
        header: tcg_ir::Header::default(),
        body: alloc::vec![Stmt::Verb(Verb::BecomeMonarch(Expr::ControllerOf(alloc::boxed::Box::new(Expr::Var(
            Bind(0)
        )))))],
        binds: alloc::vec![BindKind::Live],
    }
}
/// Kernel-only events never cause triggers (arch: engine.events.kinds).
pub(super) fn kernel_only(e: &Event) -> bool {
    matches!(
        e,
        Event::AbilityTriggered { .. }
            | Event::TriggerStacked { .. }
            | Event::ManaActivated { .. }
            | Event::TriggerEventChosen { .. }
            | Event::EndEffect { .. }
            | Event::Link { .. }
            | Event::Encode { .. }
            | Event::JoinCombat { .. }
            | Event::WillEnterTransformed { .. }
            | Event::WillBeCrafted { .. }
            | Event::WatchFailed { .. }
            | Event::ExcessDamage { .. }
            | Event::EndTurn
    )
}
/// What a trigger pattern reads objects from, besides the game as it is.
#[derive(Clone, Copy)]
pub(crate) enum Seen<'a> {
    /// The characteristics as they were before the batch, for a pattern that looks back (603.10).
    Back(&'a BTreeMap<ObjectId, Arc<Chars>>),
    /// Those before the batch, for objects that are gone after it.
    Live(&'a BTreeMap<ObjectId, Arc<Chars>>),
    /// Turn history: the event's objects as they were then (608.2i).
    History(&'a BTreeMap<ObjectId, Arc<Chars>>),
}
impl Before {
    /// What a pattern reads when it is matched against `e`.
    pub(super) fn seen(&self, p: &EventPattern, e: &Event) -> Seen<'_> {
        if looks_back(p, e) { Seen::Back(&self.projection.chars) } else { Seen::Live(&self.projection.chars) }
    }
}

impl Game {
    /// Before a batch is applied: what look-back matching will need (M1).
    pub(crate) fn before_batch(&self, events: &[(Cause, Event, Option<crate::ids::EventId>)]) -> Option<Before> {
        if events.iter().all(|(_, e, _)| kernel_only(e)) {
            return None;
        }
        // (A proposed move doesn't name the zone it leaves yet.)
        let zone = |o: &ObjectId| self.state.object(*o).map(|x| x.zone);
        let back = events.iter().any(|(_, e, _)| match e {
            Event::Move { object, to, .. } => match zone(object) {
                Some(Zone::Battlefield | Zone::Graveyard) => true,
                Some(Zone::Exile | Zone::Stack | Zone::Command) => matches!(to, Zone::Hand | Zone::Library),
                _ => false,
            },
            Event::LeftGame { object, .. } => zone(object) == Some(Zone::Battlefield),
            e => looked_back_at(e).is_some(),
        });
        let projection = self.projection_now();
        let listeners = if back { self.listeners(&projection) } else { Vec::new() };
        Some(Before { listeners, projection })
    }

    /// `before_batch` for the control changes a batch made (603.10d): the abilities of permanents
    /// as that batch found them.
    pub(crate) fn before_control_change(
        &self,
        projection: alloc::sync::Arc<crate::chars::Projection>,
        battlefield: impl Iterator<Item = ObjectId>,
    ) -> Before {
        let listeners = self.listeners_among(&projection, battlefield.map(|o| (o, None)).collect());
        Before { listeners, projection }
    }

    /// Step 8 of arch: engine.events.pipeline: match the events applied since `from` (in the log) against the
    /// listeners; record each instance as an `AbilityTriggered` event.
    pub(crate) fn match_triggers(&mut self, from: usize, batch: crate::ids::BatchId, before: Before) {
        // Only this batch's events: batches applied meanwhile (nested) were matched themselves.
        let applied: Vec<(Cause, Event)> = self.state.log()[from..]
            .iter()
            .filter(|e| e.env.batch == batch)
            .map(|e| (e.env.cause, e.env.event.clone()))
            .collect();
        // Their places in the log (for `:nth`, which counts this turn's matching events).
        let places: Vec<usize> = self.state.log()[from..]
            .iter()
            .enumerate()
            .filter(|(_, e)| e.env.batch == batch)
            .map(|(i, _)| from + i)
            .collect();
        // 111.1: tokens enter the battlefield by a move from staging (after_batch), matched by
        // "enters" patterns like any other entering object.
        let projection = self.projection_now();
        let mut after = self.listeners(&projection);
        // 113.6, 702.94a: a card just drawn, for its abilities that function as it is drawn.
        let drawn: Vec<(ObjectId, Option<tcg_ir::ZoneName>)> = applied
            .iter()
            .filter_map(|(_, e)| match e {
                Event::Draw { card: Some(c), .. } => Some((*c, Some(tcg_ir::ZoneName::Hand))),
                _ => None,
            })
            .collect();
        if !drawn.is_empty() {
            after.extend(self.listeners_among(&projection, drawn));
        }
        if after.is_empty()
            && before.listeners.is_empty()
            && self.state.delayed().is_empty()
            && self.state.monarch().is_none()
            && self.irradiated(&applied).is_none()
        {
            return;
        }
        let db = self.db.clone();
        let mut out: Vec<Event> = Vec::new();
        let mut batch_done: Vec<(Listener, Option<Value>)> = Vec::new();
        let mut damage_done: Vec<(Listener, crate::events::DamageTarget)> = Vec::new();
        // The delayed abilities that trigger once, and their places in `out`.
        let mut ended: Vec<(u32, core::ops::Range<usize>)> = Vec::new();
        let once: Vec<(ObjectId, u32)> = Vec::new();
        let mut fired = once;
        for (k, (cause, e)) in applied.iter().enumerate() {
            if kernel_only(e) {
                continue;
            }
            // 603.10: the abilities that look back are those just before the event.
            let class = looked_back_at(e);
            let old = if class.is_some() { before.listeners.as_slice() } else { &[] };
            let new = if class == Some(true) { &[] } else { after.as_slice() };
            for (l, old) in old.iter().map(|l| (l, true)).chain(new.iter().map(|l| (l, false))) {
                let ability = match &l.keyword {
                    Some((k, i)) => &db.keyword(k)[*i],
                    None => &db.def(l.card).abilities[l.ability as usize],
                };
                let Ability::Triggered { pattern, opts, program } = ability.unhidden() else {
                    continue;
                };
                if class == Some(false) && looks_back(pattern, e) != old {
                    continue;
                }
                let seen = before.seen(pattern, e);
                // "One or more": once per batch, and once per attacked player for an attack
                // pattern that binds one (508.3b): the key is checked after matching.
                // With :each-player, once per bound player ("one or more … deal combat damage to
                // a player": rulings, each opponent dealt damage at once; census c6, Feywild
                // Visitor). Without, once ("your opponents are dealt combat damage": Mindblade
                // Render's ruling).
                // With :each-object, once per object bound, or per source of a damage pattern that binds only that.
                let object_key = pattern.object.or(pattern.source).filter(|_| opts.each_object);
                let per_object = object_key.is_some();
                let per_player =
                    (pattern.kind == EventKind::AttackerDeclared || opts.each_player) && pattern.player.is_some();
                if opts.per_batch && !per_player && !per_object && batch_done.iter().any(|(x, _)| x == l) {
                    continue;
                }
                let ctx = Ctx { this: l.source, you: l.controller, it: None };
                let mut env = alloc::vec![Value::None; program.binds.len().max(l.args.len())];
                env[..l.args.len()].clone_from_slice(&l.args);
                if !self.trigger_matches(pattern, ctx, &mut env, *cause, e, seen) {
                    continue;
                }
                // 603.2c, 510.2: "whenever X is dealt damage", dealt by several sources at once
                // (two blockers, a sweeper and a creature), is one event for X: it triggers once,
                // its amount the total (owner decision 2026-11-23, after the Dromad Purebred and
                // Screaming Nemesis rulings; Nested Ghoul's 2011 ruling is superseded). A
                // pattern that binds the source (`:source (s …)`) is per source.
                if pattern.kind == EventKind::Damage
                    && pattern.source.is_none()
                    && !opts.per_batch
                    && let Event::Damage { to, .. } = e
                {
                    if damage_done.iter().any(|(x, t)| x == l && t == to) {
                        continue;
                    }
                    if let Some(b) = pattern.amount {
                        let total: u32 = applied
                            .iter()
                            .filter_map(|(c2, e2)| match e2 {
                                Event::Damage { to: t2, amount, .. } if t2 == to => {
                                    let mut env2 = alloc::vec![Value::None; env.len()];
                                    env2[..l.args.len()].clone_from_slice(&l.args);
                                    self.trigger_matches(pattern, ctx, &mut env2, *c2, e2, seen).then_some(*amount)
                                }
                                _ => None,
                            })
                            .sum();
                        if let Some(slot) = env.get_mut(b.0 as usize) {
                            *slot = Value::Int(i64::from(total));
                        }
                    }
                    damage_done.push((l.clone(), *to));
                }
                // 709.5h: "when you unlock this door": only the ability's own half.
                if pattern.kind == tcg_ir::EventKind::DoorUnlocked
                    && let Event::Unlock { door, .. } = e
                    && *door != l.card
                {
                    continue;
                }
                // "Your second spell each turn": this is the Nth matching event of the turn.
                if let Some(n) = opts.nth
                    && {
                        let mut env2 = alloc::vec![Value::None; env.len()];
                        env2[..l.args.len()].clone_from_slice(&l.args);
                        self.nth_of_turn(pattern, opts, ctx, &env2, places[k]) != n
                    }
                {
                    continue;
                }
                // 603.11: not a triggered ability: the static one linked to it, done as the event happens.
                if opts.as_it_happens {
                    if self.state.turn_number() > 0 {
                        let prog = match &l.keyword {
                            Some(_) => crate::interp::Prog::Rule(alloc::sync::Arc::new(program.clone())),
                            None => crate::interp::Prog::Ability(crate::interp::ProgKey {
                                card: l.card,
                                ability: l.ability,
                            }),
                        };
                        self.immediate.push(crate::interp::ProgFrame::rule(prog, ctx, env));
                    }
                    continue;
                }
                // `:count N`: how many of the batch's events the pattern matches (those of the
                // same bound player with :each-player), read by an intervening "if" and the effect.
                if opts.count.is_some() || opts.total.is_some() || opts.objects.is_some() || opts.players.is_some() {
                    let bound = pattern.player.filter(|_| per_player).or(object_key);
                    let key = bound.and_then(|p| env.get(p.0 as usize).cloned());
                    let mut objects: Vec<ObjectId> = Vec::new();
                    let mut players: Vec<PlayerId> = Vec::new();
                    let matched: Vec<i64> = applied
                        .iter()
                        .filter_map(|(c2, e2)| {
                            let mut env2 = alloc::vec![Value::None; env.len()];
                            env2[..l.args.len()].clone_from_slice(&l.args);
                            let hit = self.trigger_matches(pattern, ctx, &mut env2, *c2, e2, before.seen(pattern, e2))
                                && key.as_ref().is_none_or(|k| bound.and_then(|p| env2.get(p.0 as usize)) == Some(k));
                            // 603.2c: what the matching events are about, each once.
                            if hit {
                                let read = |b: Option<tcg_ir::Bind>| b.and_then(|b| env2.get(b.0 as usize));
                                let of = pattern.object.or(pattern.source);
                                for o in read(of).map(Value::objects).unwrap_or_default() {
                                    if !objects.contains(&o) {
                                        objects.push(o);
                                    }
                                }
                                for p in read(pattern.player).map(Value::players).unwrap_or_default() {
                                    if !players.contains(&p) {
                                        players.push(p);
                                    }
                                }
                            }
                            hit.then(|| event_amount(e2))
                        })
                        .collect();
                    if let Some(slot) = opts.count.and_then(|b| env.get_mut(b.0 as usize)) {
                        *slot = Value::Int(matched.len() as i64);
                    }
                    if let Some(slot) = opts.total.and_then(|b| env.get_mut(b.0 as usize)) {
                        *slot = Value::Int(matched.iter().sum());
                    }
                    if let Some(slot) = opts.objects.and_then(|b| env.get_mut(b.0 as usize)) {
                        *slot = Value::Objects(objects);
                    }
                    if let Some(slot) = opts.players.and_then(|b| env.get_mut(b.0 as usize)) {
                        *slot = Value::Players(players);
                    }
                }
                // 506.5: "attacks alone": the only attacker of the declaration (one batch).
                if pattern.kind == EventKind::AttackerDeclared
                    && pattern.cause == Some(PatCause::Alone)
                    && applied.iter().filter(|(_, x)| matches!(x, Event::AttackerDeclared { .. })).count() != 1
                {
                    continue;
                }
                // 715.2b: a chapter ability triggers when this batch's lore counters took the
                // count on its source from below N to at least N.
                if let Some(n) = opts.chapter
                    && !self.chapter_crossed(l.source, n, &applied)
                {
                    continue;
                }
                // 603.4: an intervening "if" must hold for it to trigger. 107.3m: an enters trigger's
                // X is the X of the spell that became the permanent, before the ability is on the
                // stack too (ravenous: "if X is 5 or more").
                if let Some(c) = &opts.cond {
                    let enters = pattern.kind == EventKind::Move && pattern.to == Some(tcg_ir::ZoneName::Battlefield);
                    let x = enters.then(|| self.cast_x(ctx.this)).flatten();
                    let saved = self.x_probe.get();
                    if let Some(x) = x {
                        self.x_probe.set(Some((ctx.this, x)));
                    }
                    let holds = self.eval(ctx, &env, c).truthy();
                    self.x_probe.set(saved);
                    if !holds {
                        continue;
                    }
                }
                // 603.2d (S1): suppression first, then additional times.
                let rules = if old { &before.projection.events } else { &projection.events };
                let mut times = self.trigger_times(rules, Some(l.source), pattern, (*cause, e), &before, old);
                // 603.2c, 122.6: "whenever a +1/+1 counter is put on …" triggers once for each counter
                // (the cards' rulings), `:each-counter`.
                if pattern.each_counter
                    && let Event::PutCounters { amount, .. } = e
                {
                    times *= *amount;
                }
                if times == 0 {
                    continue;
                }
                if opts.per_batch {
                    let key = pattern
                        .player
                        .filter(|_| per_player)
                        .or(object_key)
                        .and_then(|b| env.get(b.0 as usize).cloned());
                    if (per_player || per_object) && batch_done.iter().any(|(x, k)| x == l && *k == key) {
                        continue;
                    }
                    // Any of the batch's events that make it trigger may be the one that has it trigger
                    // again (Teysa Karlov: an artifact and a creature put into a graveyard at once).
                    if rules.iter().any(|r| matches!(r.rule, Rule::TriggerMod { .. })) {
                        for (c2, e2) in applied.iter().skip(k + 1) {
                            let mut env2 = alloc::vec![Value::None; env.len()];
                            env2[..l.args.len()].clone_from_slice(&l.args);
                            if self.trigger_matches(pattern, ctx, &mut env2, *c2, e2, before.seen(pattern, e2))
                                // (Only the events of this instance's own player or object, 603.2c.)
                                && pattern
                                    .player
                                    .filter(|_| per_player)
                                    .or(object_key)
                                    .is_none_or(|b| env2.get(b.0 as usize) == key.as_ref())
                            {
                                let t = self.trigger_times(rules, Some(l.source), pattern, (*c2, e2), &before, old);
                                times = times.max(t);
                            }
                        }
                    }
                    batch_done.push((l.clone(), key));
                }
                // 605.1b, 605.4a: a triggered mana ability resolves immediately, without the stack.
                if l.keyword.is_none()
                    && matches!(pattern.kind, EventKind::Tap | EventKind::AddMana)
                    && crate::cast::is_mana_ability(program)
                {
                    for _ in 0..times {
                        let mut pf = crate::interp::ProgFrame::new(
                            crate::interp::ProgKey { card: l.card, ability: l.ability },
                            ctx,
                            env.clone(),
                        );
                        pf.mana_cause = Some(Cause::TriggeredMana);
                        self.immediate.push(pf);
                    }
                    continue;
                }
                for _ in 0..times {
                    if !self.once_ok(opts, l, &fired) {
                        break;
                    }
                    fired.push((l.source, l.instance));
                    out.push(Event::AbilityTriggered {
                        created: 0,
                        source: l.source,
                        card: l.card,
                        ability: l.ability,
                        controller: l.controller,
                        env: env.clone(),
                        // A keyword's trigger carries its program, like a delayed trigger's.
                        program: l.keyword.as_ref().map(|_| alloc::sync::Arc::new(program.clone())),
                        origin: l.keyword.as_ref().map(|(k, _)| crate::protocol::TriggerOrigin::Keyword(k.clone())),
                        instance: l.instance,
                        among: Vec::new(),
                    });
                }
            }
            // 603.7: delayed triggered abilities.
            for d in self.state.delayed().to_vec() {
                if d.only_turn.is_some_and(|t| t != self.state.turn_number()) {
                    continue;
                }
                let ctx = Ctx { this: d.source, you: d.controller, it: None };
                let mut env = d.env.clone();
                env.resize(d.program.binds.len().max(env.len()), Value::None);
                if !self.trigger_matches(&d.pattern, ctx, &mut env, *cause, e, before.seen(&d.pattern, e)) {
                    continue;
                }
                // 506.5: "attacks alone", as for a triggered ability of an object.
                if d.pattern.kind == EventKind::AttackerDeclared
                    && d.pattern.cause == Some(PatCause::Alone)
                    && applied.iter().filter(|(_, x)| matches!(x, Event::AttackerDeclared { .. })).count() != 1
                {
                    continue;
                }
                // 603.4: an intervening "if" must hold for it to trigger (a `:once` one that didn't
                // keeps waiting: it hasn't triggered).
                if let Some(c) = &d.program.header.cond
                    && !self.eval(ctx, &env, c).truthy()
                {
                    continue;
                }
                // 603.2d, 603.7: a triggered ability too, though no ability of a permanent.
                let back = class == Some(true) || looks_back(&d.pattern, e);
                let rules = if back { &before.projection.events } else { &projection.events };
                let times = self.trigger_times(rules, None, &d.pattern, (*cause, e), &before, back);
                if times == 0 {
                    continue;
                }
                // 603.7b: it triggers once, for an event its controller chooses among these
                // simultaneous ones.
                if d.once
                    && let Some((_, at)) = ended.iter().find(|(id, _)| *id == d.id)
                {
                    for x in &mut out[at.clone()] {
                        if let Event::AbilityTriggered { env: first, among, .. } = x
                            && *first != env
                            && !among.contains(&env)
                        {
                            among.push(env.clone());
                        }
                    }
                    continue;
                }
                let card = self
                    .state
                    .object(d.source)
                    .map(|o| o.card)
                    .or_else(|| self.state.lki(d.source).map(|l| l.card))
                    .unwrap_or(crate::db::CardId(0));
                if d.once {
                    ended.push((d.id, out.len()..out.len() + times as usize));
                }
                for _ in 0..times {
                    out.push(Event::AbilityTriggered {
                        created: d.created,
                        source: d.source,
                        card,
                        ability: u16::MAX,
                        controller: d.controller,
                        env: env.clone(),
                        program: Some(d.program.clone()),
                        origin: d.from.map(crate::protocol::TriggerOrigin::Ability),
                        instance: u32::MAX,
                        among: Vec::new(),
                    });
                }
            }
        }
        // 726.2: the monarch's two inherent triggered abilities: no source, controlled by the
        // player who was the monarch when they triggered.
        if let Some(m) = self.state.monarch() {
            for (_, e) in &applied {
                let program = match e {
                    // "At the beginning of the monarch's end step, that player draws a card."
                    Event::StepBegan { step: crate::state::Step::End } if self.state.active() == m => {
                        Some((monarch_draw(), Vec::new()))
                    }
                    // "Whenever a creature deals combat damage to the monarch, its controller
                    // becomes the monarch."
                    Event::Damage { source, to: crate::events::DamageTarget::Player(p), combat: true, .. }
                        if *p == m
                            && self
                                .chars(*source)
                                .or_else(|| before.projection.chars.get(source).cloned())
                                .is_some_and(|c| c.is(tcg_ir::CardType::Creature)) =>
                    {
                        Some((monarch_steal(), alloc::vec![Value::Object(*source)]))
                    }
                    _ => None,
                };
                if let Some((program, env)) = program {
                    out.push(Event::AbilityTriggered {
                        created: 0,
                        source: NO_SOURCE,
                        card: crate::db::CardId(0),
                        ability: u16::MAX,
                        controller: m,
                        env,
                        program: Some(alloc::sync::Arc::new(program)),
                        origin: None,
                        instance: u32::MAX,
                        among: Vec::new(),
                    });
                }
            }
        }
        // 729.1: the inherent triggered ability of rad counters (its text is the prelude's `rad`): no
        // source, controlled by the active player.
        if let Some(player) = self.irradiated(&applied) {
            for a in db.keyword("rad") {
                if let tcg_ir::Ability::Triggered { program, .. } = a {
                    out.push(Event::AbilityTriggered {
                        created: 0,
                        source: NO_SOURCE,
                        card: crate::db::CardId(0),
                        ability: u16::MAX,
                        controller: player,
                        env: Vec::new(),
                        program: Some(alloc::sync::Arc::new(program.clone())),
                        origin: None,
                        instance: u32::MAX,
                        among: Vec::new(),
                    });
                }
            }
        }
        out.extend(ended.into_iter().map(|(id, _)| Event::EndDelayed { id }));
        // 603.8: a state trigger triggers as soon as the game state matches, in the middle of a
        // resolution too.
        out.extend(self.state_triggers_among(&after));
        if !out.is_empty() {
            self.apply_events(out.into_iter().map(|e| (Cause::Procedure, e, None)).collect());
        }
    }

    /// 603.2d (S1): how many times an ability that triggers on `e` does: never if suppressed, else
    /// once and the additional times. `source`: the object whose ability it is, if it is one's (a
    /// delayed triggered ability isn't an ability of the permanent that created it).
    pub(super) fn trigger_times(
        &self,
        rules: &[crate::chars::EventRule],
        source: Option<ObjectId>,
        pattern: &tcg_ir::EventPattern,
        (cause, e): (Cause, &Event),
        before: &Before,
        back: bool,
    ) -> u32 {
        let mut times = 1;
        for m in rules {
            let Rule::TriggerMod { pattern: mp, sources, action } = &m.rule else { continue };
            // What triggers on a permanent being sacrificed or destroyed triggers on what causes it to
            // die, not on its dying (Teysa Karlov's ruling of 2019-01-25).
            if let Some(mp) = mp
                && matches!(pattern.cause, Some(PatCause::Sacrifice | PatCause::Destroy))
                && mp.cause != pattern.cause
            {
                continue;
            }
            let mut menv = m.env.clone();
            menv.resize(menv.len().max(16), Value::None);
            if let Some(mp) = mp
                && !self.trigger_matches(mp, m.ctx, &mut menv, cause, e, before.seen(mp, e))
            {
                continue;
            }
            // 603.10a: an ability that looks back is one its source had before the event, so the source
            // is judged as it was then.
            let then = |l: ObjectId| match sources {
                Some(tcg_ir::Expr::Objects { zones, owner: None, pred })
                    if back && zones.contains(&tcg_ir::ZoneName::Battlefield) =>
                {
                    let was = |id: ObjectId| before.projection.chars.get(&id).cloned();
                    was(l).is_some() && self.matches_in(&was, m.ctx, &menv, l, pred)
                }
                _ => false,
            };
            if let Some(s) = sources
                && source.is_none_or(|l| !self.eval(m.ctx, &menv, s).objects().contains(&l) && !then(l))
            {
                continue;
            }
            match action {
                TriggerAction::Suppress => return 0,
                TriggerAction::Additional(n) => times += n,
            }
        }
        times
    }

    /// 122.6: whether the player who puts the counters is among the pattern's.
    pub(crate) fn put_by(&self, p: &tcg_ir::EventPattern, ctx: Ctx, env: &[Value], by: Option<PlayerId>) -> bool {
        p.by.as_ref().is_none_or(|e| by.is_some_and(|b| self.eval(ctx, env, e).players().contains(&b)))
    }

    /// 715.2b: whether the lore counters put on `saga` by this batch took their number from
    /// less than `n` to at least `n` (counters on an entering object go on what it became, 122.6).
    pub(super) fn chapter_crossed(&self, saga: ObjectId, n: u32, applied: &[(Cause, Event)]) -> bool {
        let added: u32 = applied
            .iter()
            .filter_map(|(_, e)| match e {
                Event::PutCounters { object, kind, amount, .. }
                    if kind == "lore"
                        && (*object == saga
                            || self.state.follow(*object, Why::SameBatch(Batch::Of(e))) == Some(saga)) =>
                {
                    Some(*amount)
                }
                _ => None,
            })
            .sum();
        let now = self.counters_on(saga, "lore");
        added > 0 && now.saturating_sub(added) < n && now >= n
    }

    /// 715.2d: a permanent's chapter numbers (empty: it has no chapter abilities).
    pub(crate) fn chapters(&self, id: ObjectId) -> Vec<u32> {
        let Some(c) = self.chars(id) else { return Vec::new() };
        c.abilities
            .iter()
            .filter_map(|a| match &a.def {
                crate::chars::AbilityRef::Card { card, index } => {
                    match self.db.def(*card).abilities[*index as usize].unhidden() {
                        Ability::Triggered { opts, .. } => opts.chapter,
                        _ => None,
                    }
                }
                crate::chars::AbilityRef::Keyword(_) => None,
            })
            .collect()
    }

    /// "This ability triggers only once each turn" (turn history, S13).
    /// "This ability triggers only once each turn": per ability instance (a granted copy from
    /// each source is its own, Dionus's ruling).
    pub(super) fn once_ok(&self, opts: &TriggerOpts, l: &Listener, fired: &[(ObjectId, u32)]) -> bool {
        let once = !opts.once_each_turn
            || (!self.state.triggered_this_turn(l.source, l.instance) && !fired.contains(&(l.source, l.instance)));
        // 603.2h: "Do this only once each turn": not if it was done this turn.
        once && !(opts.do_once && self.did_once_this_turn(l.source, l.ability))
    }

    /// 603.2h: whether this turn the ability `ability` of `source` had its "do this" done.
    pub(crate) fn did_once_this_turn(&self, source: ObjectId, ability: u16) -> bool {
        let log = self.state.log();
        let start = log.iter().rposition(|e| matches!(e.env.event, Event::TurnBegan { .. })).map_or(0, |i| i + 1);
        let name = did_once(ability);
        log[start..].iter().any(|e| {
            !e.undone
                && matches!(&e.env.event, Event::KeywordAction { action, object: Some(o), .. }
                    if *o == source && *action == name)
        })
    }
}
