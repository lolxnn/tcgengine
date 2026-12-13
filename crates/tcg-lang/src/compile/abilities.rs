//! Abilities (ir-v2 §5) and static rules (ir-v2 §8): a card's abilities, their parameters, and
//! the rules a static ability makes.

use super::*;

pub(super) fn ability_with(f: &Sx, prelude: &Prelude, hidden: &HashMap<String, u16>) -> Result<Option<Ability>, Error> {
    ability_params(f, prelude, hidden, &[])
}

/// An ability whose first bindings are parameters (a keyword's, or the values an inline
/// quoted ability captured).
pub(super) fn ability_params(
    f: &Sx,
    prelude: &Prelude,
    hidden: &HashMap<String, u16>,
    params: &[(String, Ty)],
) -> Result<Option<Ability>, Error> {
    ability_captures(f, prelude, hidden, params).map(|(a, _)| a)
}

/// `ability_params`, and whether its code read each parameter: a captured binding read only inside
/// a granted ability is read (`unread` in the scope that captured it).
pub(super) fn ability_captures(
    f: &Sx,
    prelude: &Prelude,
    hidden: &HashMap<String, u16>,
    params: &[(String, Ty)],
) -> Result<(Option<Ability>, Vec<bool>), Error> {
    super::signature::check("abilities", f)?;
    let mut cx = Cx::new(prelude, hidden.clone());
    let binds: Vec<Bind> = params.iter().map(|(n, t)| cx.bind(n, *t, BindKind::Result)).collect();
    let a = ability_body(f, prelude, &mut cx)?;
    cx.unread()?;
    Ok((a, binds.into_iter().map(|b| cx.was_read(b)).collect()))
}

