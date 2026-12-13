//! Wording: every option, decision, cost and amount of mana as the page shows it.

use super::*;

impl Session {
    /// What an option is about, for the page: a category and the object or player it concerns.
    pub(super) fn option_meta(r: &Response) -> (&'static str, String) {
        let obj = |o: &ObjectId| esc(&oid(*o));
        match r {
            Response::Pass => ("pass", "null".into()),
            Response::Done => ("done", "null".into()),
            Response::Cancel => ("cancel", "null".into()),
            Response::PlayLand(o) | Response::PlayLandBack(o) => ("play", obj(o)),
            Response::TurnFaceUp(o) | Response::UnlockDoor { object: o, .. } => ("activate", obj(o)),
            Response::Cast(o) => ("cast", obj(o)),
            Response::Activate { source, .. } => ("activate", obj(source)),
            Response::ActivateMana { source, .. } => ("mana", obj(source)),
            Response::Target(TargetChoice::Object(o)) | Response::Object(o) => ("pick", obj(o)),
            Response::Target(TargetChoice::Player(p)) | Response::Player(p) => ("pick", esc(&format!("p{}", p.0))),
            Response::Attack { attacker, .. } | Response::AttackPlaneswalker { attacker, .. } => {
                ("attack", obj(attacker))
            }
            Response::Block { blocker, .. } => ("block", obj(blocker)),
            Response::Spend(_) | Response::PayPart(_) | Response::Convoke { .. } | Response::Delve(_) => {
                ("pay", "null".into())
            }
            _ => ("other", "null".into()),
        }
    }

    pub(super) fn obj_name(&self, g: &Game, o: &ObjectView) -> Option<String> {
        let card = o.card?;
        let base = g.chars(o.id).map_or_else(|| self.pool.db.get(card).expect("card").name.clone(), |c| c.name.clone());
        Some(if o.ability { format!("{base} (ability)") } else { base })
    }

    /// A name from the game itself when the session hasn't seen the object yet (a card in a
    /// library being looked at): the decider may see what they choose among.
    pub(super) fn name_now(&self, g: &Game, id: ObjectId) -> String {
        self.names
            .get(&id)
            .cloned()
            .or_else(|| g.chars(id).map(|c| c.name.clone()))
            .unwrap_or_else(|| format!("object {}", oid(id)))
    }

    /// The card a cast or play option plays: as `name_now`, and a card exiled face down that the
    /// decider may play (Gonti's) by its printed name: face-down characteristics have none (708.2),
    /// and a player offered to play a card sees it (the page draws it).
    pub(super) fn playable_name(&self, g: &Game, id: ObjectId) -> String {
        let n = self.name_now(g, id);
        if !n.is_empty() {
            return n;
        }
        g.chars(id).and_then(|c| self.pool.db.get(c.card)).map_or(n, |d| d.name.clone())
    }

    pub(super) fn name(&self, id: ObjectId) -> String {
        self.names.get(&id).cloned().unwrap_or_else(|| format!("object {}", oid(id)))
    }

    pub(super) fn target(&self, t: &TargetChoice) -> String {
        match t {
            TargetChoice::Object(o) => self.name(*o),
            TargetChoice::Player(p) => format!("Player {}", p.0 + 1),
        }
    }

    /// The n-th line of the card's Oracle text that has a cost (activated or loyalty abilities).
    /// A modal card's modes in its own words: the Oracle text's "•" lines, in order.
    /// 700.2: the modes being chosen: the card's bullets, whether any set of them may be chosen
    /// (700.2d, a bitmask), and the card.
    /// The modes being chosen: their bullets, whether the answer is a set of them (a bitmask: also
    /// with entwine, 702.42a, whose answers are the usual sets or all modes), and the card.
    pub(super) fn mode_info(&self, g: &Game) -> (Vec<String>, bool, Option<CardId>) {
        match g.decision_context() {
            Some(DecisionContext::Cast { card, ability, .. }) => {
                let header = g.db().get(card).and_then(|d| {
                    let prog = match ability {
                        Some(i) => d.abilities.get(i as usize).map(tcg_ir::Ability::unhidden),
                        None => d.abilities.iter().find(|a| matches!(a, tcg_ir::Ability::Spell(_))),
                    };
                    match prog {
                        Some(
                            tcg_ir::Ability::Spell(p)
                            | tcg_ir::Ability::Activated { program: p, .. }
                            | tcg_ir::Ability::Triggered { program: p, .. },
                        ) => Some(p.header.clone()),
                        _ => None,
                    }
                });
                (self.modes_of(card), header.is_some_and(|h| h.modes_any), Some(card))
            }
            _ => (Vec::new(), false, None),
        }
    }

