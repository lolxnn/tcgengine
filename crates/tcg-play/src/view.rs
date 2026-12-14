//! The state the page renders (JSON): players, zones, objects, cards, the pending decision and its
//! options, the debug view.

use super::*;

impl Session {
    pub(super) fn pool_json(&self) -> String {
        let mut o = String::from("{\"cards\":[");
        for (i, c) in self.pool.playable().iter().enumerate() {
            let d = self.pool.db.get(*c).expect("card");
            if i > 0 {
                o.push(',');
            }
            // For the deck builder: mana cost, mana value, colors (W U B R G), type line.
            let cost = d.mana_cost.as_ref().map_or(String::new(), mana_text);
            let colors: String = (0..5)
                .filter(|&k| {
                    d.colors.contains(&(k as u8)) || d.mana_cost.is_some_and(|m| m.color_bits() & (1 << k) != 0)
                })
                .map(|k| "WUBRG".chars().nth(k).unwrap_or('C'))
                .collect();
            let types = [
                d.supertypes.iter().map(|t| format!("{t:?}")).collect::<Vec<_>>().join(" "),
                d.types.iter().map(|t| format!("{t:?}")).collect::<Vec<_>>().join(" "),
            ]
            .join(" ")
            .trim()
            .to_string();
            let _ = write!(
                o,
                "{{\"name\":{},\"img\":{},\"text\":{},\"land\":{},\"cost\":{},\"mv\":{},\"colors\":{},\"types\":{},\"subtypes\":{},\"pt\":{},\"commander\":{},\"identity\":{}}}",
                esc(&d.name),
                esc(self.pool.image.get(&d.name).map_or("", String::as_str)),
                esc(self.pool.text.get(&d.name).map_or("", String::as_str)),
                d.has_type(CardType::Land),
                esc(&cost),
                d.mana_cost.map_or(0, |m| m.mana_value()),
                esc(&colors),
                esc(&types),
                esc(&d.subtypes.join(" ")),
                match (d.power, d.toughness) {
                    (Some(p), Some(t)) => esc(&format!("{p}/{t}")),
                    _ => "null".into(),
                },
                // 903.3, 903.4
                self.pool.db.can_be_commander(*c),
                esc(&(0..5)
                    .filter(|k| self.pool.db.color_identity(*c) & (1 << k) != 0)
                    .map(|k| "WUBRG".chars().nth(k).unwrap_or('C'))
                    .collect::<String>())
            );
        }
        o.push_str("]}");
        o
    }

    /// The engine panel: the continuation stack (top first), the events since the mark grouped
    /// by batch with their envelopes (id, lineage, cause; arch: engine.events.envelope), and the state hash.
    /// Omniscient by design: it is a debugger.
    pub(super) fn debug_json(&self) -> Result<String, String> {
        let g = self.game()?;
        let short = |t: &str, n: usize| -> String {
            let t: String = t.chars().filter(|c| *c != '\n').collect();
            if t.chars().count() > n { format!("{}…", t.chars().take(n).collect::<String>()) } else { t }
        };
        let frames: Vec<String> = g
            .debug_frames()
            .iter()
            .rev()
            .map(|f| {
                let name: String = f.chars().take_while(|c| c.is_alphanumeric()).collect();
                format!("{{\"name\":{},\"detail\":{}}}", esc(&name), esc(&short(f, 600)))
            })
            .collect();
        let log = g.log();
        // The mark counts events visible to everyone; the log has them all, so map by event id.
        let seen = g.events(Audience::Omniscient).len();
        let from =
            log.len().saturating_sub(seen.saturating_sub(self.mark.min(seen))).max(log.len().saturating_sub(400));
        let mut batches: Vec<(String, Vec<String>)> = Vec::new();
        for e in &log[from..] {
            let env = &e.env;
            let batch = format!("{:?}", env.batch);
            let text = self.event_text(&env.event);
            let raw = format!("{:?}", env.event);
            let ev = format!(
                "{{\"id\":{},\"lineage\":{},\"cause\":{},\"text\":{},\"raw\":{},\"private\":{}}}",
                esc(&digits(&format!("{:?}", env.id))),
                esc(&digits(&format!("{:?}", env.lineage))),
                esc(&format!("{:?}", env.cause)),
                esc(&if text.is_empty() { raw.split([' ', '{', '(']).next().unwrap_or("").to_string() } else { text }),
                esc(&short(&raw, 300)),
                !matches!(e.visibility, Visibility::Public)
            );
            match batches.last_mut() {
                Some((b, list)) if *b == batch => list.push(ev),
                _ => batches.push((batch, vec![ev])),
            }
        }
        let batches: Vec<String> = batches
            .iter()
            .map(|(b, l)| format!("{{\"batch\":{},\"events\":[{}]}}", esc(&digits(b)), l.join(",")))
            .collect();
        Ok(format!(
            "{{\"frames\":[{}],\"batches\":[{}],\"hash\":{},\"events\":{},\"answers\":{},\"nodes\":{},\"snapshots\":{}}}",
            frames.join(","),
            batches.join(","),
            esc(&g.state_hash().to_string()),
            log.len(),
            self.answers.len(),
            self.nodes.len(),
            self.snapshots.len()
        ))
    }