fn ability_body(f: &Sx, prelude: &Prelude, cx: &mut Cx) -> Result<Option<Ability>, Error> {
    let fl = list(f, "an ability")?;
    let rest = &fl[1..];
    Ok(Some(match f.head().unwrap_or("") {
        //: (activated (cost …) [:sorcery] [:your-turn] [:once-each-turn] [:zone ZONE] [:if COND] [:special]
        //:   [:castable] [:power-up] [:exhaust] HEADER… STMT…)
        //: An activated ability, "[Cost]: [Effect]" (602.1): paying the cost puts the statements on the stack;
        //: HEADER is as in `spell`. Activation instructions (602.1b): `:sorcery`, only as a sorcery (602.5d);
        //: `:your-turn`, only during your turn; `:once-each-turn`, only once each turn; `:if`, only if COND
        //: holds (a mana ability takes neither `:sorcery` nor `:castable`: its activation doesn't check them,
        //: refused at load). `:zone` is the zone it functions from, the battlefield unless given (113.6), not a
        //: library or the stack. `:special` makes
        //: it a special action: its effect happens at once, without the stack (116.1; plot, 702.170b).
        //: `:castable`: only when you could begin to cast this card: its timing allows it and no rule forbids
        //: casting it; targets and costs aren't considered (suspend, 702.62a, 702.62c). `:power-up`, "Power-up
        //: — [Cost]: [Effect]": activated only once by this object, and while it entered this turn its cost
        //: is reduced by its mana cost (702.193a, colored by colored, the rest generic: 702.193b, 118.7).
        //: `:exhaust`, "Exhaust — [Cost]: [Effect]": activated only once by this object (702.177a; the
        //: restriction stays with it if its controller changes, 602.5b; a new object may again, 400.7).
        "activated" => {
            let cost_form =
                rest.first().ok_or_else(|| Error { message: "(activated (cost …) …)".into(), span: f.span() })?;
            cx.one_of = true;
            let cost = cost(cost_form, cx)?;
            cx.one_of = false;
            let mut opts = ActivationOpts::default();
            let mut i = 1;
            while let Some(a) = rest.get(i).and_then(Sx::atom) {
                match a {
                    ":sorcery" => opts.sorcery = true,
                    ":special" => opts.special = true,
                    ":castable" => opts.castable = true,
                    ":your-turn" => opts.your_turn = true,
                    ":once-each-turn" => opts.once_each_turn = true,
                    ":power-up" => opts.power_up = true,
                    ":exhaust" => opts.exhaust = true,
                    ":zone" => {
                        let z =
                            rest.get(i + 1).ok_or_else(|| Error { message: ":zone ZONE".into(), span: f.span() })?;
                        // 113.6b: nothing is activated from a library or the stack (no card there
                        // is offered).
                        if matches!(zone(z)?, ZoneName::Library | ZoneName::Stack) {
                            return err(
                                z,
                                "an activated ability in a library or on the stack is never offered (113.6b)",
                            );
                        }
                        opts.zone = Some(zone(z)?);
                        i += 1;
                    }
                    // 602.5b: "Activate only if COND".
                    ":if" => {
                        let v = rest.get(i + 1).ok_or_else(|| Error { message: ":if COND".into(), span: f.span() })?;
                        let (e, t) = expr(v, cx)?;
                        expect(v, t, &[Ty::Bool], "a condition")?;
                        opts.cond = Some(e);
                        i += 1;
                    }
                    _ => break,
                }
                i += 1;
            }
            let program = program_in(&rest[i..], cx)?;
            Ability::Activated { cost, opts, program }
        }
        //: (static [:zone ZONE|any] [:if COND] [:ignore (cost …)] RULE…)
        //: A static ability (604.1): its rules hold while the object is in the zone the ability functions in,
        //: the battlefield, or the stack for an instant or sorcery (604.2, 113.6). `:zone` names another zone,
        //: `any` every zone (113.6b), not a library. `:if`: only while COND holds, "as long as …" (611.3a).
        //: `:ignore`: a player may pay that cost, a special action, to ignore the effect until end of turn
        //: (116.2d); its rules are `affect`s on players.
        "static" => {
            let mut opts = StaticOpts::default();
            let mut i = 0;
            while let Some(k) = rest.get(i).and_then(Sx::atom) {
                let v = rest.get(i + 1).ok_or_else(|| Error { message: format!("{k} VALUE"), span: f.span() })?;
                match k {
                    // 113.6b: `:zone any`: it functions wherever the object is.
                    ":zone" if v.atom() == Some("any") => opts.anywhere = true,
                    // 113.6b: a static ability that functions from a library would apply to every card
                    // there; none is listened for.
                    ":zone" if zone(v)? == ZoneName::Library => {
                        return err(v, "a static ability in a library isn't applied (113.6b)");
                    }
                    ":zone" => opts.zone = Some(zone(v)?),
                    // 611.3: (static :if COND RULE…)
                    ":if" => {
                        let (e, t) = expr(v, cx)?;
                        expect(v, t, &[Ty::Bool], "a condition")?;
                        opts.cond = Some(e);
                    }
                    // 116.2d: (static :ignore (cost …) RULE…)
                    ":ignore" => opts.ignore = Some(cost(v, cx)?),
                    _ => return err(&rest[i], "expected :zone, :if or :ignore"),
                }
                i += 2;
            }
            let mut on_players = true;
            let rules = rest[i..]
                .iter()
                .map(|r| {
                    cx.affected = None;
                    let rule = rule(r, cx);
                    on_players &= matches!(rule, Ok(Rule::Affect { .. })) && cx.affected == Some(Ty::Player);
                    rule
                })
                .collect::<Result<Vec<_>, _>>()?;
            let rules = spells_have_rules(rules);
            // 116.2d: a player pays to ignore the effect on them: only rules that affect players are
            // offered.
            if opts.ignore.is_some() && !on_players {
                return err(
                    f,
                    "`:ignore` is offered only for rules that affect players: each is an `affect` on players (116.2d)",
                );
            }
            for r in &rules {
                let Rule::Affect { set, mods } = r else { continue };
                // 601.2b: a spell's optional costs are read from its own statics that function on the
                // stack.
                if mods.iter().any(|m| matches!(m, Mod::OptionalCost { .. }))
                    && !(opts.zone == Some(ZoneName::Stack) && *set == Expr::This)
                {
                    return err(
                        f,
                        "`optional-cost` is read only as `(static :zone stack (affect this (optional-cost …)))` (601.2b)",
                    );
                }
                // 707.9e: "enters with additional counters" happens as the copy enters: `as-enters` only.
                if mods.iter().any(|m| matches!(m, Mod::CopyEntersWith(..))) {
                    return err(f, "`copy-enters-with` happens as the copy enters: write it in `as-enters` (707.9e)");
                }
            }
            Ability::Static { opts, rules }
        }
        //: (loyalty-ability N HEADER… STMT…)
        //: A planeswalker's loyalty ability (606.2); N is written +1, 0, -3, −3 or -X. Its cost is putting N
        //: loyalty counters on the permanent or removing that many (606.4); it is activated at sorcery timing,
        //: and only if no loyalty ability of that permanent was activated this turn (606.3). With -X, `x` is
        //: announced as it is activated (107.3a), at most the loyalty counters it has.
        "loyalty-ability" => {
            let n = rest.first().and_then(Sx::atom).unwrap_or("").replace('\u{2212}', "-");
            let part = match n.as_str() {
                "-X" => CostPart::LoyaltyMinusX,
                n => CostPart::Loyalty(n.trim_start_matches('+').parse().map_err(|_| Error {
                    message: "(loyalty-ability N …): N is +1, 0, -3 or -X".into(),
                    span: f.span(),
                })?),
            };
            let program = program_in(&rest[1..], cx)?;
            Ability::Activated {
                cost: Cost { mana: None, parts: vec![part] },
                opts: ActivationOpts { sorcery: true, loyalty: true, ..ActivationOpts::default() },
                program,
            }
        }
        //: (enchant PRED | player [PLAYERS])
        //: What an Aura spell can target and what the Aura can be attached to (702.5a, 303.4a): objects
        //: matching PRED. `(enchant player [PLAYERS])` is an Aura that enchants a player (702.5d): any player,
        //: or one of PLAYERS ("enchant opponent"). One per card, not hidden.
        "enchant" if rest.first().and_then(Sx::atom) == Some("player") => Ability::EnchantPlayer(match rest.get(1) {
            Some(ps) => {
                let (e, t) = expr(ps, cx)?;
                expect(ps, t, &[Ty::Players], "players")?;
                e
            }
            None => Expr::Players,
        }),
        "enchant" if rest.len() > 1 => return err(f, "(enchant PRED): one predicate (702.5a); `player` takes PLAYERS"),
        "enchant" => Ability::Enchant(pred(
            rest.first().ok_or_else(|| Error { message: "(enchant PRED)".into(), span: f.span() })?,
            cx,
        )?),
        //: (triggered PATTERN [:once-each-turn] [:do-once-each-turn] [:nth N] [:if COND] [:zone ZONE] [:chapter N] [:as-it-happens] HEADER… STMT…)
        //: A triggered ability, "when/whenever/at PATTERN, …" (603.1): when an event matches, the statements go
        //: on the stack; HEADER is as in `spell`. PATTERN may be wrapped as `(one-or-more PATTERN
        //: [:each-player] [:each-object] [:count NAME] [:total NAME] [:objects NAME] [:players NAME])`, "whenever one or more …": it triggers once for a batch of
        //: simultaneous events (603.2c), with `:each-player` (`:each-object`) once for each player (object) the
        //: pattern binds (`:each-object` needs a pattern that binds one; a damage pattern that binds no damaged
        //: object is keyed on its `:source`, "whenever a creature you control deals combat damage": once for each
        //: creature, whatever it damaged); `:count` is how many events matched,
        //: `:total` their amounts together; `:objects` (`:players`) the objects (players) the pattern binds in
        //: the matching events, each once (a damage pattern's objects are its `:source`s, "sacrifice one of
        //: them"): "put them onto the battlefield", "for each opponent dealt damage"
        //: (those of the bound player or object with `:each-player`, `:each-object`). A `(state COND)` pattern takes none of the options. `:once-each-turn`: "this ability triggers only once each turn".
        //: `:do-once-each-turn`: "you may …. Do this only once each turn" (603.2h): it triggers only if its `may` hasn't been
        //: accepted this turn; declining leaves it free to trigger again.
        //: `:nth N`: only on the Nth matching event of the turn ("your second spell each turn"). `:if`: an
        //: intervening "if", checked as it triggers and as it resolves (603.4). `:zone`: where it functions:
        //: battlefield (the default), graveyard, command, stack or exile (113.6), or a hand for the card just
        //: drawn (miracle). `:as-it-happens`, on `draws` only: not a triggered ability but the static one linked
        //: to it (603.11): the statements run as the card is drawn, before anything else, without the stack
        //: ("reveal the first card you draw each turn"), and "when you reveal it this way, …" is a `reflexive`
        //: in them. `:chapter N`: a Saga's
        //: chapter ability, written by the card form `(chapter N… STMT…)` (715.2b).
        "triggered" => {
            let pat =
                rest.first().ok_or_else(|| Error { message: "(triggered PATTERN …)".into(), span: f.span() })?;
            let mut opts = TriggerOpts::default();
            let mut count_name = None;
            let mut total_name = None;
            let mut objects_name = None;
            let mut players_name = None;
            let inner = if pat.head() == Some("one-or-more") {
                opts.per_batch = true;
                const USAGE: &str = "(one-or-more PATTERN [:each-player] [:each-object] [:count NAME] [:total NAME] [:objects NAME] [:players NAME])";
                let l = list(pat, USAGE)?;
                let mut j = 2;
                while let Some(a) = l.get(j) {
                    match a.atom() {
                        Some(":each-player") => opts.each_player = true,
                        Some(":each-object") => opts.each_object = true,
                        Some(o @ (":count" | ":total" | ":objects" | ":players")) => {
                            let to = match o {
                                ":count" => &mut count_name,
                                ":total" => &mut total_name,
                                ":objects" => &mut objects_name,
                                _ => &mut players_name,
                            };
                            if to.is_some() {
                                return err(a, format!("{o} given twice"));
                            }
                            *to = Some(l.get(j + 1).ok_or_else(|| Error { message: USAGE.into(), span: pat.span() })?);
                            j += 1;
                        }
                        _ => return err(pat, USAGE),
                    }
                    j += 1;
                }
                l.get(1).ok_or_else(|| Error { message: "(one-or-more PATTERN)".into(), span: pat.span() })?
            } else {
                pat
            };
            let mut pattern = pattern(inner, cx)?;
            // 603.2c with `:each-player`: once for each player the batch's events are about. The
            // kernel keys the batch on the pattern's player, so a player event whose name was left out
            // (nobody reads it) gets one of the compiler's; a pattern with no player to key on is refused
            // (the option would silently do nothing).
            if opts.each_player && pattern.player.is_none() {
                use tcg_ir::EventKind as K;
                let player_event = matches!(
                    pattern.kind,
                    K::Draw
                        | K::KeywordAction
                        | K::LifeGain
                        | K::LifeLoss
                        | K::LoseGame
                        | K::WinGame
                        | K::PutPlayerCounters
                        | K::CreateTokens
                        | K::AddMana
                );
                // A keyword action binds its object and still has its player (the one who milled): it is
                // keyed on the player all the same.
                let object_of_player = pattern.kind == K::KeywordAction;
                if !player_event || (pattern.object.is_some() && !object_of_player) {
                    return err(pat, ":each-player needs a pattern about a player (one that binds a player)");
                }
                pattern.player = Some(cx.bind("%each-player", Ty::Player, BindKind::Result));
            }
            if let Some(n) = count_name {
                opts.count = Some(cx.bind_name(n, Ty::Int, BindKind::Result, Blank::Refused)?);
            }
            if let Some(n) = total_name {
                opts.total = Some(cx.bind_name(n, Ty::Int, BindKind::Result, Blank::Refused)?);
            }
            // 603.2c: what the batch's matching events are about, each once.
            if let Some(n) = objects_name {
                // A damage pattern's objects are its sources (`:source (s PRED)`): "one or more
                // creatures … deal combat damage …, sacrifice one of them".
                if pattern.object.is_none() && pattern.source.is_none() {
                    return err(pat, ":objects needs a pattern that binds an object or a source");
                }
                opts.objects = Some(cx.bind_name(n, Ty::Objects, BindKind::Live, Blank::Refused)?);
            }
            if let Some(n) = players_name {
                if pattern.player.is_none() {
                    return err(pat, ":players needs a pattern that binds a player");
                }
                opts.players = Some(cx.bind_name(n, Ty::Players, BindKind::Result, Blank::Refused)?);
            }
            let mut i = 1;
            while let Some(a) = rest.get(i).and_then(Sx::atom) {
                match a {
                    ":once-each-turn" => opts.once_each_turn = true,
                    ":do-once-each-turn" => opts.do_once = true,
                    // 603.11: the static ability linked to a triggered one.
                    ":as-it-happens" => opts.as_it_happens = true,
                    // "Whenever you cast your second spell each turn": the Nth matching event.
                    ":nth" => {
                        let n = rest
                            .get(i + 1)
                            .and_then(Sx::atom)
                            .and_then(|a| a.parse::<u32>().ok())
                            .filter(|n| *n > 0)
                            .ok_or_else(|| Error { message: ":nth N".into(), span: f.span() })?;
                        opts.nth = Some(n);
                        i += 1;
                    }
                    // 715.2: written by `(chapter N …)`, which supplies the lore-counter pattern.
                    ":chapter" => {
                        let n = rest
                            .get(i + 1)
                            .and_then(Sx::atom)
                            .and_then(|a| a.parse::<u32>().ok())
                            .filter(|n| *n > 0)
                            .ok_or_else(|| Error { message: ":chapter N".into(), span: f.span() })?;
                        opts.chapter = Some(n);
                        i += 1;
                    }
                    // 603.4: an intervening "if".
                    ":if" => {
                        let c = rest.get(i + 1).ok_or_else(|| Error { message: ":if COND".into(), span: f.span() })?;
                        let (e, t) = expr(c, cx)?;
                        expect(c, t, &[Ty::Bool], "a condition")?;
                        opts.cond = Some(e);
                        i += 1;
                    }
                    ":zone" => {
                        let z =
                            rest.get(i + 1).ok_or_else(|| Error { message: ":zone ZONE".into(), span: f.span() })?;
                        let name = zone(z)?;
                        // 113.6: the kernel listens for triggered abilities on the battlefield, in
                        // the command zone (emblems), in graveyards and on the stack (a spell's own
                        // "when you cast this spell", 113.6k); a trigger written for another zone
                        // would compile and never trigger.
                        if !matches!(
                            name,
                            ZoneName::Battlefield
                                | ZoneName::Graveyard
                                | ZoneName::Command
                                | ZoneName::Stack
                                | ZoneName::Exile
                                | ZoneName::Hand
                        ) {
                            return err(z, "triggered abilities in this zone aren't listened for yet (CR 113.6)");
                        }
                        opts.zone = Some(name);
                        i += 1;
                    }
                    _ => return err(&rest[i], "unknown trigger option"),
                }
                i += 1;
            }
            let mut program = program_in(&rest[i..], cx)?;
            // 603.2h: "you may …. Do this only once each turn": accepting the `may` is doing it.
            if opts.do_once {
                let Some(tcg_ir::Stmt::May { body, .. }) =
                    program.body.iter_mut().find(|s| matches!(s, tcg_ir::Stmt::May { .. }))
                else {
                    return err(f, ":do-once-each-turn needs the ability's `may` (\"you may …\"), in its body");
                };
                body.insert(0, tcg_ir::Stmt::DidOnce);
            }
            pattern_used(inner, &pattern, PatternUse::Trigger)?;
            // 603.8: a state trigger has no event: it is checked as the game state changes, on the
            // battlefield; the options about events and batches (and an intervening "if", which is
            // its condition) aren't read there.
            if pattern.kind == EventKind::State {
                let o = &opts;
                if o.per_batch
                    || o.once_each_turn
                    || o.do_once
                    || o.cond.is_some()
                    || o.nth.is_some()
                    || o.chapter.is_some()
                    || o.zone.is_some_and(|z| z != ZoneName::Battlefield)
                {
                    return err(
                        pat,
                        "a state trigger takes no trigger option, and functions on the battlefield (603.8): write the condition in `state`",
                    );
                }
            }
            // 603.11, 121.2: a card is revealed as it is drawn, before the next one is: the kernel runs these
            // between draws and nowhere else, so any other event (and an option read only where an
            // ability triggers) is refused.
            if opts.as_it_happens {
                if pattern.kind != EventKind::Draw || opts.per_batch || opts.once_each_turn || opts.cond.is_some() {
                    return err(
                        pat,
                        "`:as-it-happens` is read only on `draws` (603.11), with `:nth` and `:zone` (a condition goes in `:when`)",
                    );
                }
                // It isn't a triggered ability and has no targets; the linked one may (`reflexive`).
                if !program.header.targets.is_empty() || program.header.modes > 0 {
                    return err(f, "an ability `:as-it-happens` doesn't use the stack: targets go in its `reflexive`");
                }
            }
            // 113.6: in a hand, only the card just drawn is listened for.
            if opts.zone == Some(ZoneName::Hand)
                && !(opts.as_it_happens && pattern.object_pred.as_ref().is_some_and(is_this))
            {
                return err(
                    pat,
                    "in a hand only `(triggered (draws you :card (_ (is this))) :zone hand :as-it-happens …)` is listened for (113.6)",
                );
            }
            // 603.2c: `:each-object` keys the batch on the object the pattern binds (else a damage pattern's source).
            if opts.each_object && pattern.object.is_none() && pattern.source.is_none() {
                return err(pat, ":each-object needs a pattern that binds an object or a source (603.2c)");
            }
            // 602.2b: an activated ability that has resolved is no longer matched (its stack data is
            // gone), so the turn's earlier activations can't be counted.
            if opts.nth.is_some() && pattern.kind == EventKind::Activated {
                return err(
                    pat,
                    "`:nth` can't count activated abilities yet: resolved ones are no longer matched (602.2b)",
                );
            }
            Ability::Triggered { pattern: Box::new(pattern), opts, program }
        }
        //: (keyword KEYWORD ARG…)
        //: A keyword ability (702.1): KEYWORD is a `defkeyword` of cards/prelude.card, which gives its abilities,
        //: or a keyword the kernel reads itself (first strike, trample, haste, …). ARG… are the keyword's
        //: parameters, as many and of the types its definition states: `(keyword flying)`, `(keyword ward {2})`.
        //: Each is a constant: a computed one ("firebending X, where X is …") is refused, so write the ability out.
        //:
        //: `(keyword craft (materials PRED [:count N] [:min N] [:cards]) … (cost …))`: "Craft with [materials]
        //: [cost]" (702.167a), the activated ability "[Cost], Exile this permanent, Exile [materials] from among
        //: permanents you control and/or cards in your graveyard: Return this card to the battlefield transformed
        //: under its owner's control. Activate only as a sorcery." Each `materials` is a group of the materials:
        //: N objects matching PRED (`:count`, default 1: "a Dinosaur", "two creatures"), or N or more (`:min`:
        //: "one or more creatures" is `:min 1`), among the other permanents its controller controls and the cards
        //: in their graveyard: a type or subtype written without "card" means either (702.167b). `:cards`: "cards",
        //: from the graveyard only ("four or more red instant and/or sorcery cards"). "A Dinosaur, a Merfolk, a
        //: Pirate, and a Vampire" is four groups, each object in one. A card that isn't double-faced stays in exile
        //: (712.11a). The cards the cost exiled are the permanent's `(used-to-craft this)` (702.167c).
        "keyword" => {
            let k = atom(
                rest.first().ok_or_else(|| Error { message: "(keyword NAME)".into(), span: f.span() })?,
                "keyword",
            )?;
            if k == "craft" {
                return craft(f, &rest[1..], cx).map(Some);
            }
            if !prelude.is_keyword(k) {
                return err(f, format!("unknown keyword `{k}`"));
            }
            let want = prelude.keyword_params(k);
            if want.len() != rest.len() - 1 {
                return err(f, format!("keyword `{k}` takes {} argument(s)", want.len()));
            }
            let mut args = Vec::new();
            for (i, (a, t)) in rest[1..].iter().zip(want).enumerate() {
                // "Reconfigure—Pay {2} or {E}{E}{E}": `one-of` where the cost is an activation's (601.2b).
                cx.one_of = prelude.keyword_cost_activated_only(k, i);
                let e = keyword_arg(a, t, cx);
                cx.one_of = false;
                let e = e?;
                // The kernel reads a printed keyword's arguments as constants: a computed one would be
                // nothing (a firebending that adds no mana).
                if !matches!(e, Expr::Int(_) | Expr::Mana(_) | Expr::PredLit(_) | Expr::CostLit(_)) {
                    return err(
                        a,
                        format!(
                            "a printed keyword's argument is a constant: write out what `{k}` means instead (702.1)"
                        ),
                    );
                }
                args.push(e);
            }
            Ability::Keyword(k.to_string(), args)
        }
        _ => return Ok(None),
    }))
}

