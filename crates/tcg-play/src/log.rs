//! The game log: each event as a sentence, with its rule and the objects it concerns.

use super::*;

impl Session {
    pub(super) fn event_text(&self, e: &Event) -> String {
        let n = |o: &ObjectId| self.name(*o);
        match e {
            Event::Draw { player, .. } => format!("Player {} draws", player.0 + 1),
            Event::Move { object, card, from, to, .. } => {
                let name = card.and_then(|c| self.pool.db.get(c)).map_or_else(|| n(object), |d| d.name.clone());
                format!("{name}: {from:?} -> {to:?}")
            }
            Event::Damage { source, to, amount, .. } => {
                let to = match to {
                    DamageTarget::Player(p) => format!("Player {}", p.0 + 1),
                    DamageTarget::Object(o) => n(o),
                };
                format!("{} deals {amount} damage to {to}", n(source))
            }
            Event::LifeLoss { player, amount } => format!("Player {} loses {amount} life", player.0 + 1),
            Event::LifeGain { player, amount } => format!("Player {} gains {amount} life", player.0 + 1),
            Event::Tap { object } => format!("{} taps", n(object)),
            Event::Untap { object } => format!("{} untaps", n(object)),
            Event::TurnBegan { player, number } => format!("— Turn {number}: Player {} —", player.0 + 1),
            Event::StepBegan { step } => format!("{step:?}"),
            Event::AttackerDeclared { attacker, .. } => format!("{} attacks", n(attacker)),
            Event::BlockerDeclared { blocker, attacker } => format!("{} blocks {}", n(blocker), n(attacker)),
            Event::AttackerBlocked { attacker } => format!("{} is blocked", n(attacker)),
            Event::Blocks { blocker } => format!("{} blocks", n(blocker)),
            Event::Cast { spell } => format!("{} is cast", n(spell)),
            Event::Activated { ability } => format!("{} is activated", n(ability)),
            Event::AbilityTriggered { source, .. } => format!("{} triggers", n(source)),
            Event::PutCounters { object, kind, amount, .. } => format!("{amount} {kind} counter(s) on {}", n(object)),
            Event::RemoveCounters { object, kind, amount } => format!("{amount} {kind} counter(s) off {}", n(object)),
            Event::CreateTokens { card, count, .. } => {
                format!("{count} {} token(s)", self.pool.db.get(*card).map_or("?", |d| d.name.as_str()))
            }
            Event::LoseGame { player, reason } => format!("Player {} loses ({reason:?})", player.0 + 1),
            Event::GameOver { outcome } => format!("Game over: {outcome:?}"),
            Event::ChooserDetermined { player } => format!("Player {} chooses who plays first", player.0 + 1),
            Event::StartingPlayer { player } => format!("Player {} plays first", player.0 + 1),
            Event::Shuffle { player } => format!("Player {} shuffles", player.0 + 1),
            Event::Mulligan { player, count } => format!("Player {} mulligans ({count})", player.0 + 1),
            Event::AddMana { player, color, amount, .. } => {
                format!(
                    "Player {} adds {}",
                    player.0 + 1,
                    format!("{{{}}}", COLORS[*color as usize]).repeat(*amount as usize)
                )
            }
            Event::AbilityOnStack { source, .. } => format!("{}: ability goes on the stack", n(source)),
            Event::BecameTarget { object, target, .. } => format!("{} targets {}", n(object), self.target(target)),
            // Bookkeeping the log doesn't need.
            Event::RolledBack => "(cancelled: rolled back)".into(),
            Event::PutPlayerCounters { player, kind, amount, .. } => {
                format!("Player {} gets {amount} {kind} counter{}", player.0 + 1, if *amount == 1 { "" } else { "s" })
            }
            Event::RemovePlayerCounters { player, kind, amount } => {
                format!("Player {} loses {amount} {kind} counter{}", player.0 + 1, if *amount == 1 { "" } else { "s" })
            }
            Event::Reveal { objects, .. } => {
                format!("Revealed: {}", objects.iter().map(|o| self.name(*o)).collect::<Vec<_>>().join(", "))
            }
            Event::CombatEnded => "Combat ends".into(),
            // 510.4: only a first-strike step is worth a line; the regular step has its own.
            Event::CombatDamageStep { first: true, .. } => "First-strike damage".into(),
            Event::CombatDamageStep { first: false, .. } => String::new(),
            Event::DamageRemoved { .. } => "Damage wears off".into(),
            Event::SpendMana { .. } | Event::PoolEmptied { .. } | Event::Bound { .. } => String::new(),
            other => {
                let s = format!("{other:?}");
                s.split_once(' ').map_or(s.clone(), |(h, _)| h.to_string())
            }
        }
    }