    /// One object: the printed card and the projected characteristics (613), as debug text.
    pub(super) fn inspect(&self, id: &str) -> Result<String, String> {
        let g = self.game()?;
        let obj = self.names.keys().copied().find(|&o| oid(o) == id).ok_or("unknown object")?;
        let v = g.view(Audience::Omniscient);
        let ov = v
            .battlefield
            .iter()
            .chain(&v.stack)
            .chain(&v.exile)
            .chain(v.players.iter().flat_map(|p| p.hand.iter().chain(&p.graveyard)))
            .find(|o| o.id == obj)
            .ok_or("not in a visible zone")?;
        let printed = ov.card.and_then(|c| self.pool.db.get(c)).map_or(String::new(), |d| format!("{d:#?}"));
        let projected = g.chars(obj).map_or("(no characteristics)".into(), |c| format!("{c:#?}"));
        Ok(format!(
            "{{\"name\":{},\"printed\":{},\"projected\":{},\"view\":{}}}",
            esc(&self.name(obj)),
            esc(&printed.chars().take(6000).collect::<String>()),
            esc(&projected.chars().take(6000).collect::<String>()),
            esc(&format!("{ov:#?}"))
        ))
    }

    pub(super) fn obj_json(&self, g: &Game, o: &ObjectView, targets: &BTreeMap<ObjectId, Vec<String>>) -> String {
        let name = self.obj_name(g, o);
        let card_name = o.card.and_then(|c| self.pool.db.get(c)).map(|d| d.name.clone());
        // The face shown now (a transformed permanent has its back face's name, 712.6d), else the
        // card's own image.
        // A token (or an ability of one, which has its source's characteristics): Scryfall's art for
        // a token like it (same name, type line, P/T and colors); for a token with no abilities,
        // else a printing of it with no rules text ("|vanilla": scripts/scryfall-token-images.py);
        // else, a copy of a card, that card's.
        let token_art = g.chars(o.id).filter(|_| o.token || o.ability).and_then(|c| {
            let key = token_key(&c);
            self.pool
                .tokens
                .get(&key)
                .or_else(|| c.abilities.is_empty().then(|| self.pool.tokens.get(&format!("{key}|vanilla"))).flatten())
        });
        let img = token_art
            .or_else(|| g.chars(o.id).filter(|_| o.card.is_some()).and_then(|c| self.pool.image.get(&c.name)))
            .or_else(|| card_name.as_ref().and_then(|n| self.pool.image.get(n)))
            .cloned()
            .unwrap_or_default();
        let text = card_name.as_ref().and_then(|n| self.pool.text.get(n)).cloned().unwrap_or_default();
        let types = g
            .chars(o.id)
            .filter(|_| o.card.is_some())
            .map(|c| {
                let mut t: Vec<String> = c.types.iter().map(|t| t.name().to_string()).collect();
                t.extend(c.subtypes.iter().cloned());
                t.join(" ")
            })
            .unwrap_or_default();
        let counters: Vec<String> = o.counters.iter().map(|(k, n)| format!("[{},{n}]", esc(k))).collect();
        format!(
            "{{\"id\":{},\"key\":{},\"name\":{},\"img\":{},\"text\":{},\"types\":{},\"tapped\":{},\"damage\":{},\"power\":{},\"toughness\":{},\"controller\":{},\"counters\":[{}],\"attached\":{},\"token\":{},\"ability\":{},\"attacking\":{},\"attacks\":{},\"blocking\":[{}],\"targets\":[{}]}}",
            esc(&oid(o.id)),
            // A stable key: the card's instance; an ability's (none) falls back to its id.
            if o.ability { esc(&format!("a{}", oid(o.id))) } else { o.key.to_string() },
            name.map_or("null".into(), |n| esc(&n)),
            esc(&img),
            esc(&text),
            esc(&types),
            o.tapped,
            o.damage,
            o.power.map_or("null".into(), |p| p.to_string()),
            o.toughness.map_or("null".into(), |t| t.to_string()),
            o.controller.0,
            counters.join(","),
            // An Aura on a player: "p0"/"p1" (the page shows it as a permanent of its own).
            o.attached
                .map(|a| esc(&oid(a)))
                .or_else(|| o.attached_player.map(|p| esc(&format!("p{}", p.0))))
                .unwrap_or_else(|| "null".into()),
            o.token,
            o.ability,
            o.attacking,
            // 508.1b: what it attacks: the planeswalker, else the player ("pN").
            o.attacks_planeswalker
                .map(|pw| esc(&oid(pw)))
                .or_else(|| o.attacks.map(|p| esc(&format!("p{}", p.0))))
                .unwrap_or_else(|| "null".into()),
            o.blocking.iter().map(|b| esc(&oid(*b))).collect::<Vec<_>>().join(","),
            targets.get(&o.id).map_or(String::new(), |t| t.iter().map(|x| esc(x)).collect::<Vec<_>>().join(",")),
        )
    }