    /// A triggered ability's text: one of the card's abilities; a keyword's trigger (battle cry):
    /// the card's line for the keyword; a delayed trigger (603.7): the part of the ability that
    /// created it from "at the beginning of …", or that ability's text.
    pub(super) fn trigger_text(&self, card: CardId, ability: u16, origin: Option<&TriggerOrigin>) -> String {
        let Some(d) = self.pool.db.get(card) else { return "?".into() };
        if (ability as usize) < d.abilities.len() {
            return self.oracle_line(card, ability).unwrap_or_else(|| "a triggered ability".into());
        }
        match origin {
            Some(TriggerOrigin::Keyword(k)) => {
                let name = k.replace('-', " ");
                let text = self.pool.text.get(&d.name).cloned().unwrap_or_default();
                text.lines()
                    .map(str::trim)
                    .find(|l| l.to_lowercase().starts_with(&name))
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        let mut c = name.chars();
                        c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
                    })
            }
            Some(TriggerOrigin::Ability(i)) if (*i as usize) < d.abilities.len() => {
                let Some(text) = self.oracle_line(card, *i) else { return "a delayed triggered ability".into() };
                match text.to_lowercase().rfind("at the beginning of") {
                    Some(at) => {
                        let rest = &text[at..];
                        let mut c = rest.chars();
                        c.next().map_or(String::new(), |f| f.to_uppercase().chain(c).collect())
                    }
                    None => text,
                }
            }
            _ => "a triggered ability".into(),
        }
    }

    pub(super) fn modes_of(&self, card: CardId) -> Vec<String> {
        let Some(d) = self.pool.db.get(card) else { return Vec::new() };
        let text = self.pool.text.get(&d.name).cloned().unwrap_or_default();
        text.lines().filter_map(|l| l.trim().strip_prefix('•')).map(|l| l.trim().to_string()).collect()
    }

    pub(super) fn ability_text(&self, card: CardId, ability: u16) -> String {
        let d = self.pool.db.get(card).expect("card");
        let k = d.abilities[..ability as usize]
            .iter()
            .filter(|a| matches!(a.unhidden(), tcg_ir::Ability::Activated { .. }))
            .count();
        let text = self.pool.text.get(&d.name).cloned().unwrap_or_default();
        let lines: Vec<&str> = text.lines().filter(|l| l.contains(':') && !l.starts_with("Enchant")).collect();
        lines.get(k).map_or_else(|| format!("ability {}", ability + 1), |l| l.to_string())
    }

    /// The Oracle line of one of a card's abilities, by its kind: a triggered ability is the k-th
    /// line starting "When", "Whenever" or "At" (603.1), a reveal from the opening hand the line
    /// about it (103.6), an activated ability the k-th line with a cost (602.1).
    pub(super) fn oracle_line(&self, card: CardId, ability: u16) -> Option<String> {
        let d = self.pool.db.get(card)?;
        let a = d.abilities.get(ability as usize)?.unhidden();
        let text = self.pool.text.get(&d.name).cloned().unwrap_or_default();
        let lines: Vec<&str> = text.lines().map(str::trim).collect();
        let before = |f: fn(&tcg_ir::Ability) -> bool| {
            d.abilities[..ability as usize].iter().filter(|x| f(x.unhidden())).count()
        };
        match a {
            tcg_ir::Ability::Triggered { .. } => {
                let k = before(|x| matches!(x, tcg_ir::Ability::Triggered { .. }));
                lines
                    .iter()
                    .filter(|l| l.starts_with("When ") || l.starts_with("Whenever ") || l.starts_with("At "))
                    .nth(k)
                    .map(|l| l.to_string())
            }
            tcg_ir::Ability::OpeningHand(_) => lines.iter().find(|l| l.contains("opening hand")).map(|l| l.to_string()),
            tcg_ir::Ability::Activated { .. } => Some(self.ability_text(card, ability)),
            _ => None,
        }
    }

    pub(super) fn label(&self, g: &Game, kind: &DecisionKind, r: &Response) -> String {
        match r {
            Response::Pass => "Pass priority".into(),
            Response::Done => "Done".into(),
            Response::Cancel => "Cancel".into(),
            // 103.5: a mulligan's answers say what they do (keeping is the usual answer).
            Response::Bool(b) if matches!(kind, DecisionKind::YesNo { reason: Reason::Mulligan }) => {
                (if *b { "Mulligan" } else { "Keep this hand" }).into()
            }
            // 701.43d: exerting says what it costs.
            Response::Bool(b) if matches!(kind, DecisionKind::YesNo { reason: Reason::Exert(_) }) => {
                (if *b { "Exert it" } else { "Don't exert" }).into()
            }
            Response::Bool(b) => (if *b { "Yes" } else { "No" }).into(),
            Response::Player(p) => format!("Player {}", p.0 + 1),
            Response::Object(o) => self.name_now(g, *o),
            // A card the page hasn't been shown (the top of a library the decider may look at, a
            // card exiled face down they may play) is named from the game: options reach only the
            // decider (view.rs), who sees the card they would play.
            Response::PlayLand(o) => format!("Play {}", self.playable_name(g, *o)),
            Response::PlayLandBack(o) => format!("Play {} (back face)", self.playable_name(g, *o)),
            Response::TurnFaceUp(o) => format!("Turn {} face up", self.name(*o)),
            // 709.5e: named by the half's own name.
            Response::UnlockDoor { object, half } => {
                let door = self
                    .game
                    .as_ref()
                    .and_then(|g| {
                        let c = g
                            .view(tcg_kernel::Audience::Omniscient)
                            .battlefield
                            .iter()
                            .find(|x| x.id == *object)?
                            .card?;
                        g.db().get(c)?.halves.get(*half as usize).map(|h| h.name.clone())
                    })
                    .unwrap_or_else(|| "a door".into());
                format!("Unlock {door} ({})", self.name(*object))
            }
            Response::Cast(o) => format!("Cast {}", self.playable_name(g, *o)),
            Response::Activate { source, card, ability, .. } => {
                format!("Activate {}: {}", self.name(*source), self.ability_text(*card, *ability))
            }
            Response::Ignore { source, ability } => {
                format!(
                    "Pay to ignore {}'s effect this turn: {}",
                    self.name(*source),
                    self.ability_text(g.chars(*source).map_or(tcg_kernel::CardId(0), |c| c.card), *ability)
                )
            }
            Response::ActivateMana { source, ability } => match ability {
                ManaAbility::Intrinsic(c) => format!("Tap {} for {{{}}}", self.name(*source), COLORS[*c as usize]),
                ManaAbility::Printed { card, ability } => {
                    format!("{}: {}", self.name(*source), self.ability_text(*card, *ability))
                }
            },
            Response::Target(t) => format!("Target {}", self.target(t)),
            Response::Spend(c) if *c < 6 => format!("Spend {{{}}}", COLORS[*c as usize]),
            Response::Delve(card) => format!("Delve: exile {}", self.name(*card)),
            Response::Convoke { creature, color } => match color {
                Some(k) => format!("Convoke: tap {} for {{{}}}", self.name(*creature), COLORS[*k as usize]),
                None => format!("Convoke: tap {} for {{1}}", self.name(*creature)),
            },
            // A particular unit of mana: restricted (106.6), or from a particular kind of source
            // (106.3, when a card in the game looks at sources).
            Response::Spend(c) => {
                let units = g.mana_units(g.pending().map_or(PlayerId(0), |p| p.decider));
                match units.get(usize::from(*c - 6)) {
                    Some((color, true, _)) => format!("Spend restricted {{{}}}", COLORS[*color as usize]),
                    Some((color, false, Some(from))) => {
                        format!("Spend {{{}}} from {}", COLORS[*color as usize], self.name_now(g, *from))
                    }
                    Some((color, false, None)) => format!("Spend {{{}}}", COLORS[*color as usize]),
                    None => "Spend mana".into(),
                }
            }
            Response::PayPart(i) => match g.decision_context() {
                Some(DecisionContext::Pay { parts, .. }) => parts
                    .iter()
                    .find(|(k, _)| k == i)
                    .map_or_else(|| format!("Pay cost part {}", i + 1), |(_, p)| part_text(p)),
                _ => format!("Pay cost part {}", i + 1),
            },
            Response::Attack { attacker, defender } => {
                format!("{} attacks Player {}", self.name(*attacker), defender.0 + 1)
            }
            Response::AttackPlaneswalker { attacker, planeswalker } => {
                format!("{} attacks {}", self.name(*attacker), self.name(*planeswalker))
            }
            Response::Block { blocker, attacker } => format!("{} blocks {}", self.name(*blocker), self.name(*attacker)),
            Response::Number(n) => match kind {
                DecisionKind::ChooseNumber { reason: Reason::ManaColor { colors }, .. } => {
                    format!("{{{}}}", COLORS[colors[*n as usize] as usize])
                }
                DecisionKind::ChooseNumber { reason: Reason::ChooseColor, .. } => {
                    ["White", "Blue", "Black", "Red", "Green"].get(*n as usize).unwrap_or(&"?").to_string()
                }
                DecisionKind::ChooseNumber { reason: Reason::CardName { cards }, .. } => {
                    cards.get(*n as usize).and_then(|c| g.db().get(*c)).map_or("?".into(), |d| d.name.clone())
                }
                DecisionKind::ChooseNumber { reason: Reason::CounterKind { kinds }, .. } => {
                    kinds.get(*n as usize).cloned().unwrap_or_default()
                }
                DecisionKind::ChooseNumber { reason: Reason::CostChoice { costs }, .. } => {
                    costs.get(*n as usize).map_or("?".into(), |c| format!("Pay {}", cost_text(c)))
                }
                // 702.33c
                DecisionKind::ChooseNumber { reason: Reason::Kicker, max, .. } if *max > 1 => match n {
                    0 => "Not kicked".into(),
                    1 => "Kicked once".into(),
                    n => format!("Kicked {n} times"),
                },
                DecisionKind::ChooseNumber { reason: Reason::CreatureType, .. } => {
                    g.db().creature_types().get(*n as usize).cloned().unwrap_or_default()
                }
                DecisionKind::ChooseNumber { reason: Reason::TriggerEvent { objects: sources }, .. }
                | DecisionKind::ChooseNumber { reason: Reason::Replacement { sources }, .. } => {
                    // An object named more than once (an event with no object of its own names the
                    // ability's source; one source has two effects): which one, by place. (What each
                    // event was, "Player 2 loses 1 life", isn't passed by the kernel yet.)
                    let s = sources.get(*n as usize);
                    let name = s.map_or("?".into(), |s| self.name(*s));
                    match s {
                        Some(s) if sources.iter().filter(|x| *x == s).count() > 1 => {
                            let k = sources[..*n as usize].iter().filter(|x| *x == s).count() + 1;
                            format!("{name} ({k})")
                        }
                        _ => name,
                    }
                }
                // 603.3b: the source and the ability (two triggers of one source differ).
                DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { sources, abilities }, .. } => {
                    match (sources.get(*n as usize), abilities.get(*n as usize)) {
                        (Some(s), Some((card, a, origin))) => {
                            format!("{}: {}", self.name(*s), self.trigger_text(*card, *a, origin.as_ref()))
                        }
                        _ => "?".into(),
                    }
                }
                DecisionKind::ChooseNumber { reason: Reason::ChangeTarget { targets }, .. } => {
                    targets.get(*n as usize).map_or_else(|| "?".into(), |t| self.target(t))
                }
                // 700.2: a mode in the card's own words (its Oracle text's bullets, in order).
                DecisionKind::ChooseNumber { reason: Reason::Mode, .. } => {
                    let (bullets, any, _) = self.mode_info(g);
                    if any {
                        let chosen: Vec<String> =
                            (0..bullets.len()).filter(|i| n & (1 << i) != 0).map(|i| bullets[i].clone()).collect();
                        // 700.2b: "choose up to N": a triggered ability may choose none.
                        if *n == 0 {
                            "No mode".into()
                        } else if chosen.is_empty() {
                            format!("Modes {n}")
                        } else {
                            chosen.join(" + ")
                        }
                    } else {
                        bullets.get(*n as usize - 1).map_or_else(|| format!("Mode {n}"), |b| b.clone())
                    }
                }
                // 601.2b: how it's cast: for its mana cost, or an alternative cost (flashback, …).
                DecisionKind::ChooseNumber { reason: Reason::CastingCost, .. } => match g.decision_context() {
                    Some(DecisionContext::Cast { card, ways, faces, labels, .. }) => {
                        let def = g.db().get(card);
                        // 601.2f: what this way costs now (Henzie's blitz reduction included).
                        let now = g.way_costs().get(*n as usize).map(mana_text);
                        let label = labels.get(*n as usize).copied().flatten();
                        let printed = def.and_then(|d| d.mana_cost.as_ref().map(mana_text)).unwrap_or_default();
                        let adventure = def.and_then(|d| d.adventure.as_ref());
                        match ways.get(*n as usize) {
                            Some((Some(c), _))
                                if faces.get(*n as usize) == Some(&tcg_kernel::CastFace::Adventure)
                                    && let Some(a) = adventure =>
                            {
                                format!("Cast its Adventure, {}, for {}", a.name, cost_text(c))
                            }
                            Some((Some(c), _)) if faces.get(*n as usize) == Some(&tcg_kernel::CastFace::Prototype) => {
                                format!("Cast it prototyped for {}", cost_text(c))
                            }
                            Some((Some(c), _)) if faces.get(*n as usize) == Some(&tcg_kernel::CastFace::Bestow) => {
                                format!("Cast it bestowed for {}", cost_text(c))
                            }
                            Some((None, _)) => match now {
                                Some(m) if m != printed => format!("Cast it for its mana cost, now {m}"),
                                _ => format!("Cast it for its mana cost {printed}"),
                            },
                            Some((Some(c), true)) => format!("Flashback: {} (then exile it)", cost_text(c)),
                            // A named alternative cost: "Cast it with blitz for {4}{G}{G}".
                            Some((Some(c), false)) => match (label, now) {
                                (Some(l), Some(m)) if c.parts.is_empty() => format!("Cast it with {l} for {m}"),
                                (Some(l), _) => format!("Cast it with {l} for {}", cost_text(c)),
                                (None, Some(m)) if c.parts.is_empty() => format!("Cast it for {m} instead"),
                                (None, _) => format!("Cast it for {} instead", cost_text(c)),
                            },
                            None => format!("Way {}", n + 1),
                        }
                    }
                    _ => format!("Way {}", n + 1),
                },
                DecisionKind::ChooseNumber { reason: Reason::CombatDamageTo(_) | Reason::Divide(_), .. } => {
                    format!("{n} damage")
                }
                DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. } => format!("X = {n}"),
                // Options in words (`choose-number :options`): "Two charge counters".
                DecisionKind::ChooseNumber { reason: Reason::Options { labels }, .. } => {
                    labels.get(*n as usize).map_or_else(|| n.to_string(), |l| capitalized(l))
                }
                DecisionKind::ChooseNumber { reason: Reason::PermanentType, .. } => {
                    ["Artifact", "Battle", "Creature", "Enchantment", "Land", "Planeswalker"]
                        .get(*n as usize)
                        .map_or_else(|| n.to_string(), |t| (*t).to_string())
                }
                _ => n.to_string(),
            },
        }
    }

    pub(super) fn kind_text(&self, g: &Game, kind: &DecisionKind) -> String {
        // What the choice is for: the spell or ability resolving (the top of the stack), or the
        // one being cast or activated (for its cost).
        let resolving = g.stack_top().map(|o| self.name(o).trim_end_matches(" (ability)").to_string());
        let casting = match g.decision_context() {
            Some(DecisionContext::Cast { card, .. }) => g.db().get(card).map(|d| d.name.clone()),
            _ => None,
        };
        // A cost names what it's for (a mana ability's cost isn't on the stack).
        let paying_for = match g.decision_context() {
            Some(DecisionContext::Pay { source: Some(o), .. }) => {
                Some(self.name_now(g, o).trim_end_matches(" (ability)").to_string())
            }
            _ => None,
        };
        let resolving = if matches!(kind, DecisionKind::Pay { .. } | DecisionKind::ManaAbilities)
            || matches!(kind, DecisionKind::ChooseObject { reason: Reason::Cost | Reason::CounterCost { .. }, .. })
        {
            paying_for.or(resolving)
        } else {
            resolving
        };
        let reason = |r: &Reason| -> String {
            match r {
                Reason::StartingPlayer => "Who plays first?".into(),
                Reason::Mulligan => "Take a mulligan?".into(),
                Reason::MulliganBottom => "Put a card on the bottom of your library".into(),
                Reason::OpeningHand(o) => format!("Reveal {} from your opening hand?", self.name_now(g, *o)),
                Reason::AsThoughUnblocked(o) => {
                    format!("Have {} assign its combat damage as though it weren't blocked?", self.name_now(g, *o))
                }
                Reason::Exert(o) => {
                    format!(
                        "Exert {} as it attacks? (It won't untap during your next untap step.)",
                        self.name_now(g, *o)
                    )
                }
                Reason::DiscardToHandSize => "Discard down to your maximum hand size".into(),
                Reason::CommandZone(o) => format!("Put {} into the command zone?", self.name_now(g, *o)),
                Reason::CombatDamageTo(o) => format!("Combat damage to {}", self.name(*o)),
                Reason::Effect => resolving.as_ref().map_or_else(|| "Choose".into(), |n| format!("{n}: choose")),
                // What is then done with them: "Careful Study: discard".
                Reason::For(p) => {
                    let v = purpose_verb(*p);
                    resolving.as_ref().map_or_else(|| capitalized(v), |n| format!("{n}: {v}"))
                }
                Reason::Cost => resolving
                    .as_ref()
                    .or(casting.as_ref())
                    .map_or_else(|| "Choose for the cost".into(), |n| format!("{n}: choose for its cost")),
                Reason::May => resolving.as_ref().map_or_else(|| "You may".into(), |n| format!("{n}: you may")),
                Reason::ManaColor { .. } => "Choose a color of mana".into(),
                Reason::Replacement { .. } => "Which replacement effect applies first?".into(),
                Reason::TriggerEvent { .. } => "Which of these did the ability trigger for?".into(),
                Reason::Prevent { source, .. } => format!("How much damage from {} to prevent?", self.name(*source)),
                Reason::TriggerOrder { .. } => "Which triggered ability goes on the stack next?".into(),
                Reason::Order { bottom } => {
                    let what = match bottom {
                        Some(false) => "put on top of the library",
                        Some(true) => "put on the bottom of the library",
                        None => "choose in order",
                    };
                    resolving.as_ref().map_or_else(|| format!("Cards to {what}"), |n| format!("{n}: cards to {what}"))
                }
                Reason::ChooseX => "Choose X".into(),
                Reason::ChooseColor => "Choose a color".into(),
                Reason::CardName { .. } => "Choose a card name".into(),
                Reason::CreatureType => "Choose a creature type".into(),
                Reason::PermanentType => "Choose a permanent type".into(),
                Reason::Mode => {
                    casting.as_ref().map_or_else(|| "Choose a mode".into(), |n| format!("{n}: choose a mode"))
                }
                Reason::CastingCost => {
                    casting.as_ref().map_or_else(|| "How to cast it".into(), |n| format!("How to cast {n}"))
                }
                Reason::CostChoice { .. } => "Which cost?".into(),
                Reason::CounterAmount { object, kind } => {
                    format!("How many {kind} counters of {}?", self.name(*object))
                }
                Reason::CounterCost { .. } => resolving.as_ref().or(casting.as_ref()).map_or_else(
                    || "Remove a counter for the cost".into(),
                    |n| format!("{n}: remove a counter for its cost"),
                ),
                Reason::CounterKind { .. } => "Which kind of counter?".into(),
                // What the resolving ability chooses among ("Inspirit, Flagship Vessel: choose").
                Reason::Options { .. } => {
                    resolving.as_ref().map_or_else(|| "Choose".into(), |n| format!("{n}: choose"))
                }
                Reason::Kicker => {
                    casting.as_ref().map_or_else(|| "Pay the kicker cost?".into(), |n| format!("Kick {n}?"))
                }
                Reason::OptionalCost(l) => {
                    casting.as_ref().map_or_else(|| format!("Pay {l}?"), |n| format!("Pay {l} for {n}?"))
                }
                Reason::ChangeTarget { .. } => "Which target is changed?".into(),
                Reason::LegendRule => "Legend rule: keep which one?".into(),
                Reason::Divide(t) => format!("Divide: how much to {}", self.target(t)),
            }
        };
        match kind {
            DecisionKind::ChoosePlayer { reason: r, .. } | DecisionKind::YesNo { reason: r } => reason(r),
            DecisionKind::ChooseObject { reason: r, remaining, .. } => format!("{} ({remaining} left)", reason(r)),
            DecisionKind::ChooseNumber { reason: r, .. } => reason(r),
            DecisionKind::ChooseTarget { slot, .. } => format!("Choose target {}", slot + 1),
            DecisionKind::Attacking { remaining, .. } => {
                format!("A creature enters attacking: which player or planeswalker does it attack? ({remaining} left)")
            }
            DecisionKind::ManaAbilities => "Activate mana abilities, then Done".into(),
            DecisionKind::Pay { generic, colored, parts } => {
                let mut mana = String::new();
                if *generic > 0 {
                    let _ = write!(mana, "{{{generic}}}");
                }
                for (i, n) in colored.iter().enumerate() {
                    for _ in 0..*n {
                        let _ = write!(mana, "{{{}}}", COLORS[i]);
                    }
                }
                let who = resolving.as_ref().map_or(String::new(), |n| format!("{n}: "));
                match (mana.is_empty(), *parts) {
                    (false, 0) => format!("{who}pay {mana}"),
                    (false, k) => format!("{who}pay {mana} and {k} more part{}", plural(k)),
                    (true, k) => format!("{who}pay the rest of the cost ({k} part{})", plural(k)),
                }
            }
            DecisionKind::Priority => "Priority".into(),
            DecisionKind::Declare(DeclareKind::Attackers) => "Declare attackers".into(),
            DecisionKind::Declare(DeclareKind::Blockers) => "Declare blockers".into(),
        }
    }
}