/// 702.167a: `(keyword craft (materials PRED [:count N] [:min N] [:cards]) … (cost …))`, the activated ability it
/// represents (documented with `keyword`).
fn craft(f: &Sx, rest: &[Sx], cx: &mut Cx) -> Result<Ability, Error> {
    let shape = "(keyword craft (materials PRED [:count N] [:min N] [:cards]) … (cost …))";
    let (costs, groups): (Vec<&Sx>, Vec<&Sx>) = rest.iter().partition(|x| x.head() == Some("cost"));
    let [cost_form] = costs[..] else { return err(f, shape) };
    if groups.is_empty() || groups.iter().any(|g| g.head() != Some("materials")) {
        return err(f, shape);
    }
    cx.one_of = true;
    let mut c = cost(cost_form, cx)?;
    cx.one_of = false;
    let span = f.span();
    let a = |s: &str| Sx::Atom(s.into(), span);
    let l = |items: Vec<Sx>| Sx::List(items, span);
    // "Exile this permanent": the card it becomes in exile is what returns (400.7j).
    let card = cx.bind("craft-card", Ty::Object, BindKind::Live);
    let (this, _) = expr(&l(vec![a("permanents"), l(vec![a("is"), a("this")])]), cx)?;
    c.parts.push(CostPart::ExileFrom { bind: card, from: this, count: 1 });
    let mut materials = Vec::new();
    for g in groups {
        let items = list(g, shape)?;
        let (pos, named) = args(&items[1..], &["cards"]);
        let [p] = pos[..] else { return err(g, "(materials PRED [:count N] [:min N] [:cards])") };
        let number = |k: &str| -> Result<Option<u32>, Error> {
            match named.get(k).copied() {
                None => Ok(None),
                Some(v) => v
                    .and_then(Sx::atom)
                    .and_then(|n| n.parse().ok())
                    .filter(|n| *n > 0)
                    .map(Some)
                    .ok_or_else(|| Error { message: format!(":{k} N, a number of 1 or more"), span: g.span() }),
            }
        };
        let (min, max) = match (number("count")?, number("min")?) {
            (Some(_), Some(_)) => return err(g, ":count N (exactly N) or :min N (N or more), not both"),
            (Some(n), None) => (n, n),
            (None, Some(n)) => (n, u32::MAX),
            (None, None) => (1, 1),
        };
        // 702.167b: a type without "card" is a permanent you control or a card in your graveyard.
        let graveyard = l(vec![a("cards-in"), a("you"), a("graveyard"), p.clone()]);
        let set = if named.contains_key("cards") {
            graveyard
        } else {
            let mine = l(vec![
                a("and"),
                p.clone(),
                l(vec![a("controlled-by"), a("you")]),
                l(vec![a("not"), l(vec![a("is"), a("this")])]),
            ]);
            l(vec![a("union"), l(vec![a("permanents"), mine]), graveyard])
        };
        named.finish(g)?;
        let (from, _) = expr(&set, cx)?;
        let bind = cx.bind("craft-materials", Ty::Objects, BindKind::Live);
        c.parts.push(CostPart::Materials { bind, from, min, max });
        materials.push(Expr::Var(bind));
    }
    let body = vec![Stmt::Verb(Verb::CraftReturn(Expr::Var(card), materials))];
    let program = tcg_ir::Program { header: tcg_ir::Header::default(), body, binds: std::mem::take(&mut cx.kinds) };
    let opts = ActivationOpts { sorcery: true, ..ActivationOpts::default() };
    Ok(Ability::Activated { cost: c, opts, program })
}