    /// A card the board doesn't show, for a choice among cards: what it is now (its current
    /// characteristics), with its image and Oracle text.
    /// What a decision that the page shows as a dialog needs, or `null`: arranging cards in
    /// order (401.4), choosing modes (700.2), ordering triggered abilities (603.3b).
    fn frame_json(&self, g: &Game, kind: &DecisionKind) -> String {
        // A choice made where its subject is (arch: web.decisions): on the table, no dialog.
        if self.select_json(g, kind) != "null" || !self.about_on_table(g, kind).is_empty() {
            return "null".into();
        }
        let body = self.frame_body(g, kind);
        if body == "null" {
            return body;
        }
        // Every dialog's header: what the choice is part of, and its source.
        let (context, source) = self.frame_context(g, kind);
        format!("{{\"context\":{},\"source\":{},{}", esc(&context), esc(&source), &body[1..])
    }

    /// Whether `o` is shown on the table to the decider: a permanent, a spell or ability on the
    /// stack, a card in the command zone, or a card in the decider's own hand (arch: web.decisions).
    fn on_table(&self, g: &Game, o: ObjectId) -> bool {
        let decider = g.pending().map_or(PlayerId(0), |p| p.decider);
        let v = g.view(Audience::Player(decider));
        v.battlefield.iter().chain(&v.stack).chain(&v.command).any(|x| x.id == o)
            || v.players[decider.0 as usize].hand.iter().any(|x| x.id == o && x.card.is_some())
    }

    /// A choice of objects all shown on the table is made there (arch: web.decisions): how many, whether
    /// fewer may be chosen, the order's place for an arrangement (401.4), the prompt. `null`
    /// otherwise (a dialog: cards in a library, a graveyard, exile; counters for a cost).
    fn select_json(&self, g: &Game, kind: &DecisionKind) -> String {
        let DecisionKind::ChooseObject { reason, from, remaining, can_stop } = kind else { return "null".into() };
        if matches!(reason, Reason::CounterCost { .. }) || from.is_empty() || !from.iter().all(|&o| self.on_table(g, o))
        {
            return "null".into();
        }
        let (prompt, place) = match reason {
            Reason::Order { bottom } => (
                match bottom {
                    Some(false) => "Choose their order: the first one chosen ends on top".to_string(),
                    Some(true) => "Choose their order: the last one chosen ends at the very bottom".to_string(),
                    None => "Choose their order".to_string(),
                },
                match bottom {
                    Some(false) => "\"top\"",
                    Some(true) => "\"bottom\"",
                    None => "\"\"",
                },
            ),
            // 103.5: put on the bottom "in any order": the order chosen is theirs.
            Reason::MulliganBottom => (self.pick_prompt(g, reason, from, *remaining, *can_stop), "\"bottom\""),
            _ => (self.pick_prompt(g, reason, from, *remaining, *can_stop), "null"),
        };
        format!("{{\"count\":{remaining},\"upto\":{can_stop},\"place\":{place},\"prompt\":{}}}", esc(&prompt))
    }

    /// A yes or no about objects all shown on the table (keep this hand, exert this creature): they
    /// are outlined there and the answers are the decision box's buttons (arch: web.decisions).
    fn about_on_table(&self, g: &Game, kind: &DecisionKind) -> Vec<ObjectId> {
        let DecisionKind::YesNo { reason } = kind else { return Vec::new() };
        let decider = g.pending().map_or(PlayerId(0), |p| p.decider);
        let about: Vec<ObjectId> = match reason {
            Reason::Mulligan => {
                g.view(Audience::Player(decider)).players[decider.0 as usize].hand.iter().map(|o| o.id).collect()
            }
            Reason::Exert(o) | Reason::AsThoughUnblocked(o) | Reason::CommandZone(o) => vec![*o],
            _ => Vec::new(),
        };
        if !about.is_empty() && about.iter().all(|&o| self.on_table(g, o)) { about } else { Vec::new() }
    }

    /// What a dialog's choice is part of ("Resolving", "Casting", "Paying for", …) and the name
    /// of the spell or ability it's for.
    fn frame_context(&self, g: &Game, kind: &DecisionKind) -> (String, String) {
        let clean = |s: String| s.trim_end_matches(" (ability)").to_string();
        let casting = match g.decision_context() {
            Some(DecisionContext::Cast { card, .. }) => g.db().get(card).map(|d| d.name.clone()),
            _ => None,
        };
        let paying = match g.decision_context() {
            Some(DecisionContext::Pay { source: Some(o), .. }) => Some(clean(self.name_now(g, o))),
            _ => None,
        };
        let resolving = g.stack_top().map(|o| clean(self.name(o)));
        let reason = match kind {
            DecisionKind::ChooseObject { reason, .. }
            | DecisionKind::ChooseNumber { reason, .. }
            | DecisionKind::ChoosePlayer { reason, .. }
            | DecisionKind::YesNo { reason } => Some(reason),
            _ => None,
        };
        match reason {
            Some(Reason::StartingPlayer | Reason::Mulligan | Reason::MulliganBottom | Reason::OpeningHand(_)) => {
                ("Starting the game".into(), String::new())
            }
            Some(Reason::DiscardToHandSize) => ("Cleanup".into(), String::new()),
            Some(Reason::TriggerOrder { .. }) => ("Triggered abilities".into(), String::new()),
            Some(Reason::LegendRule) => ("Legend rule".into(), String::new()),
            Some(Reason::CombatDamageTo(_) | Reason::AsThoughUnblocked(_)) => ("Combat damage".into(), String::new()),
            Some(Reason::Exert(_)) => ("Declaring attackers".into(), String::new()),
            Some(Reason::Cost | Reason::CounterCost { .. }) => {
                ("Paying for".into(), paying.or(casting).or(resolving).unwrap_or_default())
            }
            _ if casting.is_some() => ("Casting".into(), casting.unwrap_or_default()),
            _ => match resolving {
                Some(r) => ("Resolving".into(), r),
                None => (String::new(), String::new()),
            },
        }
    }