/// A greyed-out card's reason, for the player.
pub(super) fn unplayable_text(u: Unplayable) -> &'static str {
    match u {
        Unplayable::Unsupported => "The engine can't play this card yet",
        Unplayable::Land => "Lands are played, not cast",
        Unplayable::SorceryTiming => "Only in your own main phase (sorcery speed)",
        Unplayable::StackNotEmpty => "Only while the stack is empty (sorcery speed)",
        Unplayable::CantCast => "An effect stops you from casting it",
        Unplayable::NoTargets => "No legal target for it",
        Unplayable::CantPay => "You can't pay its cost",
        Unplayable::LandPlayed => "You already played a land this turn",
        Unplayable::CantPlayLand => "An effect stops you from playing it",
        Unplayable::NotYourTurn => "Lands are played only on your turn",
        Unplayable::NotMainPhase => "Lands are played only in your main phase",
        Unplayable::LandStackNotEmpty => "Lands are played only while the stack is empty",
    }
}

/// `{X}{2}{G}{G}`.
pub(super) fn mana_text(m: &tcg_ir::ManaCost) -> String {
    let mut s = "{X}".repeat(m.x as usize);
    if m.generic > 0 || m.mana_value() == 0 {
        s.push_str(&format!("{{{}}}", m.generic));
    }
    s.push_str(&"{C}".repeat(m.colorless as usize));
    s.push_str(&"{S}".repeat(m.snow as usize));
    for (k, n) in m.colored.iter().enumerate() {
        s.push_str(&format!("{{{}}}", "WUBRG".chars().nth(k).unwrap_or('C')).repeat(*n as usize));
    }
    for (k, n) in m.phyrexian.iter().enumerate() {
        s.push_str(&format!("{{{}/P}}", "WUBRG".chars().nth(k).unwrap_or('C')).repeat(*n as usize));
    }
    let w = |c: u8| "WUBRG".chars().nth(c as usize).unwrap_or('C');
    for (k, &(a, b)) in tcg_ir::HYBRID_PAIRS.iter().enumerate() {
        s.push_str(&format!("{{{}/{}}}", w(a), w(b)).repeat(m.hybrid[k] as usize));
    }
    for (k, n) in m.twobrid.iter().enumerate() {
        s.push_str(&format!("{{2/{}}}", w(k as u8)).repeat(*n as usize));
    }
    s
}