    /// The game log for an audience: one line per event worth reading, newest last. Each line
    /// has a kind (`turn`, `step`, `head`: an action; `detail`: what it did; `quiet`:
    /// bookkeeping the page folds away), its text, the rule it follows (or ""), and the objects
    /// it concerns. Mana tapped while casting is folded into the cast ("paid with …"), targets
    /// and X too.
    pub(super) fn log_lines(&self, g: &Game, audience: Audience) -> Vec<String> {
        let entries = g.log();
        let events = g.events(audience);
        let start = events.len().saturating_sub(500);
        // Names of objects the session never saw in a public zone (a library looked at, then
        // moved on): each move records the card it moved.
        let mut moved: BTreeMap<ObjectId, String> = BTreeMap::new();
        for e in &events {
            if let Event::Move { object, card: Some(c), new, .. } = e
                && let Some(d) = self.pool.db.get(*c)
            {
                moved.insert(*object, d.name.clone());
                if let Some(n) = new {
                    moved.insert(*n, d.name.clone());
                }
            }
        }
        let n = |o: &ObjectId| match (self.names.get(o), moved.get(o)) {
            (Some(x), _) | (None, Some(x)) => x.clone(),
            _ => self.name_now(g, *o),
        };
        let who = |o: &ObjectId| {
            g.chars(*o)
                .map(|c| c.controller)
                .or_else(|| self.controllers.get(o).copied())
                .map_or(String::new(), |p| format!("Player {} ", p.0 + 1))
        };
        let player = |p: &PlayerId| format!("Player {}", p.0 + 1);
        // "Player 1's hand", or "its owner's hand" when the owner isn't known.
        let whose = |o: &ObjectId| {
            let w = who(o);
            if w.is_empty() { "its owner's ".to_string() } else { format!("{}'s ", w.trim_end()) }
        };
        let target = |t: &TargetChoice| match t {
            TargetChoice::Object(o) => (n(o), oid(*o)),
            TargetChoice::Player(p) => (player(p), format!("p{}", p.0)),
        };
        let mut out: Vec<(&'static str, String, &'static str, Vec<String>)> = Vec::new();
        // Mana sources tapped since the last action, targets and X chosen for objects not yet cast.
        let mut tapped: Vec<String> = Vec::new();
        let mut chosen: BTreeMap<ObjectId, Vec<(String, String)>> = BTreeMap::new();
        let mut x_of: BTreeMap<ObjectId, u32> = BTreeMap::new();
        // Objects whose line is out already (a trigger's targets come after it).
        let mut announced: Vec<ObjectId> = Vec::new();
        // The attack line being built: its index, the attackers, whom they attack.
        let mut attack: Option<(usize, Vec<String>, String)> = None;
        for (entry, e) in entries[start..].iter().zip(&events[start..]) {
            let cause = entry.env.cause;
            let line: Option<(&'static str, String, &'static str, Vec<String>)> = match e {
                Event::TurnBegan { player: p, number } => {
                    tapped.clear();
                    Some(("turn", format!("Turn {number}: {}", player(p)), "", vec![]))
                }
                Event::StepBegan { step } => Some(("step", format!("{step:?}"), "", vec![])),
                Event::CombatDamageStep { first: true, .. } => {
                    Some(("step", "First-strike damage".into(), "510.4", vec![]))
                }
                Event::StartingPlayer { player: p } => {
                    Some(("head", format!("{} plays first", player(p)), "103.1", vec![]))
                }
                Event::Mulligan { player: p, count } => {
                    Some(("head", format!("{} takes a mulligan ({count})", player(p)), "103.5", vec![]))
                }
                Event::Draw { player: p, .. } => {
                    Some(("detail", format!("{} draws a card", player(p)), "121.1", vec![]))
                }
                Event::Shuffle { player: p } => Some(("quiet", format!("{} shuffles", player(p)), "701.24", vec![])),
                Event::Move { object, card, from, to, controller, new, .. } => {
                    let name = card.and_then(|c| self.pool.db.get(c)).map_or_else(|| n(object), |d| d.name.clone());
                    let now = new.unwrap_or(*object);
                    let id = vec![oid(now)];
                    let creature = g.chars(now).is_some_and(|c| c.is(CardType::Creature));
                    use Zone::*;
                    match (from, to) {
                        // A token entering after its creation (logged as created).
                        (Staging, _) | (_, Staging) => None,
                        // 305.1: a land played, from the hand or from where an effect lets them (the
                        // top of their library, 401.5; exile, as Gonti's), which is then said.
                        (_, Battlefield) if cause == Cause::PlayLand => {
                            tapped.clear();
                            let p = controller.map_or_else(|| who(&now), |p| format!("{} ", player(&p)));
                            let place = match from {
                                Library => " from the top of their library",
                                Exile => " from exile",
                                Graveyard => " from a graveyard",
                                _ => "",
                            };
                            Some(("head", format!("{p}plays {name}{place}"), "305.1", id))
                        }
                        (_, Stack) => Some(("quiet", format!("{name} goes on the stack"), "601.2a", id)),
                        (Stack, Battlefield) => Some(("head", format!("{name} resolves"), "608.3", id)),
                        (Stack, _) if cause == Cause::Fizzle => {
                            Some(("head", format!("{name} doesn't resolve: no legal targets left"), "608.2b", id))
                        }
                        (Stack, _) if cause == Cause::Counter => {
                            Some(("detail", format!("{name} is countered"), "701.6", id))
                        }
                        (Stack, Exile) => Some(("head", format!("{name} resolves and is exiled"), "702.34a", id)),
                        (Stack, _) => Some(("head", format!("{name} resolves"), "608.2n", id)),
                        (Battlefield, Graveyard) => Some(match cause {
                            Cause::Destroy | Cause::DestroyNoRegen | Cause::DestroyForDamage => {
                                ("detail", format!("{name} is destroyed"), "701.8", id)
                            }
                            Cause::Sacrifice => ("detail", format!("{name} is sacrificed"), "701.21", id),
                            Cause::Cost => ("detail", format!("{name} is sacrificed as a cost"), "701.21", id),
                            Cause::Sba if creature => ("detail", format!("{name} dies"), "704.5", id),
                            Cause::Sba => ("detail", format!("{name} is put into the graveyard"), "704.5", id),
                            _ if creature => ("detail", format!("{name} dies"), "", id),
                            _ => ("detail", format!("{name} is put into the graveyard"), "", id),
                        }),
                        (Hand, Graveyard) => Some(match cause {
                            Cause::Cost => ("detail", format!("{}discards {name} as a cost", who(&now)), "701.9", id),
                            _ => ("detail", format!("{}discards {name}", who(&now)), "701.9", id),
                        }),
                        (Library, Graveyard) => Some(("detail", format!("{name} is milled"), "701.17", id)),
                        (_, Exile) => Some(("detail", format!("{name} is exiled"), "701.13", id)),
                        (Battlefield, Hand) => Some(("detail", format!("{name} returns to its owner's hand"), "", id)),
                        (Graveyard, Hand) => Some(("detail", format!("{name} returns to {}hand", whose(&now)), "", id)),
                        (Library, Hand) => Some((
                            if card.is_some() { "detail" } else { "quiet" },
                            format!("{name} is put into {}hand", whose(&now)),
                            "",
                            id,
                        )),
                        (Graveyard | Exile, Battlefield) => {
                            Some(("detail", format!("{name} returns to the battlefield"), "", id))
                        }
                        (_, Battlefield) => Some(("detail", format!("{name} enters the battlefield"), "", id)),
                        (_, Library) => Some(("detail", format!("{name} is put into a library"), "", id)),
                        (_, Command) => Some(("detail", format!("{name} goes to the command zone"), "", id)),
                        (_, Graveyard) => Some(("detail", format!("{name} is put into the graveyard"), "", id)),
                        (_, Hand) => Some(("detail", format!("{name} is put into a hand"), "", id)),
                    }
                }
                Event::Tap { object } if cause == Cause::TapForMana => {
                    tapped.push(n(object));
                    Some(("quiet", format!("{} taps for mana", n(object)), "106.4", vec![oid(*object)]))
                }
                Event::Tap { object } if cause == Cause::Effect => {
                    Some(("detail", format!("{} becomes tapped", n(object)), "701.26", vec![oid(*object)]))
                }
                Event::Tap { object } => Some(("quiet", format!("{} taps", n(object)), "701.26", vec![oid(*object)])),
                Event::Untap { object } if cause == Cause::Effect => {
                    Some(("detail", format!("{} untaps", n(object)), "701.26", vec![oid(*object)]))
                }
                Event::Untap { object } => {
                    Some(("quiet", format!("{} untaps", n(object)), "502.3", vec![oid(*object)]))
                }
                Event::AddMana { player: p, color, amount, .. } => {
                    let mana = format!("{{{}}}", COLORS[*color as usize]).repeat(*amount as usize);
                    let kind =
                        if matches!(cause, Cause::TapForMana | Cause::TriggeredMana) { "quiet" } else { "detail" };
                    Some((kind, format!("{} adds {mana}", player(p)), "106.4", vec![]))
                }
                Event::Damage { source, to, amount, combat, .. } => {
                    let (t, id) = match to {
                        DamageTarget::Player(p) => (player(p), format!("p{}", p.0)),
                        DamageTarget::Object(o) => (n(o), oid(*o)),
                    };
                    let what = if *combat { "combat damage" } else { "damage" };
                    Some((
                        "detail",
                        format!("{} deals {amount} {what} to {t}", n(source)),
                        if *combat { "510.2" } else { "120.3" },
                        vec![oid(*source), id],
                    ))
                }
                Event::LifeLoss { player: p, amount } => {
                    Some(("detail", format!("{} loses {amount} life", player(p)), "119.3", vec![format!("p{}", p.0)]))
                }
                Event::LifeGain { player: p, amount } => {
                    Some(("detail", format!("{} gains {amount} life", player(p)), "119.3", vec![format!("p{}", p.0)]))
                }
                Event::AttackerDeclared { attacker, defender, planeswalker } => {
                    let at = planeswalker.map_or_else(|| player(defender), |w| n(&w));
                    Some(("head", format!("{} attacks {at}", n(attacker)), "508.1", vec![oid(*attacker)]))
                }
                Event::BlockerDeclared { blocker, attacker } => Some((
                    "head",
                    format!("{} blocks {}", n(blocker), n(attacker)),
                    "509.1",
                    vec![oid(*blocker), oid(*attacker)],
                )),
                Event::AttackerBlocked { attacker } => {
                    Some(("quiet", format!("{} is blocked", n(attacker)), "509.1h", vec![oid(*attacker)]))
                }
                Event::RemovedFromCombat { object } => {
                    Some(("detail", format!("{} is removed from combat", n(object)), "506.4", vec![oid(*object)]))
                }
                Event::CombatEnded => Some(("quiet", "Combat ends".into(), "511.3", vec![])),
                Event::BecameTarget { object, target: t, .. } => {
                    if announced.contains(object) {
                        let (name, id) = target(t);
                        Some(("detail", format!("{} targets {name}", n(object)), "115.1", vec![oid(*object), id]))
                    } else {
                        chosen.entry(*object).or_default().push(target(t));
                        None
                    }
                }
                Event::ChooseX { object, x } => {
                    x_of.insert(*object, *x);
                    None
                }
                Event::Cast { spell: o } | Event::Activated { ability: o } => {
                    let cast = matches!(e, Event::Cast { .. });
                    let mut text = format!("{}{} {}", who(o), if cast { "casts" } else { "activates" }, n(o));
                    let mut ids = vec![oid(*o)];
                    if let Some(x) = x_of.remove(o) {
                        let _ = write!(text, " with X = {x}");
                    }
                    if let Some(t) = chosen.remove(o) {
                        let names: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
                        let _ = write!(text, " targeting {}", names.join(", "));
                        ids.extend(t.into_iter().map(|x| x.1));
                    }
                    if !tapped.is_empty() {
                        let _ = write!(text, " (paid with {})", fold_names(&tapped));
                        tapped.clear();
                    }
                    announced.push(*o);
                    Some(("head", text, if cast { "601.2i" } else { "602.2" }, ids))
                }
                Event::Flashback { object } => {
                    Some(("detail", format!("{} is cast with flashback", n(object)), "702.34a", vec![oid(*object)]))
                }
                Event::AbilityTriggered { source, .. } => {
                    Some(("head", format!("{} triggers", n(source)), "603.2", vec![oid(*source)]))
                }
                Event::AbilityOnStack { source, object, .. } => {
                    if let Some(o) = object {
                        announced.push(*o);
                    }
                    Some(("quiet", format!("{}'s ability goes on the stack", n(source)), "603.3", vec![]))
                }
                Event::AbilityRemoved { object } => Some(match cause {
                    Cause::Fizzle => {
                        ("head", format!("{} doesn't resolve: no legal targets left", n(object)), "608.2b", vec![])
                    }
                    _ => ("head", format!("{} resolves", n(object)), "608.2n", vec![]),
                }),
                Event::PutCounters { object, kind, amount, .. } => Some((
                    "detail",
                    format!("{amount} {kind} counter{} on {}", plural(*amount), n(object)),
                    "122.1",
                    vec![oid(*object)],
                )),
                Event::RemoveCounters { object, kind, amount } => Some((
                    "detail",
                    format!("{amount} {kind} counter{} removed from {}", plural(*amount), n(object)),
                    "122.1",
                    vec![oid(*object)],
                )),
                Event::PutPlayerCounters { player: p, kind, amount, .. } => Some((
                    "detail",
                    format!("{} gets {amount} {kind} counter{}", player(p), plural(*amount)),
                    "122.1",
                    vec![format!("p{}", p.0)],
                )),
                Event::RemovePlayerCounters { player: p, kind, amount } => Some((
                    "detail",
                    format!("{} pays {amount} {kind} counter{}", player(p), plural(*amount)),
                    "107.14",
                    vec![format!("p{}", p.0)],
                )),
                Event::CreateTokens { card, controller, count, created, .. } => Some((
                    "detail",
                    format!(
                        "{} creates {count} {} token{}",
                        player(controller),
                        self.pool.db.get(*card).map_or("?", |d| d.name.as_str()),
                        plural(*count)
                    ),
                    "111.1",
                    created.iter().map(|o| oid(*o)).collect(),
                )),
                Event::CreateEmblem { controller, .. } => {
                    Some(("detail", format!("{} gets an emblem", player(controller)), "114.1", vec![]))
                }
                Event::Transform { object } => {
                    let now = n(object);
                    let text = match self.pool.faces.get(&now) {
                        Some(other) => format!("{other} transforms into {now}"),
                        None => format!("{now} transforms"),
                    };
                    Some(("head", text, "701.27", vec![oid(*object)]))
                }
                Event::DayNight { to, .. } => Some((
                    "head",
                    format!("It becomes {}", if *to == tcg_kernel::DayNight::Night { "night" } else { "day" }),
                    "732.1",
                    vec![],
                )),
                Event::ShieldUsed { amount, .. } => {
                    Some(("detail", format!("{amount} damage is prevented"), "615.1", vec![]))
                }
                Event::Attach { object, to, .. } => Some((
                    "detail",
                    format!("{} is attached to {}", n(object), n(to)),
                    "701.3",
                    vec![oid(*object), oid(*to)],
                )),
                Event::AttachPlayer { object, to } => {
                    Some(("detail", format!("{} enchants {}", n(object), player(to)), "303.4", vec![oid(*object)]))
                }
                Event::Unattach { object, from } => Some((
                    "detail",
                    format!("{} becomes unattached from {}", n(object), n(from)),
                    "701.3d",
                    vec![oid(*object)],
                )),
                Event::TurnFace { object, down, .. } => Some((
                    "detail",
                    if *down {
                        format!("{} is turned face down", n(object))
                    } else {
                        format!("{} is turned face up", n(object))
                    },
                    "708",
                    vec![oid(*object)],
                )),
                Event::DieRoll { player: p, sides, result } => Some((
                    "detail",
                    match result {
                        Some(r) => format!("{} rolls {r} on a d{sides}", player(p)),
                        None => format!("{} rolls a d{sides}", player(p)),
                    },
                    "706.1",
                    Vec::new(),
                )),
                Event::CoinFlip { player: p, won } => Some((
                    "detail",
                    match won {
                        Some(true) => format!("{} wins a coin flip", player(p)),
                        Some(false) => format!("{} loses a coin flip", player(p)),
                        None => format!("{} flips a coin", player(p)),
                    },
                    "705.1",
                    vec![],
                )),
                Event::RandomObjects { chosen: c, .. } if !c.is_empty() => Some((
                    "detail",
                    format!("Chosen at random: {}", c.iter().map(&n).collect::<Vec<_>>().join(", ")),
                    "701.9b",
                    c.iter().map(|o| oid(*o)).collect(),
                )),
                Event::RandomPlayer { chosen: Some(p), .. } => {
                    Some(("detail", format!("{} is chosen at random", player(p)), "", vec![]))
                }
                Event::Reveal { objects, .. } => Some((
                    "detail",
                    format!("Revealed: {}", objects.iter().map(&n).collect::<Vec<_>>().join(", ")),
                    "701.20",
                    objects.iter().map(|o| oid(*o)).collect(),
                )),
                Event::AddPhases { phases, .. } => {
                    let names: Vec<&str> = phases
                        .iter()
                        .map(|p| match p {
                            tcg_ir::PhaseName::Combat => "combat",
                            tcg_ir::PhaseName::Main => "main",
                        })
                        .collect();
                    Some(("detail", format!("Additional phases after this one: {}", names.join(", ")), "500.8", vec![]))
                }
                Event::SkipCombat { player: p } => {
                    Some(("detail", format!("{} skips their next combat phase", player(p)), "500.11", vec![]))
                }
                Event::ControlPlayer { player: p, controller } => Some((
                    "detail",
                    format!("{} will control {} during their next turn", player(controller), player(p)),
                    "724.1",
                    vec![],
                )),
                Event::EndTurn => Some(("detail", "The turn ends".into(), "725.1", vec![])),
                Event::CopySpell { original, .. } => {
                    Some(("detail", format!("{} is copied", n(original)), "707.10", vec![oid(*original)]))
                }
                Event::PhaseOut { object, .. } => {
                    Some(("detail", format!("{} phases out", n(object)), "702.26a", vec![oid(*object)]))
                }
                Event::PhaseIn { object } => {
                    Some(("detail", format!("{} phases in", n(object)), "702.26a", vec![oid(*object)]))
                }
                Event::ControlChanged { object, to, .. } => Some((
                    "detail",
                    format!("{} gains control of {}", player(to), n(object)),
                    "613.1b",
                    vec![oid(*object)],
                )),
                Event::Ignore { player: p, source, .. } => {
                    Some(("detail", format!("{} ignores {} this turn", player(p), n(source)), "116.2d", vec![]))
                }
                Event::LoseGame { player: p, reason } => {
                    let (why, rule) = match reason {
                        LossReason::Concession => ("concedes", "104.3a"),
                        LossReason::Life => ("has 0 or less life", "704.5a"),
                        LossReason::EmptyLibrary => ("drew from an empty library", "704.5b"),
                        LossReason::Poison => ("has 10 or more poison counters", "704.5c"),
                        LossReason::Effect => ("an effect says so", "104.3e"),
                        LossReason::CommanderDamage => {
                            ("was dealt 21 or more combat damage by one commander", "704.6c")
                        }
                    };
                    Some(("head", format!("{} loses the game: {why}", player(p)), rule, vec![format!("p{}", p.0)]))
                }
                Event::GameOver { outcome } => Some(("head", format!("Game over: {outcome:?}"), "104", vec![])),
                Event::RolledBack => {
                    tapped.clear();
                    // Quiet: an attempt taken back (a cost not paid, a choice cancelled) is bookkeeping.
                    Some(("quiet", "Cancelled (rolled back)".into(), "734", vec![]))
                }
                Event::DamageRemoved { object } => {
                    Some(("quiet", format!("Damage wears off {}", n(object)), "514.2", vec![]))
                }
                // Bookkeeping: shown only when a group is opened, if at all.
                _ => None,
            };
            if let Some((kind, text, rule, ids)) = line {
                // Several attackers declared together: one line ("A, B attack Player 2").
                if let Event::AttackerDeclared { attacker, .. } = e {
                    let at = text.split_once(" attacks ").map_or(String::new(), |x| x.1.to_string());
                    if let Some((i, names, prev)) = &mut attack
                        && *i + 1 == out.len()
                        && *prev == at
                    {
                        names.push(n(attacker));
                        out[*i].1 = format!("{} attack {at}", names.join(", "));
                        out[*i].3.extend(ids);
                        continue;
                    }
                    attack = Some((out.len(), vec![n(attacker)], at));
                }
                if kind == "head" && !matches!(e, Event::Cast { .. } | Event::Activated { .. }) {
                    tapped.clear();
                }
                out.push((kind, text, rule, ids));
            }
        }
        out.iter()
            .map(|(k, t, r, ids)| {
                format!(
                    "{{\"k\":\"{k}\",\"t\":{},\"r\":\"{r}\",\"ids\":[{}]}}",
                    esc(t),
                    ids.iter().map(|i| esc(i)).collect::<Vec<_>>().join(",")
                )
            })
            .collect()
    }