    fn frame_body(&self, g: &Game, kind: &DecisionKind) -> String {
        match kind {
            // 118.3: every counter the cost needs, in one dialog: the permanents' counters by kind.
            DecisionKind::ChooseObject { reason: Reason::CounterCost { one }, from, remaining, .. } => {
                let items: Vec<String> = from
                    .iter()
                    .map(|&o| format!("{{\"card\":{},\"kinds\":[{}]}}", self.card_json(g, o), self.kinds_json(g, o)))
                    .collect();
                format!("{{\"kind\":\"counters\",\"count\":{remaining},\"one\":{one},\"items\":[{}]}}", items.join(","))
            }
            // How many of each kind of an object's counters, in one dialog (asked one kind at a time).
            DecisionKind::ChooseNumber { reason: Reason::CounterAmount { object, kind }, .. } => format!(
                "{{\"kind\":\"amounts\",\"current\":{},\"card\":{},\"kinds\":[{}]}}",
                esc(kind),
                self.card_json(g, *object),
                self.kinds_json(g, *object)
            ),
            DecisionKind::ChooseObject { reason: Reason::Order { bottom }, remaining, can_stop, .. } => format!(
                "{{\"kind\":\"order\",\"place\":\"{}\",\"count\":{remaining},\"upto\":{can_stop}}}",
                match bottom {
                    Some(false) => "top",
                    Some(true) => "bottom",
                    None => "",
                }
            ),
            DecisionKind::ChooseNumber { reason: Reason::Mode, .. } => {
                let (modes, any, card) = self.mode_info(g);
                let name = card.and_then(|c| g.db().get(c)).map_or(String::new(), |d| d.name.clone());
                let img = self.pool.image.get(&name).cloned().unwrap_or_default();
                format!(
                    "{{\"kind\":\"modes\",\"any\":{any},\"name\":{},\"img\":{},\"modes\":[{}]}}",
                    esc(&name),
                    esc(&img),
                    modes.iter().map(|m| esc(m)).collect::<Vec<_>>().join(",")
                )
            }
            DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { sources, abilities }, .. } => {
                let items: Vec<String> = sources
                    .iter()
                    .zip(abilities)
                    .enumerate()
                    .map(|(n, (s, (card, a, origin)))| {
                        format!(
                            "{{\"num\":{n},\"source\":{},\"text\":{},\"card\":{}}}",
                            esc(&oid(*s)),
                            esc(&self.trigger_text(*card, *a, origin.as_ref())),
                            self.card_json(g, *s)
                        )
                    })
                    .collect();
                format!("{{\"kind\":\"triggers\",\"items\":[{}]}}", items.join(","))
            }
            // 609.3 and the choices like it: objects to choose, in a grid with a counter.
            DecisionKind::ChooseObject { reason, from, remaining, can_stop } => {
                let cards: Vec<String> = from.iter().map(|&o| self.card_json(g, o)).collect();
                format!(
                    "{{\"kind\":\"pick\",\"count\":{remaining},\"upto\":{can_stop},\"prompt\":{},\"cards\":[{}]}}",
                    esc(&self.pick_prompt(g, reason, from, *remaining, *can_stop)),
                    cards.join(",")
                )
            }
            // Yes or no, a number, a player, a color, a name: the options, with the cards they're
            // about.
            DecisionKind::YesNo { reason }
            | DecisionKind::ChooseNumber { reason, .. }
            | DecisionKind::ChoosePlayer { reason, .. } => {
                let decider = g.pending().map_or(PlayerId(0), |p| p.decider);
                let mut about: Vec<ObjectId> = match reason {
                    Reason::Mulligan => g.view(Audience::Player(decider)).players[decider.0 as usize]
                        .hand
                        .iter()
                        .map(|o| o.id)
                        .collect(),
                    Reason::OpeningHand(o)
                    | Reason::AsThoughUnblocked(o)
                    | Reason::Exert(o)
                    | Reason::CombatDamageTo(o)
                    | Reason::CommandZone(o) => vec![*o],
                    Reason::Replacement { sources } | Reason::TriggerEvent { objects: sources } => sources.clone(),
                    Reason::Prevent { source, .. } => vec![*source],
                    Reason::May
                    | Reason::Effect
                    | Reason::ChooseX
                    | Reason::CastingCost
                    | Reason::Kicker
                    | Reason::OptionalCost(_) => g.stack_top().into_iter().collect(),
                    _ => Vec::new(),
                };
                // Each card once: a replacement's sources and a batch's objects may name one object
                // twice (two of its effects, two of its events), and the page lists them by id (a
                // repeated key crashed ChoiceDialog in production, 2026-11-29).
                let mut seen = Vec::new();
                about.retain(|o| {
                    let new = !seen.contains(o);
                    seen.push(*o);
                    new
                });
                let cards: Vec<String> = about.iter().map(|&o| self.card_json(g, o)).collect();
                format!(
                    "{{\"kind\":\"options\",\"prompt\":{},\"cards\":[{}]}}",
                    esc(&self.kind_text(g, kind)),
                    cards.join(",")
                )
            }
            _ => "null".into(),
        }
    }

    /// "Select a card from your library", "Put 2 cards from your hand on the bottom of your
    /// library", "Choose up to 3 permanents": what a choice of objects asks, by its reason and
    /// where the objects are.
    fn pick_prompt(&self, g: &Game, reason: &Reason, from: &[ObjectId], n: u32, upto: bool) -> String {
        let decider = g.pending().map_or(PlayerId(0), |p| p.decider);
        let v = g.view(Audience::Omniscient);
        let zone = |o: ObjectId| -> (&'static str, Option<PlayerId>) {
            if v.battlefield.iter().any(|x| x.id == o) {
                return ("battlefield", None);
            }
            if v.stack.iter().any(|x| x.id == o) {
                return ("stack", None);
            }
            if v.exile.iter().any(|x| x.id == o) {
                return ("exile", None);
            }
            for (i, pl) in v.players.iter().enumerate() {
                if pl.hand.iter().any(|x| x.id == o) {
                    return ("hand", Some(PlayerId(i as u8)));
                }
                if pl.graveyard.iter().any(|x| x.id == o) {
                    return ("graveyard", Some(PlayerId(i as u8)));
                }
            }
            // Not in any zone the view lists: a library (its cards are hidden in views).
            ("library", g.chars(o).map(|c| c.controller))
        };
        let zones: Vec<(&str, Option<PlayerId>)> = from.iter().map(|&o| zone(o)).collect();
        let one_zone = zones.first().copied().filter(|z| zones.iter().all(|x| x == z));
        let noun = if one_zone.is_some_and(|z| z.0 == "battlefield") { "permanent" } else { "card" };
        // "Up to one" reads as "a card" (Skip offers none).
        let count = if upto && n > 1 {
            format!("up to {n} {noun}s")
        } else if n == 1 {
            format!("a {noun}")
        } else {
            format!("{n} {noun}s")
        };
        let whose = |p: Option<PlayerId>| match p {
            Some(p) if p == decider => "your".to_string(),
            Some(p) => format!("Player {}'s", p.0 + 1),
            None => "a".into(),
        };
        match reason {
            Reason::MulliganBottom => format!("Put {count} from your hand on the bottom of your library"),
            Reason::DiscardToHandSize => format!("Discard {count}"),
            Reason::Cost => format!("Choose {count} to pay the cost"),
            Reason::LegendRule => "Choose the legendary permanent to keep".into(),
            // "Discard 2 cards", "Sacrifice a permanent" (what the effect then does with them).
            Reason::For(p) => format!("{} {count}", super::labels::capitalized(super::labels::purpose_verb(*p))),
            _ => match one_zone {
                Some(("battlefield", _)) => format!("Choose {count}"),
                Some(("exile", _)) => format!("Choose {count} in exile"),
                Some(("stack", _)) => format!("Choose {count} on the stack"),
                Some((z, p)) => format!("Select {count} from {} {z}", whose(p)),
                None => format!("Choose {count}"),
            },
        }
    }

    pub(super) fn card_json(&self, g: &Game, id: ObjectId) -> String {
        let c = g.chars(id);
        let name = c.as_ref().map_or_else(|| self.name(id), |c| c.name.clone());
        let printed =
            c.as_ref().and_then(|c| self.pool.db.get(c.card)).map(|d| d.name.clone()).unwrap_or_else(|| name.clone());
        let img = self.pool.image.get(&name).or_else(|| self.pool.image.get(&printed)).cloned().unwrap_or_default();
        let text = self.pool.text.get(&printed).cloned().unwrap_or_default();
        let types = c.as_ref().map_or(String::new(), |c| {
            let mut t: Vec<String> = c.types.iter().map(|t| t.name().to_string()).collect();
            t.extend(c.subtypes.iter().cloned());
            t.join(" ")
        });
        format!(
            "{{\"id\":{},\"name\":{},\"img\":{},\"text\":{},\"types\":{},\"power\":{},\"toughness\":{},\"controller\":{}}}",
            esc(&oid(id)),
            esc(&name),
            esc(&img),
            esc(&text),
            esc(&types),
            c.as_ref().and_then(|c| c.power).map_or("null".into(), |p| p.to_string()),
            c.as_ref().and_then(|c| c.toughness).map_or("null".into(), |t| t.to_string()),
            c.as_ref().map_or("null".into(), |c| c.controller.0.to_string()),
        )
    }

    /// An object's counters, `[kind, n]` by kind in the order their choices are numbered.
    fn kinds_json(&self, g: &Game, o: ObjectId) -> String {
        let v = g.view(Audience::Omniscient);
        let mut kinds: Vec<(String, u32)> = v
            .battlefield
            .iter()
            .find(|x| x.id == o)
            .map(|x| x.counters.iter().filter(|c| c.1 > 0).cloned().collect())
            .unwrap_or_default();
        kinds.sort();
        kinds.iter().map(|(k, n)| format!("[{},{n}]", esc(k))).collect::<Vec<_>>().join(",")
    }

    /// A commander's name, by its physical card (public wherever it is, 903.3).
    fn commander_name(&self, g: &Game, key: u32) -> String {
        let v = g.view(Audience::Omniscient);
        v.battlefield
            .iter()
            .chain(&v.stack)
            .chain(&v.exile)
            .chain(&v.command)
            .chain(v.players.iter().flat_map(|p| p.hand.iter().chain(&p.graveyard)))
            .find(|x| x.key == key)
            .and_then(|x| x.card)
            .and_then(|c| g.db().get(c))
            .map_or_else(|| "commander".into(), |d| d.name.clone())
    }

    /// The state as an audience sees it: `all`, `p1`/`p2`, or (default) whoever decides now.
    pub fn state(&self, view: &str) -> Result<String, String> {
        trace::doing(|| {
            let g = self.game().ok();
            format!(
                "state: turn {:?} step {:?}, pending {}",
                g.map(|g| g.turn_number()),
                g.and_then(|g| g.step()),
                g.and_then(|g| g.pending())
                    .map_or(String::new(), |p| format!("{:?}", p.kind).chars().take(400).collect())
            )
        });
        let g = self.game()?;
        let audience = match view {
            "all" => Audience::Omniscient,
            // `pN`: player N's view (1-based, as the page names them), for any number of seats.
            v if v.len() > 1 && v.starts_with('p') && v[1..].parse::<u8>().is_ok_and(|n| n > 0) => {
                Audience::Player(PlayerId(v[1..].parse::<u8>().map_err(|_| "pN")? - 1))
            }
            // Online play: this player's own view, without another's decision.
            v if v.starts_with("seat") => {
                let p = v[4..].parse::<u8>().map_err(|_| "seatN")?;
                Audience::Player(PlayerId(p))
            }
            _ => g.pending().map_or(Audience::Omniscient, |p| Audience::Player(p.decider)),
        };
        let v = g.view(audience);
        let all_events = g.events(Audience::Omniscient);
        // 115.1: what each spell or ability targets (stack objects get new ids when they move).
        let mut targets: BTreeMap<ObjectId, Vec<String>> = BTreeMap::new();
        for e in &all_events {
            if let Event::BecameTarget { object, target, .. } = e {
                let t = match target {
                    TargetChoice::Object(o) => oid(*o),
                    TargetChoice::Player(p) => format!("p{}", p.0),
                };
                targets.entry(*object).or_default().push(t);
            }
        }
        let objs =
            |list: &[ObjectView]| list.iter().map(|o| self.obj_json(g, o, &targets)).collect::<Vec<_>>().join(",");
        let mut o = String::new();
        let _ = write!(
            o,
            "{{\"turn\":{},\"active\":{},\"step\":{},\"outcome\":{},\"daynight\":{},\"players\":[",
            v.turn,
            v.active.0,
            esc(&v.step.map_or(String::new(), |s| format!("{s:?}"))),
            v.outcome.map_or("null".into(), |x| esc(&format!("{x:?}"))),
            // 732.1: "day", "night", or null (neither).
            v.day_night.map_or("null".into(), |d| esc(if d == tcg_kernel::DayNight::Night { "night" } else { "day" }))
        );
        for (i, p) in v.players.iter().enumerate() {
            if i > 0 {
                o.push(',');
            }
            let pool: Vec<String> = g.pool(PlayerId(i as u8)).iter().map(u32::to_string).collect();
            // 106.6: restricted mana by color (W U B R G C), which `pool` leaves out: shown apart, as it
            // pays only what its source says.
            let mut only = [0u32; 6];
            for (c, restricted, _) in g.mana_units(PlayerId(i as u8)) {
                if restricted {
                    only[c as usize] += 1;
                }
            }
            let only: Vec<String> = only.iter().map(u32::to_string).collect();
            // The command zone's cards (commanders, emblems), and this player's commanders wherever they
            // are: [key, name, tax, [[player, combat damage dealt to them]…]] (903.8, 903.10a).
            let seat = PlayerId(i as u8);
            let command: Vec<ObjectView> = v.command.iter().filter(|x| x.controller == seat).cloned().collect();
            let commanders: Vec<String> = g
                .commanders()
                .into_iter()
                .filter(|c| c.owner == seat)
                .map(|c| {
                    let damage: Vec<String> = c.damage.iter().map(|(p, n)| format!("[{},{n}]", p.0)).collect();
                    let name = self.commander_name(g, c.key);
                    format!("[{},{},{},[{}]]", c.key, esc(&name), 2 * c.casts, damage.join(","))
                })
                .collect();
            let _ = write!(
                o,
                "{{\"life\":{},\"library\":{},\"lost\":{},\"pool\":[{}],\"restricted\":[{}],\"counters\":[{}],\"hand\":[{}],\"graveyard\":[{}],\"top\":[{}],\"blessed\":{},\"command\":[{}],\"commanders\":[{}]}}",
                p.life,
                p.library,
                p.lost,
                pool.join(","),
                only.join(","),
                p.counters.iter().map(|(k, n)| format!("[{},{n}]", esc(k))).collect::<Vec<_>>().join(","),
                objs(&p.hand),
                objs(&p.graveyard),
                objs(p.top.as_slice()),
                p.blessed,
                objs(&command),
                commanders.join(",")
            );
        }
        let _ = write!(
            o,
            "],\"battlefield\":[{}],\"stack\":[{}],\"exile\":[{}],",
            objs(&v.battlefield),
            objs(&v.stack),
            objs(&v.exile)
        );
        // Why each known card in a hand couldn't be played by its owner now: [text, rule].
        let why: Vec<String> = v
            .players
            .iter()
            .enumerate()
            .flat_map(|(i, p)| p.hand.iter().filter(|x| x.card.is_some()).map(move |x| (PlayerId(i as u8), x.id)))
            .filter_map(|(p, id)| {
                g.unplayable(p, id).map(|u| format!("{}:[{},\"{}\"]", esc(&oid(id)), esc(unplayable_text(u)), u.rule()))
            })
            .collect();
        // 601.2h: the mana still owed for the cost being paid.
        let owed = g.paying().map_or(String::new(), |(generic, colored)| {
            let mut c = if generic > 0 { format!("{{{generic}}}") } else { String::new() };
            for (k, n) in colored.iter().enumerate() {
                c.push_str(&format!("{{{}}}", COLORS[k]).repeat(*n as usize));
            }
            c
        });
        let _ = write!(o, "\"why\":{{{}}},\"owed\":{},", why.join(","), esc(&owed));
        match g.pending() {
            None => o.push_str("\"pending\":null,"),
            // What another player is choosing among isn't this player's to see.
            Some(p) if view.starts_with("seat") && audience != Audience::Player(p.decider) => {
                let _ = write!(
                    o,
                    "\"pending\":{{\"decider\":{},\"for\":{},\"kind\":\"\",\"type\":\"waiting\",\"cards\":[],\"from\":{{}},\"options\":[],\"frame\":null,\"select\":null,\"about\":[]}},",
                    p.decider.0, p.for_player.0
                );
            }
            Some(p) => {
                let mut legal = Vec::new();
                g.legal(&mut legal);
                let opts: Vec<String> = legal
                    .iter()
                    .enumerate()
                    .map(|(i, r)| {
                        let (cat, obj) = Self::option_meta(r);
                        // A number answer's value: the dialogs (modes, trigger order) map to it.
                        let num = match r {
                            Response::Number(n) => n.to_string(),
                            _ => "null".into(),
                        };
                        // What an attack or a block is aimed at (508.1b, 509.1a): the player
                        // ("pN") or planeswalker attacked, the attacker blocked. The page declares
                        // them by clicking the creature, then that.
                        let to = match r {
                            Response::Attack { defender, .. } => esc(&format!("p{}", defender.0)),
                            Response::AttackPlaneswalker { planeswalker, .. } => esc(&oid(*planeswalker)),
                            Response::Block { attacker, .. } => esc(&oid(*attacker)),
                            _ => "null".into(),
                        };
                        // (Whether auto-pay does it is the `marks` command's, asked once the answer is
                        // drawn: computed here, for every option of every view, it was 58% of the
                        // session's time, 2026-11-29, profiled.)
                        format!(
                            "{{\"i\":{i},\"label\":{},\"cat\":\"{cat}\",\"obj\":{obj},\"num\":{num},\"to\":{to},\"auto\":null}}",
                            esc(&self.label(g, &p.kind, r))
                        )
                    })
                    .collect();
                // Cards the options refer to that the board doesn't show (in a library, a
                // graveyard, exile, a hidden hand): the page offers them in a picker. The
                // decider may see them (they're choosing among them).
                let shown: Vec<ObjectId> = v
                    .battlefield
                    .iter()
                    .chain(&v.stack)
                    .chain(&v.command)
                    .chain(v.players.iter().flat_map(|pl| pl.hand.iter().filter(|x| x.card.is_some())))
                    .map(|x| x.id)
                    .collect();
                let mut cards: Vec<String> = Vec::new();
                for r in &legal {
                    let id = match r {
                        Response::Object(id)
                        | Response::Target(TargetChoice::Object(id))
                        | Response::Cast(id)
                        | Response::PlayLand(id)
                        | Response::PlayLandBack(id)
                        | Response::TurnFaceUp(id)
                        | Response::UnlockDoor { object: id, .. } => Some(id),
                        Response::Activate { source, .. } | Response::ActivateMana { source, .. } => Some(source),
                        _ => None,
                    };
                    if let Some(id) = id
                        && !shown.contains(id)
                        && !cards.iter().any(|c| c.contains(&format!("\"id\":{}", esc(&oid(*id)))))
                    {
                        cards.push(self.card_json(g, *id));
                    }
                }
                // Cards the decider may cast or play from outside their hand: the zone each is in and
                // what lets them (601.3), so the page can show them with the hand and say why.
                let mut from: Vec<String> = Vec::new();
                for r in &legal {
                    let (Response::Cast(id) | Response::PlayLand(id) | Response::PlayLandBack(id)) = r else {
                        continue;
                    };
                    let key = esc(&oid(*id));
                    if from.iter().any(|f| f.starts_with(&format!("{key}:"))) {
                        continue;
                    }
                    if let Some((zone, sources)) = g.play_from(p.decider, *id) {
                        let via: Vec<String> =
                            sources.iter().map(|s| esc(self.name_now(g, *s).trim_end_matches(" (ability)"))).collect();
                        // Its name too: a card exiled face down that the decider may play has none of
                        // its own there (708.2), and they see it (labels.rs `playable_name`).
                        from.push(format!(
                            "{key}:[{},[{}],{}]",
                            esc(&format!("{zone:?}").to_lowercase()),
                            via.join(","),
                            esc(&self.playable_name(g, *id))
                        ));
                    }
                }
                let _ = write!(
                    o,
                    "\"pending\":{{\"decider\":{},\"for\":{},\"kind\":{},\"type\":\"{}\",\"cards\":[{}],\"from\":{{{}}},\"options\":[{}],\"frame\":{},\"select\":{},\"about\":[{}]}},",
                    p.decider.0,
                    p.for_player.0,
                    esc(&self.kind_text(g, &p.kind)),
                    match p.kind {
                        DecisionKind::Priority => "priority",
                        DecisionKind::Declare(DeclareKind::Attackers) => "attackers",
                        DecisionKind::Declare(DeclareKind::Blockers) => "blockers",
                        DecisionKind::ManaAbilities => "mana",
                        DecisionKind::Pay { .. } => "pay",
                        DecisionKind::ChooseTarget { .. } | DecisionKind::Attacking { .. } => "target",
                        _ => "choose",
                    },
                    cards.join(","),
                    from.join(","),
                    opts.join(","),
                    self.frame_json(g, &p.kind),
                    self.select_json(g, &p.kind),
                    self.about_on_table(g, &p.kind).iter().map(|o| esc(&oid(*o))).collect::<Vec<_>>().join(",")
                );
            }
        }
        let log = self.log_lines(g, audience);
        let _ = write!(
            o,
            "\"log\":[{}],\"recent\":[{}],\"steps\":[{}],\"hits\":[{}],\"chance\":[{}],\"answers\":{},\"paying\":{}}}",
            log.join(","),
            self.recent(g, &all_events).join(","),
            // The steps begun since the mark, for the page to show what auto-pass went through.
            all_events
                .iter()
                .skip(self.mark.min(all_events.len()))
                .filter_map(|e| match e {
                    Event::StepBegan { step } => Some(format!("\"{step:?}\"")),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(","),
            // The combat damage since the mark, for the page to show who hit whom (510.2):
            // [source, target ("pN" for a player), amount].
            all_events
                .iter()
                .skip(self.mark.min(all_events.len()))
                .filter_map(|e| match e {
                    Event::Damage { source, to, amount, combat: true, .. } => Some(format!(
                        "[{},{},{amount}]",
                        esc(&oid(*source)),
                        esc(&match to {
                            DamageTarget::Player(p) => format!("p{}", p.0),
                            DamageTarget::Object(o) => oid(*o),
                        })
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(","),
            // What chance decided since the mark (103.1 who chooses who goes first, and who does;
            // 706 dice; 705 coins), for the page to show it happen on the table.
            all_events
                .iter()
                .skip(self.mark.min(all_events.len()))
                .filter_map(|e| match e {
                    Event::ChooserDetermined { player } =>
                        Some(format!("{{\"kind\":\"chooser\",\"player\":{}}}", player.0)),
                    Event::StartingPlayer { player } => Some(format!("{{\"kind\":\"first\",\"player\":{}}}", player.0)),
                    Event::DieRoll { player, sides, result: Some(r) } => {
                        Some(format!("{{\"kind\":\"die\",\"player\":{},\"sides\":{sides},\"result\":{r}}}", player.0))
                    }
                    Event::CoinFlip { player, won: Some(w) } => {
                        Some(format!("{{\"kind\":\"coin\",\"player\":{},\"won\":{w}}}", player.0))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join(","),
            self.answers.len(),
            g.paying().is_some()
        );
        Ok(o)
    }
}