/// A cost component in words ("Pay 2 life", "Sacrifice 1"). The objects it may use are chosen
/// next, from the options the engine offers.
pub(super) fn part_text(p: &tcg_ir::CostPart) -> String {
    use tcg_ir::CostPart::*;
    let n = |count: u32, what: &str| format!("{count} {what}{}", plural(count));
    match p {
        Tap => "{T}: tap it".into(),
        // 107.4f
        Phyrexian(c) => format!("Pay 2 life for {{{}/P}}", "WUBRG".chars().nth(*c as usize).unwrap_or('C')),
        Sacrifice { count, .. } => format!("Sacrifice {}", n(*count, "permanent")),
        Discard { count, .. } => format!("Discard {}", n(*count, "card")),
        ExileFrom { count, .. } => format!("Exile {}", n(*count, "card")),
        ExileX { .. } => "Exile X cards".into(),
        PayLife(k) => format!("Pay {k} life"),
        PayEnergy(_) => "Pay energy".into(),
        Loyalty(k) if *k >= 0 => format!("Put {k} loyalty counter{} on it", plural(*k as u32)),
        Loyalty(k) => format!("Remove {} loyalty counter{} from it", -k, plural(k.unsigned_abs())),
        LoyaltyMinusX => "Remove X loyalty counters from it".into(),
        RemoveCounters { kind, n: k } => format!("Remove {k} {kind} counter{}", plural(*k)),
        RemoveFrom { n: k, .. } => match **k {
            tcg_ir::Expr::Int(k) => format!("Remove {k} counter{}", plural(k as u32)),
            _ => "Remove X counters".into(),
        },
        Mill(k) => format!("Mill {}", n(*k, "card")),
        TapUntapped { count, .. } => format!("Tap {} untapped permanent{}", count, plural(*count)),
        // 701.59a
        CollectEvidence(e) => match e {
            tcg_ir::Expr::Int(k) => format!("Collect evidence {k}"),
            _ => "Collect evidence".into(),
        },
        // 701.4a
        Behold { exile: false, .. } => "Behold".into(),
        Behold { exile: true, .. } => "Behold and exile".into(),
        // 702.167a
        Materials { min, max, .. } if min == max => format!("Exile {}", n(*min, "material")),
        Materials { min, .. } => format!("Exile {min} or more materials"),
        other => {
            let d = format!("{other:?}");
            d.split([' ', '{', '(']).next().unwrap_or("Pay").to_string()
        }
    }
}