    /// The notable public actions since the mark, newest last: text and the objects involved. A cast,
    /// an activation or a trigger also says so (`kind`), with its card's name and its controller's seat
    /// (`who`, -1 if none), so the page can show it after it has left the stack (arch: web.table, "Played").
    pub(super) fn recent(&self, g: &Game, events: &[Event]) -> Vec<String> {
        let mut out: Vec<(String, Vec<String>)> = Vec::new();
        // For each entry of `out` that is a cast, an activation or a trigger: its index, kind, name, seat.
        let mut played: Vec<(usize, &str, String, i64, Vec<String>)> = Vec::new();
        let seat = |o: &ObjectId| {
            g.chars(*o)
                .map(|c| c.controller)
                .or_else(|| self.controllers.get(o).copied())
                .map_or(-1, |p| i64::from(p.0))
        };
        // 601.2c: targets are chosen before the spell becomes cast; joined to it when it is.
        let mut chosen: BTreeMap<ObjectId, Vec<(String, String)>> = BTreeMap::new();
        let with_targets = |text: String, ids: Vec<String>, t: Option<Vec<(String, String)>>| {
            let t = t.unwrap_or_default();
            if t.is_empty() {
                return (text, ids);
            }
            let names: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
            let mut ids = ids;
            ids.extend(t.iter().map(|x| x.1.clone()));
            (format!("{text} → {}", names.join(", ")), ids)
        };
        let who = |o: &ObjectId| {
            g.chars(*o)
                .map(|c| c.controller)
                .or_else(|| self.controllers.get(o).copied())
                .map_or(String::new(), |p| format!("Player {} ", p.0 + 1))
        };
        for e in events.iter().skip(self.mark.min(events.len())) {
            let n = |o: &ObjectId| self.name(*o);
            // A cast's or an activation's targets by name, in the order of its ids (they may be gone
            // from the board by the time it is shown).
            let target_names: Vec<String> = match e {
                Event::Cast { spell: o } | Event::Activated { ability: o } => {
                    chosen.get(o).map(|t| t.iter().map(|x| x.0.clone()).collect()).unwrap_or_default()
                }
                _ => Vec::new(),
            };
            let entry = match e {
                Event::Cast { spell } => Some(with_targets(
                    format!("{}casts {}", who(spell), n(spell)),
                    vec![oid(*spell)],
                    chosen.remove(spell),
                )),
                Event::Activated { ability } => Some(with_targets(
                    format!("{}activates {}", who(ability), n(ability)),
                    vec![oid(*ability)],
                    chosen.remove(ability),
                )),
                Event::AbilityTriggered { source, .. } => Some((format!("{} triggers", n(source)), vec![oid(*source)])),
                Event::Move { object, from: Zone::Hand, to: Zone::Battlefield, controller, new, .. } => {
                    let player =
                        controller.map_or_else(|| who(&new.unwrap_or(*object)), |p| format!("Player {} ", p.0 + 1));
                    Some((format!("{player}plays {}", n(object)), vec![oid(new.unwrap_or(*object))]))
                }
                Event::Move { object, from: Zone::Stack, to, .. } => Some((
                    // The cause (resolved or countered) isn't in the event itself.
                    if *to == Zone::Battlefield {
                        format!("{} resolves", n(object))
                    } else {
                        format!("{} leaves the stack", n(object))
                    },
                    vec![oid(*object)],
                )),
                Event::Move { object, from: Zone::Battlefield, to: Zone::Graveyard, .. } => {
                    Some((format!("{} goes to the graveyard", n(object)), vec![]))
                }
                Event::AttackerDeclared { attacker, defender, .. } => {
                    Some((format!("{} attacks Player {}", n(attacker), defender.0 + 1), vec![oid(*attacker)]))
                }
                Event::BlockerDeclared { blocker, attacker } => {
                    Some((format!("{} blocks {}", n(blocker), n(attacker)), vec![oid(*blocker), oid(*attacker)]))
                }
                Event::Damage { source, to, amount, .. } => {
                    let (t, id) = match to {
                        DamageTarget::Player(p) => (format!("Player {}", p.0 + 1), format!("p{}", p.0)),
                        DamageTarget::Object(o) => (n(o), oid(*o)),
                    };
                    Some((format!("{} deals {amount} to {t}", n(source)), vec![oid(*source), id]))
                }
                Event::BecameTarget { object, target, .. } => {
                    let t = match target {
                        TargetChoice::Object(o) => (self.name(*o), oid(*o)),
                        TargetChoice::Player(p) => (format!("Player {}", p.0 + 1), format!("p{}", p.0)),
                    };
                    chosen.entry(*object).or_default().push(t);
                    None
                }
                Event::RolledBack => Some(("(cancelled)".into(), vec![])),
                Event::Draw { player, .. } => Some((format!("Player {} draws a card", player.0 + 1), vec![])),
                _ => None,
            };
            if let Some(x) = entry {
                let kind = match e {
                    Event::Cast { spell } => Some(("cast", spell)),
                    Event::Activated { ability } => Some(("activate", ability)),
                    Event::AbilityTriggered { source, .. } => Some(("trigger", source)),
                    _ => None,
                };
                if let Some((k, o)) = kind {
                    // By its card's name (an ability's is "Name (ability)": the page shows the card).
                    played.push((out.len(), k, n(o).trim_end_matches(" (ability)").to_string(), seat(o), target_names));
                }
                out.push(x);
            }
        }
        // As many as the page keeps (game.svelte.ts: 12), so none of a busy turn's casts is dropped.
        let start = out.len().saturating_sub(12);
        out.iter()
            .enumerate()
            .skip(start)
            .map(|(i, (t, ids))| {
                let ids = ids.iter().map(|i| esc(i)).collect::<Vec<_>>().join(",");
                match played.iter().find(|p| p.0 == i) {
                    Some((_, k, name, who, targets)) => format!(
                        "{{\"text\":{},\"ids\":[{ids}],\"kind\":\"{k}\",\"name\":{},\"who\":{who},\"targets\":[{}]}}",
                        esc(t),
                        esc(name),
                        targets.iter().map(|x| esc(x)).collect::<Vec<_>>().join(",")
                    ),
                    None => format!("{{\"text\":{},\"ids\":[{ids}]}}", esc(t)),
                }
            })
            .collect()
    }
}