/// "[PRED] spells you cast have [keyword]": with each `affect` on players holding a `spells-have`, a rule giving
/// the keyword to the spells those players control on the stack that match (layer 6, 613.1f); the player's own
/// modification judges a card before it is cast (`Mod::SpellsHave`).
fn spells_have_rules(rules: Vec<Rule>) -> Vec<Rule> {
    let mut out = Vec::with_capacity(rules.len());
    for r in rules {
        let mut more = Vec::new();
        if let Rule::Affect { set, mods } = &r {
            for m in mods {
                if let Mod::SpellsHave(pred, a) = m {
                    let spells =
                        tcg_ir::Pred::And(vec![pred.clone(), tcg_ir::Pred::ControlledBy(Box::new(set.clone()))]);
                    more.push(Rule::Affect {
                        set: Expr::Objects { zones: vec![ZoneName::Stack], owner: None, pred: spells },
                        mods: vec![Mod::AddAbility(a.clone())],
                    });
                }
            }
        }
        out.push(r);
        out.extend(more);
    }
    out
}

/// A rule template (ir-v2 §8). An `affect` records what it affects in `cx.affected`.
pub(super) fn rule(x: &Sx, cx: &mut Cx) -> Result<Rule, Error> {
    let l = list(x, "a rule")?;
    super::signature::check("rules", x)?;
    match x.head().unwrap_or("") {
        //: (affect SET MOD…)
        //: Each modification applies to every object or player in SET, `it` naming the one affected: in a
        //: static ability, to whatever is in SET at each moment (611.3a). The layer comes from the modification
        //: (613.1). Granting a keyword the casting rules read from the card (convoke, flash, kicker, …) to
        //: spells on the stack is refused (`spells-have` says it), and buyback, entwine, bargain, offspring, gift or foretell to
        //: anything (118.8). A layer modification on players, and a rule only about players on objects, are
        //: refused (613.1).
        "affect" => {
            let set_sx = l.get(1).ok_or_else(|| Error { message: "(affect SET MOD…)".into(), span: x.span() })?;
            let (set, ty) = expr(set_sx, cx)?;
            let it = match ty {
                Ty::Object | Ty::Objects => Ty::Object,
                Ty::Player | Ty::Players => Ty::Player,
                _ => return err(set_sx, "affect takes objects or players"),
            };
            let saved = cx.it.replace(it);
            let mods = l[2..].iter().map(|m| modification(m, cx)).collect::<Result<Vec<_>, _>>();
            cx.it = saved;
            let mods = mods?;
            cx.affected = Some(it);
            // 613.1: the layers change objects' characteristics; a player has none.
            if it == Ty::Player
                && mods.iter().any(|m| {
                    matches!(
                        m,
                        Mod::CopyOf(..)
                            | Mod::Control(_)
                            | Mod::SetTypes(_)
                            | Mod::RemoveTypes(_)
                            | Mod::AddTypes(_)
                            | Mod::RemoveSupertypes(_)
                            | Mod::AddSupertypes(_)
                            | Mod::AllCreatureTypes
                            | Mod::NoCreatureTypes
                            | Mod::SetSubtypes(_)
                            | Mod::AddSubtypes(_)
                            | Mod::AddSubtypeValue(_)
                            | Mod::CdaPt(..)
                            | Mod::SetColors(_)
                            | Mod::AddColors(_)
                            | Mod::AddAbility(_)
                            | Mod::LoseAbility(_)
                            | Mod::CantHave(_)
                            | Mod::LoseAllAbilities
                            | Mod::GrantOwn(_)
                            | Mod::Grant { .. }
                            | Mod::AbilitiesOf { .. }
                            | Mod::SetBasePt(..)
                            | Mod::SetBaseToughness(_)
                            | Mod::SetBasePower(_)
                            | Mod::ModifyPt(..)
                            | Mod::SwitchPt
                    )
                })
            {
                return err(x, "a layer modification changes objects' characteristics: a player has none (613.1)");
            }
            // 707.9b: "it has no mana cost" is a copy's exception, applied with its copiable values.
            if mods.contains(&Mod::NoManaCost) {
                return err(x, "`no-mana-cost` is a copy's exception: write it in `:except` (707.9b)");
            }
            // 112.2, 608.2c: a spell's controller is the player who cast it; resolution reads that.
            if mods.iter().any(|m| matches!(m, Mod::Control(_)))
                && matches!(&set, Expr::Objects { zones, .. } if zones.contains(&ZoneName::Stack))
            {
                return err(x, "`control` of a spell isn't read: resolution reads who cast it (112.2, 608.2c)");
            }
            // 601.3, 305.1: permissions to cast or play are offered for cards in the caster's hand and
            // graveyard, in exile, and their commanders (cast/check.rs `castable`); a library's top
            // card has its own rules (`cast-from-top`, `play-from-top`, `lands-from-top`).
            let permits = |m: &Mod| {
                matches!(
                    m,
                    Mod::MayCast { .. } | Mod::MayCastNamed { .. } | Mod::MayPlay | Mod::MayPlayFree | Mod::MayPlayLand
                )
            };
            for m in &mods {
                if let Mod::MayCast { from, .. } | Mod::MayCastNamed { from, .. } = m
                    && !matches!(from, ZoneName::Hand | ZoneName::Graveyard | ZoneName::Exile)
                {
                    return err(
                        x,
                        "`may-cast` is offered from a hand, a graveyard or exile only (601.3): from the top of a library, `cast-from-top`",
                    );
                }
            }
            if mods.iter().any(permits)
                && let Expr::Objects { zones, owner, .. } = &set
            {
                let yours = owner.as_deref() == Some(&Expr::You);
                if zones.iter().any(|z| {
                    matches!(z, ZoneName::Library | ZoneName::Command | ZoneName::Battlefield | ZoneName::Stack)
                }) || (!yours && zones.iter().any(|z| matches!(z, ZoneName::Hand | ZoneName::Graveyard)))
                {
                    return err(
                        x,
                        "a permission to cast or play is offered only for cards in your hand or graveyard, or in exile (601.3, 305.1)",
                    );
                }
            }
            if mods.iter().any(|m| matches!(m, Mod::CopyEntersWith(..)))
                && !mods.iter().any(|m| matches!(m, Mod::CopyOf(..)))
            {
                return err(x, "copy-enters-with belongs in the affect of its copy-of (707.9e)");
            }
            // A keyword the casting rules read from the card before it is a spell (whether and how
            // it can be cast: convoke, flash; kicker, affinity and the face-down family read the
            // card itself) does nothing when granted to spells on the stack: it compiled and
            // silently didn't work ("spells you cast have convoke", census c2). Refused until the
            // casting rules read granted keywords.
            const CASTING: [&str; 10] = [
                "improvise",
                "multikicker",
                "convoke",
                "delve",
                "flash",
                "kicker",
                "affinity",
                "morph",
                "megamorph",
                "disguise",
            ];
            if let Expr::Objects { zones, .. } = &set
                && zones.contains(&ZoneName::Stack)
                && let Some(k) = mods.iter().find_map(|m| match m {
                    Mod::AddAbility(a) => match a.as_ref() {
                        Ability::Keyword(k, _) if CASTING.contains(&k.as_str()) => Some(k.clone()),
                        _ => None,
                    },
                    _ => None,
                })
            {
                return err(
                    x,
                    format!(
                        "granting {k} to spells on the stack is too late: the casting rules read it from the card before it's cast; \"[PRED] spells you cast have {k}\" is (affect you (spells-have PRED (keyword {k} …)))"
                    ),
                );
            }
            // 118.8, 702.143a: the casting code reads these keywords' costs from the printed card, so
            // granting one, to anything, does nothing.
            const PRINTED: [&str; 8] =
                ["buyback", "entwine", "bargain", "offspring", "gift", "foretell", "squad", "replicate"];
            if let Some(k) = mods.iter().find_map(|m| match m {
                Mod::AddAbility(a) => match a.as_ref() {
                    Ability::Keyword(k, _) if PRINTED.contains(&k.as_str()) => Some(k.clone()),
                    _ => None,
                },
                _ => None,
            }) {
                return err(
                    x,
                    format!("granting {k} doesn't work: the casting rules read it from the printed card (118.8)"),
                );
            }
            Ok(Rule::Affect { set, mods })
        }
        //: (as-you-cascade NAME STMT…)
        //: 702.85b: an action its controller may take "as you cascade": after the last card is exiled and
        //: before choosing whether to cast it, with NAME bound to the cards that cascade exiled ("as you
        //: cascade, you may put a land card from among the exiled cards onto the battlefield tapped").
        "as-you-cascade" => cx.scoped(|cx| {
            let name =
                l.get(1).ok_or_else(|| Error { message: "(as-you-cascade NAME STMT…)".into(), span: x.span() })?;
            let exiled = cx.bind_name(name, Ty::Objects, BindKind::Result, Blank::Allowed)?;
            let program = program_in(&l[2..], cx)?;
            Ok(Rule::AsYouCascade { exiled, program: std::sync::Arc::new(program) })
        }),
        //: (cost-increase PRED N | (cost …))
        //: Spells matching PRED cost {N} more to cast: generic mana added to the total cost (601.2f). N is a
        //: number or an expression. With a `(cost …)`: an additional cost of any kind added to the total
        //: cost and paid with it by the spell's caster ("cost an additional 3 life to cast", 601.2f, 119.4).
        //: (cost-reduction PRED N)
        //: Spells matching PRED cost {N} less to cast (601.2f): only the generic part is reduced, and not below
        //: {0} (118.7a). A spell's own reduction is `(static :zone stack (cost-reduction (is this) N))`: a
        //: permanent card's own cost change without `:zone stack` is refused at load (601.2f).
        "cost-increase" | "cost-reduction" => {
            let head = x.head().unwrap_or("");
            let p = pred(l.get(1).ok_or_else(|| Error { message: format!("({head} PRED N)"), span: x.span() })?, cx)?;
            // N: a number or an expression ("{1} less for each creature on the battlefield").
            let a = l.get(2).ok_or_else(|| Error { message: format!("({head} PRED N)"), span: x.span() })?;
            // 601.2f: an additional cost that isn't generic mana ("cost an additional 3 life").
            if head == "cost-increase" && a.head() == Some("cost") {
                return Ok(Rule::CostAdd { spells: p, cost: super::programs::cost(a, cx)? });
            }
            let (n, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Int], "a number")?;
            let generic = if head == "cost-reduction" { Expr::Sub(Box::new(Expr::Int(0)), Box::new(n)) } else { n };
            Ok(Rule::CostChange { spells: p, generic })
        }
        //: (ability-cost-reduction PRED N [:min-one] [:kind KEYWORD] [:targeting TPRED])
        //: Activated abilities of sources matching PRED cost {N} less to activate (602.2b, 601.2f): only the
        //: generic part is reduced, the announced {X} included, and not below {0} (118.7a); mana abilities'
        //: costs too. `:min-one`: "this effect can't reduce the mana in that cost to less than one mana".
        //: `:kind`: only that keyword's abilities: "equip abilities you activate" is `:kind equip` (702.6a, its
        //: "Equip [quality]" variant too, 702.6c), "ninjutsu abilities" `:kind ninjutsu`, "cycling abilities"
        //: `:kind cycling` (typecycling too, 702.29e), "power-up abilities" `:kind power-up` (702.193a), "exhaust
        //: abilities" `:kind exhaust` (702.177a); another word is refused. `:targeting`: only an activation one of whose targets
        //: matches TPRED ("equip abilities you activate that target enchanted creature"); targets are chosen
        //: before the total cost is determined (601.2c, 601.2f), and while the activation is only offered the
        //: best target is assumed.
        "ability-cost-reduction" => {
            const SHAPE: &str = "(ability-cost-reduction PRED N [:min-one] [:kind KEYWORD] [:targeting TPRED])";
            let p = pred(l.get(1).ok_or_else(|| Error { message: SHAPE.into(), span: x.span() })?, cx)?;
            let a = l.get(2).ok_or_else(|| Error { message: SHAPE.into(), span: x.span() })?;
            let (n, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Int], "a number")?;
            let (mut min_one, mut kind, mut targeting) = (false, None, None);
            let mut rest = l.iter().skip(3);
            while let Some(o) = rest.next() {
                match o.atom() {
                    Some(":min-one") => min_one = true,
                    Some(":kind") => {
                        let k = rest.next().ok_or_else(|| Error { message: SHAPE.into(), span: o.span() })?;
                        let name = atom(k, "a keyword's name")?;
                        // A word no ability is known by would reduce nothing.
                        if !matches!(name, "power-up" | "exhaust" | "cycling") && !cx.prelude.is_keyword(name) {
                            return err(k, ":kind: a keyword of the prelude, cycling, power-up or exhaust");
                        }
                        kind = Some(name.to_string());
                    }
                    Some(":targeting") => {
                        let q = rest.next().ok_or_else(|| Error { message: SHAPE.into(), span: o.span() })?;
                        targeting = Some(pred(q, cx)?);
                    }
                    _ => return err(o, SHAPE),
                }
            }
            Ok(Rule::AbilityCostChange {
                sources: p,
                generic: Expr::Sub(Box::new(Expr::Int(0)), Box::new(n)),
                min_one,
                kind,
                targeting,
            })
        }
        //: (forbid PATTERN)
        //: Events matching PATTERN can't happen: "can't" wins over what would make them happen (101.2, 614.17).
        //: PATTERN is an event the replacement step sees, as for `replace`, or `wins-game`; a "Triggers only"
        //: pattern is refused.
        "forbid" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(forbid PATTERN)".into(), span: x.span() })?;
            cx.scoped(|cx| {
                let p = cause_checked(pat, pattern(pat, cx)?)?;
                pattern_used(pat, &p, PatternUse::Forbid)?;
                Ok(Rule::Forbid(p))
            })
        }
        //: (replace PATTERN [:if COND] [:may PLAYER] ACTION)
        //: A replacement effect (614.1): an event matching PATTERN doesn't happen as it would have (614.6);
        //: ACTION says what happens: `(modify CHANGE…)`, `(instead STMT…)` or `(as-enters STMT…)`. `:if`: only
        //: if COND holds when the event would happen. `:may`: that player chooses whether to apply it ("you may
        //: … instead"). PATTERN is a draw, a move, damage, life gained or lost, mana, counters put, tokens
        //: created, an untap or a loss of the game: a "Triggers only" pattern is refused.
        //: (prevent PATTERN [:amount Q] [:then STMT…])
        //: A prevention effect (615.1): damage matching PATTERN, which must be a damage pattern, is prevented,
        //: all of it or up to Q of it with `:amount`. `:then`: an additional effect right after the prevention,
        //: with `prevented` bound to the damage prevented (615.5); damage that can't be prevented isn't, and
        //: the additional effect still happens (615.12). It happens once for all the simultaneous damage the
        //: effect prevents ("if damage would be dealt to ~": one counter however many blockers, Phantom Wurm);
        //: once for each source when PATTERN binds `:source` ("if a source would deal damage": one per source,
        //: Nine Lives).
        "replace" | "prevent" => cx.scoped(|cx| {
            let pat = l.get(1).ok_or_else(|| Error { message: "(replace PATTERN …)".into(), span: x.span() })?;
            let pattern = cause_checked(pat, pattern(pat, cx)?)?;
            pattern_used(pat, &pattern, PatternUse::Replace)?;
            if head_is(x, "prevent") {
                if pattern.kind != EventKind::Damage {
                    return err(pat, "prevention applies to damage (615)");
                }
                let mut i = 2;
                let amount = match l.get(2).and_then(Sx::atom) {
                    Some(":amount") => {
                        let a = l.get(3).ok_or_else(|| Error { message: ":amount Q".into(), span: x.span() })?;
                        let (e, t) = expr(a, cx)?;
                        expect(a, t, &[Ty::Int], "a number")?;
                        i = 4;
                        Some(e)
                    }
                    _ => None,
                };
                // 615.5: (prevent PATTERN [:amount Q] :then STMT…): an additional effect.
                let action = match l.get(i).and_then(Sx::atom) {
                    Some(":then") => {
                        // "for each 1 damage prevented this way": `prevented` (615.12: none when
                        // the damage can't be prevented; "that much" is the pattern's amount).
                        let pv = cx.bind("prevented", Ty::Int, BindKind::Result);
                        // (As `instead`'s: the rule keeps its bindings, which an effect's rule captures
                        // from the program creating it: the target the pattern names.)
                        let body = nested(&l[i + 1..], cx)?;
                        let program = Program { header: Header::default(), body, binds: cx.kinds.clone() };
                        ReplaceAction::PreventThen(amount, std::sync::Arc::new(program), pv)
                    }
                    Some(other) => return err(&l[i], format!("unexpected {other}")),
                    None => ReplaceAction::Prevent(amount),
                };
                let binds = cx.kinds.len() as u16;
                return Ok(Rule::Replace { pattern, cond: None, optional: None, action, binds });
            }
            let (mut cond, mut optional) = (None, None);
            let mut i = 2;
            while let Some(k) = l.get(i).and_then(Sx::atom) {
                let v = l.get(i + 1).ok_or_else(|| Error { message: format!("{k} VALUE"), span: x.span() })?;
                match k {
                    ":if" => {
                        let (e, t) = expr(v, cx)?;
                        expect(v, t, &[Ty::Bool], "a condition")?;
                        cond = Some(e);
                    }
                    ":may" => {
                        let (e, t) = expr(v, cx)?;
                        expect(v, t, &[Ty::Player], "a player")?;
                        optional = Some(e);
                    }
                    _ => return err(&l[i], "expected :if or :may"),
                }
                i += 2;
            }
            let act = l.get(i).ok_or_else(|| Error { message: "a replacement action".into(), span: x.span() })?;
            let al = list(act, "(modify …) or (instead …)")?;
            let action = match act.head().unwrap_or("") {
                //: (modify CHANGE…)
                //: A `replace` action: the event happens with these changes (614.1). `tapped`: the permanent
                //: enters tapped (614.1d). `attacking`: it enters attacking what the player it enters under
                //: chooses (508.4), if it is a creature of the attacking player (506.3a-b) and the effect that
                //: puts it there doesn't already say so; it enters tapped only with `tapped`. `(attacks P)`: it
                //: enters attacking that player, planeswalker or battle, the effect saying which (508.4); if that
                //: can't be attacked then, it enters but isn't attacking (508.4a). `prepared`: it enters prepared (723.3a). `(with-counters KIND Q)`:
                //: it enters with Q counters of that kind (614.1c, 122.6). `(to ZONE [:bottom])`: the object
                //: goes to that zone instead, on top of a library unless `:bottom`. `(amount Q)`: the new
                //: amount of damage, life gained or lost, mana, counters or tokens; at zero nothing happens.
                //: `(to-player P)`: the damage is dealt to that player instead (614.9). `(plus-tokens N (token …))`
                //: on `tokens-created`: "those tokens plus N TOKEN are created instead" (614.1a), created with them
                //: under the same player's control as part of the same event: a replacement that already modified
                //: it doesn't apply to them, another may (614.5, 616.1: Doubling Season doubles them too when it
                //: applies after). "That many" is N bound by the pattern's `:amount`. A change that doesn't
                //: fit the kind of event is refused (`tapped`, `attacking`, `attacks`, `prepared` and `with-counters` need a
                //: pattern onto the battlefield).
                "modify" => {
                    let mut changes = Vec::new();
                    for c in &al[1..] {
                        changes.push(match (c.atom(), c.head()) {
                            (Some("tapped"), _) => Change::Tapped,
                            // 508.4: "enters attacking".
                            (Some("attacking"), _) => Change::Attacking,
                            // 723.3a: "enters prepared".
                            (Some("prepared"), _) => Change::Prepared,
                            (_, Some("to")) => {
                                super::signature::shape(c, "(to ZONE [:bottom])")?;
                                let cl = list(c, "(to ZONE [:bottom])")?;
                                let z = zone(
                                    cl.get(1).ok_or_else(|| Error { message: "(to ZONE)".into(), span: c.span() })?,
                                )?;
                                let place = if cl.get(2).and_then(Sx::atom) == Some(":bottom") {
                                    Place::Bottom
                                } else {
                                    Place::Top
                                };
                                Change::To(z, place)
                            }
                            (_, Some("amount")) => {
                                super::signature::shape(c, "(amount Q)")?;
                                let a = list(c, "(amount Q)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(amount Q)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Int], "a number")?;
                                Change::Amount(e)
                            }
                            (_, Some("to-player")) => {
                                super::signature::shape(c, "(to-player P)")?;
                                let a = list(c, "(to-player P)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(to-player P)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Player], "a player")?;
                                Change::DamageToPlayer(e)
                            }
                            (_, Some("attacks")) => {
                                super::signature::shape(c, "(attacks P)")?;
                                let a = list(c, "(attacks P)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(attacks P)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Player, Ty::Object, Ty::Target], "a player or a permanent")?;
                                Change::Attacks(e)
                            }
                            (_, Some("plus-tokens")) => {
                                let cl = list(c, "(plus-tokens N (token \"Name\" …))")?;
                                let [_, n, def] = cl else { return err(c, "(plus-tokens N (token \"Name\" …))") };
                                let (e, t) = expr(n, cx)?;
                                expect(n, t, &[Ty::Int], "a number")?;
                                if def.head() != Some("token") {
                                    return err(def, "(token \"Name\" …)");
                                }
                                let mut items = list(def, "(token \"Name\" …)")?.to_vec();
                                items[0] = Sx::Atom("card".into(), def.span());
                                let card = super::compile_card(&Sx::List(items, def.span()), cx.prelude)?;
                                Change::PlusTokens(e, Box::new(card))
                            }
                            (_, Some("with-counters")) => {
                                super::signature::shape(c, "(with-counters KIND Q)")?;
                                let cl = list(c, "(with-counters KIND Q)")?;
                                let ksx = cl.get(1).ok_or_else(|| Error {
                                    message: "(with-counters KIND Q)".into(),
                                    span: c.span(),
                                })?;
                                super::counter_kind_supported(ksx)?;
                                let k = atom(ksx, "counter kind")?;
                                let a = cl.get(2).ok_or_else(|| Error {
                                    message: "(with-counters KIND Q)".into(),
                                    span: c.span(),
                                })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Int], "a number")?;
                                Change::WithCounters(k.to_string(), e)
                            }
                            _ => {
                                return err(
                                    c,
                                    "a change: tapped, attacking, (to ZONE), (amount Q), (with-counters KIND Q)",
                                );
                            }
                        });
                    }
                    // 614.1: a change the event has nothing for would silently do nothing.
                    let enters = pattern.kind == EventKind::Move && pattern.to == Some(ZoneName::Battlefield);
                    for (c, sx) in changes.iter().zip(&al[1..]) {
                        let fits = match c {
                            Change::Tapped
                            | Change::Attacking
                            | Change::Attacks(_)
                            | Change::Prepared
                            | Change::WithCounters(..) => enters,
                            Change::To(..) => pattern.kind == EventKind::Move,
                            Change::DamageToPlayer(_) => pattern.kind == EventKind::Damage,
                            // Not with `:token` (one event per token, as it enters: they are created by then).
                            Change::PlusTokens(..) => {
                                pattern.kind == EventKind::CreateTokens && pattern.object.is_none()
                            }
                            Change::Amount(_) => matches!(
                                pattern.kind,
                                EventKind::Damage
                                    | EventKind::LifeGain
                                    | EventKind::LifeLoss
                                    | EventKind::AddMana
                                    | EventKind::PutCounters
                                    | EventKind::PutPlayerCounters
                                    | EventKind::CreateTokens
                            ),
                        };
                        if !fits {
                            return err(sx, "this change doesn't fit the event the pattern matches (614.1)");
                        }
                    }
                    ReplaceAction::Modify(changes)
                }
                //: (as-enters STMT…)
                //: A `replace` action on an `enters` pattern, "as this enters, …" (614.1c): the statements run,
                //: and their choices are made, before the permanent enters (614.12a); it then enters, and what
                //: `this` remembers or is affected by carries to the permanent. A verb on `this` (other than
                //: `enter-tapped`) would act on the card before it moves, and is refused (400.7).
                "as-enters" => {
                    let outer = core::mem::replace(&mut cx.as_enters, true);
                    let body = nested(&al[1..], cx);
                    cx.as_enters = outer;
                    let body = body?;
                    ReplaceAction::AsEnters(std::sync::Arc::new(Program {
                        header: Header::default(),
                        body,
                        binds: cx.kinds.clone(),
                    }))
                }
                //: (instead STMT…)
                //: A `replace` action: the event doesn't happen and the statements run in its place (614.1a,
                //: 614.6). With no statement, nothing happens instead. A `move` (`exile`, …) of the object whose
                //: move is replaced happens as part of the event it replaces: together with the rest of that
                //: event, as the same discard, sacrifice or resolution, and, onto the battlefield, under the same
                //: player's control; the statements after it run once that event has happened.
                "instead" => {
                    let body = nested(&al[1..], cx)?;
                    ReplaceAction::Instead(std::sync::Arc::new(Program {
                        header: Header::default(),
                        body,
                        binds: cx.kinds.clone(),
                    }))
                }
                other => return err(act, format!("unknown replacement action `{other}`")),
            };
            let binds = cx.kinds.len() as u16;
            Ok(Rule::Replace { pattern, cond, optional, action, binds })
        }),
        //: (trigger-mod PATTERN|any [:of OBJECTS] (suppress)|(additional N))
        //: Changes how events matching PATTERN (`any`: whatever the event) make abilities trigger. `(suppress)`: they don't cause abilities
        //: to trigger. `(additional N)`: an ability they make trigger triggers N more times (603.2d). `:of`:
        //: only abilities of those objects. With `any`, a state trigger too (603.8 has no event). PATTERN can't be
        //: `state`, nor use `:alone` or `:untap-step`, which only a triggered ability reads.
        "trigger-mod" => cx.scoped(|cx| {
            let pat = l.get(1).ok_or_else(|| Error { message: "(trigger-mod PATTERN …)".into(), span: x.span() })?;
            let pattern = if pat.atom() == Some("any") { None } else { Some(pattern(pat, cx)?) };
            if let Some(p) = &pattern {
                pattern_used(pat, p, PatternUse::TriggerMod)?;
            }
            let mut i = 2;
            let mut sources = None;
            if l.get(i).and_then(Sx::atom) == Some(":of") {
                let s = l.get(i + 1).ok_or_else(|| Error { message: ":of OBJECTS".into(), span: x.span() })?;
                let (e, t) = expr(s, cx)?;
                expect(s, t, &[Ty::Objects], "objects")?;
                sources = Some(e);
                i += 2;
            }
            let a = l.get(i).ok_or_else(|| Error { message: "(suppress) or (additional N)".into(), span: x.span() })?;
            if l.len() > i + 1 {
                return err(&l[i + 1], "(trigger-mod PATTERN|any [:of OBJECTS] (suppress)|(additional N)): one action");
            }
            let action = match a.head() {
                Some("suppress") => {
                    super::signature::shape(a, "(suppress)")?;
                    TriggerAction::Suppress
                }
                Some("additional") => TriggerAction::Additional(
                    super::signature::shape(a, "(additional N)")
                        .and_then(|_| list(a, "(additional N)"))?
                        .get(1)
                        .and_then(Sx::atom)
                        .and_then(|n| n.parse().ok())
                        .ok_or_else(|| Error { message: "(additional N)".into(), span: a.span() })?,
                ),
                _ => return err(a, "(suppress) or (additional N)"),
            };
            Ok(Rule::TriggerMod { pattern, sources, action })
        }),
        other => err(x, format!("unknown rule `{other}`")),
    }
}