/// A whole cost: mana, then the other components ("{6}{B}", "{0}, sacrifice 1 permanent").
pub(super) fn cost_text(c: &tcg_ir::Cost) -> String {
    let mut out: Vec<String> = c.mana.as_ref().map(mana_text).into_iter().collect();
    out.extend(c.parts.iter().map(|p| {
        let t = part_text(p);
        let mut ch = t.chars();
        ch.next().map_or(t.clone(), |f| f.to_lowercase().collect::<String>() + ch.as_str())
    }));
    if out.is_empty() { "nothing".into() } else { out.join(", ") }
}

/// What the token art table is keyed by (cards/token-images.tsv, scripts/scryfall-token-images.py):
/// the name, the type line's words (lower case, sorted), "P/T" or "-", the colors as W U B R G.
pub(super) fn token_key(c: &Chars) -> String {
    let mut words: Vec<String> = c
        .supertypes
        .iter()
        .map(|t| t.name().to_lowercase())
        .chain(c.types.iter().map(|t| t.name().to_lowercase()))
        .chain(c.subtypes.iter().flat_map(|s| s.split_whitespace().map(str::to_lowercase).collect::<Vec<_>>()))
        .collect();
    words.sort();
    let pt = match (c.power, c.toughness) {
        (Some(p), Some(t)) => format!("{p}/{t}"),
        _ => "-".into(),
    };
    let colors: String =
        "WUBRG".chars().enumerate().filter(|(i, _)| c.colors & (1 << i) != 0).map(|(_, l)| l).collect();
    format!("{}|{}|{pt}|{colors}", c.name, words.join(" "))
}

/// The words for what is done with objects chosen (`Reason::For`): "discard", "sacrifice", "put
/// into your hand"…
pub(super) fn purpose_verb(p: tcg_ir::Purpose) -> &'static str {
    use tcg_ir::{Purpose, ZoneName};
    match p {
        Purpose::Discard => "discard",
        Purpose::Sacrifice => "sacrifice",
        Purpose::Destroy => "destroy",
        Purpose::Exile => "exile",
        Purpose::PutInto(ZoneName::Hand) => "put into the hand",
        Purpose::PutInto(ZoneName::Battlefield) => "put onto the battlefield",
        Purpose::PutInto(ZoneName::Graveyard) => "put into the graveyard",
        Purpose::PutInto(ZoneName::Library) => "put into the library",
        Purpose::PutInto(_) => "move",
        Purpose::Tap => "tap",
        Purpose::Untap => "untap",
        Purpose::Reveal => "reveal",
    }
}

pub(super) fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str())
}