/// A replacement or prohibition is matched without the event's cause (the kernel's replacement
/// step doesn't read it): a pattern that is only its cause, `(sacrificed …)`, would match every
/// permanent leaving the battlefield. Refused until the cause is checked there.
fn cause_checked(pat: &Sx, p: EventPattern) -> Result<EventPattern, Error> {
    if p.cause == Some(tcg_ir::PatCause::Sacrifice) {
        return err(
            pat,
            "`sacrificed` can't be a replacement's or prohibition's event yet: the cause isn't checked there",
        );
    }
    // Nor does it read whose control a permanent would enter under (`:under`).
    if p.kind == tcg_ir::EventKind::Move && p.players.is_some() {
        return err(pat, "`:under` can't be read by a replacement or prohibition yet: use `(controlled-by …)`");
    }
    Ok(p)
}

/// Where an event pattern is matched. Each place reads a different part of it (step 1d).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PatternUse {
    /// A triggered ability of an object.
    Trigger,
    /// A delayed triggered ability (603.7).
    Delayed,
    /// A trigger modifier (603.2d).
    TriggerMod,
    /// A count of the turn's or game's events (`this-turn`, `last-turn`, `this-game`).
    Count,
    /// A replacement or prevention effect (614.1, 615.1).
    Replace,
    /// A prohibition, "can't" (101.2).
    Forbid,
}

/// Whether a predicate holds only for `this`.
fn is_this(p: &tcg_ir::Pred) -> bool {
    match p {
        tcg_ir::Pred::Is(e) => **e == Expr::This,
        tcg_ir::Pred::And(ps) => ps.iter().any(is_this),
        _ => false,
    }
}

/// A pattern whose kind or options the place it is used in never reads is refused: it would
/// compile and silently never match, or match more than it says.
pub(super) fn pattern_used(pat: &Sx, p: &EventPattern, at: PatternUse) -> Result<(), Error> {
    use PatternUse as U;
    use tcg_ir::{EventKind as K, PatCause as C};
    let head = pat.head().unwrap_or("this pattern");
    // `:when` is judged as the event happens: only where an ability triggers. A count matches the
    // turn's history now, when COND would read the present, not the event's moment.
    if p.when.is_some() && matches!(at, U::Replace | U::Forbid | U::Count) {
        return err(pat, "`:when` is read only where an ability triggers (603.2); use the pattern's PRED or `:if`");
    }
    // 701.19c: whether a destruction could be replaced by regenerating is asked only by a replacement.
    if p.cause == Some(C::Regenerable) && at != U::Replace {
        return err(pat, "`:regeneration` is read only by `replace` (701.19c)");
    }
    // 121.6: a draw that would happen has no card yet.
    if p.kind == K::Draw && p.object.is_some() && matches!(at, U::Replace | U::Forbid) {
        return err(
            pat,
            "`:card` is read only by a triggered ability: a draw that would happen has no card yet (121.6)",
        );
    }
    match at {
        U::Replace | U::Forbid => {
            // 614.1, 101.2: the events the replacement step proposes and matches.
            let replaceable = matches!(
                p.kind,
                K::AddMana
                    | K::Draw
                    | K::LoseGame
                    | K::LifeGain
                    | K::LifeLoss
                    | K::Move
                    | K::PutCounters
                    | K::CreateTokens
                    | K::PutPlayerCounters
                    | K::Untap
                    | K::Damage
            ) || (at == U::Forbid && p.kind == K::WinGame);
            if !replaceable {
                let what = if at == U::Forbid { "forbidden" } else { "replaced" };
                return err(
                    pat,
                    format!("`{head}` can't be {what}: only a triggered ability matches it (614.1, 101.2)"),
                );
            }
            return Ok(());
        }
        U::Trigger | U::Delayed | U::TriggerMod | U::Count => {}
    }
    // 702.95b, 603.10a: a pairing is read on the battlefield now: not of a permanent that left, nor in
    // the turn's history.
    let paired =
        |q: &Option<tcg_ir::Pred>| q.as_ref().is_some_and(|q| has_pred(q, &|x| matches!(x, tcg_ir::Pred::Paired)));
    if (p.from == Some(ZoneName::Battlefield) || at == U::Count) && (paired(&p.object_pred) || paired(&p.source_pred)) {
        return err(
            pat,
            "`paired` of a permanent that left, or in a count, is never read: pairs are read on the battlefield (702.95b)",
        );
    }
    // 502.3: only a replacement or prohibition reads which untap step it is.
    if p.kind == K::Untap && p.cause == Some(C::UntapStep) {
        return err(pat, "`:untap-step` is read only by `forbid` and `replace` (502.3)");
    }
    if at == U::Trigger {
        return Ok(());
    }
    // 121.2: which card was drawn is read as it is drawn.
    if p.kind == K::Draw && p.object.is_some() {
        return err(pat, "`:card` is read only by a triggered ability (121.2)");
    }
    // 603.8: a state trigger is a triggered ability's: nothing else checks its condition.
    if p.kind == K::State {
        return err(pat, "`state` is only a triggered ability's pattern (603.8)");
    }
    // 506.5: the declaration's other attackers are read only where an ability triggers.
    if p.cause == Some(C::Alone) && at != U::Delayed {
        return err(pat, "`:alone` is read only by a triggered ability (506.5)");
    }
    if at == U::Count {
        // 500.8: which added phase a step was in isn't kept in the turn's history.
        if p.phase.is_some() {
            return err(pat, "`:in` can't be counted: which added phase a step was in isn't kept (500.8)");
        }
        // 602.2b: an activated ability that has resolved is no longer matched.
        if p.kind == K::Activated {
            return err(pat, "activated abilities can't be counted yet: resolved ones are no longer matched (602.2b)");
        }
    }
    Ok(())
}
