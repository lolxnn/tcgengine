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
    let fl = list(f, "an ability")?;
    let rest = &fl[1..];
    let mut cx = Cx {
        prelude,
        names: Vec::new(),
        kinds: Vec::new(),
        fresh: 0,
        depth: 0,
        nest: 0,
        modes_any: false,
        modes_any_if: None,
        modes_count: None,
        it: None,
        hidden: hidden.clone(),
        shares: Vec::new(),
        modes: None,
        mode_targets: Vec::new(),
    };
    for (n, t) in params {
        cx.bind(n, *t, BindKind::Result);
    }
    Ok(Some(match f.head().unwrap_or("") {
        "activated" => {
            let cost_form =
                rest.first().ok_or_else(|| Error { message: "(activated (cost …) …)".into(), span: f.span() })?;
            let cost = cost(cost_form, &mut cx)?;
            let mut opts = ActivationOpts::default();
            let mut i = 1;
            while let Some(a) = rest.get(i).and_then(Sx::atom) {
                match a {
                    ":sorcery" => opts.sorcery = true,
                    ":special" => opts.special = true,
                    ":your-turn" => opts.your_turn = true,
                    ":once-each-turn" => opts.once_each_turn = true,
                    ":zone" => {
                        opts.zone = Some(zone(
                            rest.get(i + 1).ok_or_else(|| Error { message: ":zone ZONE".into(), span: f.span() })?,
                        )?);
                        i += 1;
                    }
                    // 602.5b: "Activate only if COND".
                    ":if" => {
                        let v = rest.get(i + 1).ok_or_else(|| Error { message: ":if COND".into(), span: f.span() })?;
                        let (e, t) = expr(v, &mut cx)?;
                        expect(v, t, &[Ty::Bool], "a condition")?;
                        opts.cond = Some(e);
                        i += 1;
                    }
                    _ => break,
                }
                i += 1;
            }
            let program = program_in(&rest[i..], &mut cx)?;
            Ability::Activated { cost, opts, program }
        }
        "static" => {
            let mut opts = StaticOpts::default();
            let mut i = 0;
            while let Some(k) = rest.get(i).and_then(Sx::atom) {
                let v = rest.get(i + 1).ok_or_else(|| Error { message: format!("{k} VALUE"), span: f.span() })?;
                match k {
                    // 113.6b: `:zone any`: it functions wherever the object is.
                    ":zone" if v.atom() == Some("any") => opts.anywhere = true,
                    ":zone" => opts.zone = Some(zone(v)?),
                    // 611.3: (static :if COND RULE…)
                    ":if" => {
                        let (e, t) = expr(v, &mut cx)?;
                        expect(v, t, &[Ty::Bool], "a condition")?;
                        opts.cond = Some(e);
                    }
                    // 116.2d: (static :ignore (cost …) RULE…)
                    ":ignore" => opts.ignore = Some(cost(v, &mut cx)?),
                    _ => return err(&rest[i], "expected :zone, :if or :ignore"),
                }
                i += 2;
            }
            let rules = rest[i..].iter().map(|r| rule(r, &mut cx)).collect::<Result<Vec<_>, _>>()?;
            Ability::Static { opts, rules }
        }
        // 606: (loyalty-ability ±N HEADER… BODY…): sorcery timing, once per turn per permanent.
        "loyalty-ability" => {
            let n: i32 = rest
                .first()
                .and_then(Sx::atom)
                .and_then(|a| a.trim_start_matches('+').replace('\u{2212}', "-").parse().ok())
                .ok_or_else(|| Error { message: "(loyalty-ability ±N …)".into(), span: f.span() })?;
            let program = program_in(&rest[1..], &mut cx)?;
            Ability::Activated {
                cost: Cost { mana: None, parts: vec![CostPart::Loyalty(n)] },
                opts: ActivationOpts { sorcery: true, loyalty: true, ..ActivationOpts::default() },
                program,
            }
        }
        // 702.5: (enchant PRED)
        // (enchant player [PLAYERS]): 702.5d, an Aura that enchants a player.
        "enchant" if rest.first().and_then(Sx::atom) == Some("player") => Ability::EnchantPlayer(match rest.get(1) {
            Some(ps) => {
                let (e, t) = expr(ps, &mut cx)?;
                expect(ps, t, &[Ty::Players], "players")?;
                e
            }
            None => Expr::Players,
        }),
        "enchant" => Ability::Enchant(pred(
            rest.first().ok_or_else(|| Error { message: "(enchant PRED)".into(), span: f.span() })?,
            &mut cx,
        )?),
        // 603: (triggered PATTERN [:once-each-turn] HEADER… BODY…); (one-or-more PATTERN) triggers
        // once per batch (v0.5 §5.6).
        "triggered" => {
            let pat =
                rest.first().ok_or_else(|| Error { message: "(triggered PATTERN …)".into(), span: f.span() })?;
            let mut opts = TriggerOpts::default();
            let mut count_name = None;
            let inner = if pat.head() == Some("one-or-more") {
                opts.per_batch = true;
                const USAGE: &str = "(one-or-more PATTERN [:each-player] [:count NAME])";
                let l = list(pat, USAGE)?;
                let mut j = 2;
                while let Some(a) = l.get(j) {
                    match a.atom() {
                        Some(":each-player") => opts.each_player = true,
                        Some(":count") => {
                            count_name = Some(atom(
                                l.get(j + 1).ok_or_else(|| Error { message: USAGE.into(), span: pat.span() })?,
                                "name",
                            )?);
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
            let pattern = pattern(inner, &mut cx)?;
            if let Some(n) = count_name {
                opts.count = Some(cx.bind(n, Ty::Int, BindKind::Result));
            }
            let mut i = 1;
            while let Some(a) = rest.get(i).and_then(Sx::atom) {
                match a {
                    ":once-each-turn" => opts.once_each_turn = true,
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
                        let (e, t) = expr(c, &mut cx)?;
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
            let program = program_in(&rest[i..], &mut cx)?;
            Ability::Triggered { pattern: Box::new(pattern), opts, program }
        }
        "keyword" => {
            let k = atom(
                rest.first().ok_or_else(|| Error { message: "(keyword NAME)".into(), span: f.span() })?,
                "keyword",
            )?;
            if !prelude.is_keyword(k) {
                return err(f, format!("unknown keyword `{k}`"));
            }
            let want = prelude.keyword_params(k);
            if want.len() != rest.len() - 1 {
                return err(f, format!("keyword `{k}` takes {} argument(s)", want.len()));
            }
            let mut args = Vec::new();
            for (a, t) in rest[1..].iter().zip(want) {
                args.push(keyword_arg(a, t, &mut cx)?);
            }
            Ability::Keyword(k.to_string(), args)
        }
        _ => return Ok(None),
    }))
}

/// A rule template (ir-v2 §8).
pub(super) fn rule(x: &Sx, cx: &mut Cx) -> Result<Rule, Error> {
    let l = list(x, "a rule")?;
    match x.head().unwrap_or("") {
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
            // A keyword the casting rules read from the card before it is a spell (whether and how
            // it can be cast: convoke, flash; kicker, affinity and the face-down family read the
            // card itself) does nothing when granted to spells on the stack: it compiled and
            // silently didn't work ("spells you cast have convoke", census c2). Refused until the
            // casting rules read granted keywords.
            const CASTING: [&str; 8] =
                ["convoke", "delve", "flash", "kicker", "affinity", "morph", "megamorph", "disguise"];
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
                        "granting {k} to spells doesn't work yet: the casting rules read it from the card before it's cast"
                    ),
                );
            }
            Ok(Rule::Affect { set, mods })
        }
        // 601.2f: (cost-increase PRED N), (cost-reduction PRED N): the generic part changes by N.
        "cost-increase" | "cost-reduction" => {
            let head = x.head().unwrap_or("");
            let p = pred(l.get(1).ok_or_else(|| Error { message: format!("({head} PRED N)"), span: x.span() })?, cx)?;
            // N: a number or an expression ("{1} less for each creature on the battlefield").
            let a = l.get(2).ok_or_else(|| Error { message: format!("({head} PRED N)"), span: x.span() })?;
            let (n, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Int], "a number")?;
            let generic = if head == "cost-reduction" { Expr::Sub(Box::new(Expr::Int(0)), Box::new(n)) } else { n };
            Ok(Rule::CostChange { spells: p, generic })
        }
        // (ability-cost-reduction PRED N [:min-one]): "activated abilities of [PRED] cost {N} less
        // to activate" (602.2b); `:min-one`, "this can't reduce the mana to less than one mana".
        "ability-cost-reduction" => {
            let p = pred(
                l.get(1).ok_or_else(|| Error { message: "(ability-cost-reduction PRED N)".into(), span: x.span() })?,
                cx,
            )?;
            let a =
                l.get(2).ok_or_else(|| Error { message: "(ability-cost-reduction PRED N)".into(), span: x.span() })?;
            let (n, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Int], "a number")?;
            let min_one = l.iter().skip(3).any(|a| a.atom() == Some(":min-one"));
            Ok(Rule::AbilityCostChange { sources: p, generic: Expr::Sub(Box::new(Expr::Int(0)), Box::new(n)), min_one })
        }
        "forbid" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(forbid PATTERN)".into(), span: x.span() })?;
            cx.scoped(|cx| Ok(Rule::Forbid(pattern(pat, cx)?)))
        }
        // 614: (replace PATTERN [:if COND] [:may P] ACTION); 615: (prevent PATTERN [:amount Q]).
        "replace" | "prevent" => cx.scoped(|cx| {
            let pat = l.get(1).ok_or_else(|| Error { message: "(replace PATTERN …)".into(), span: x.span() })?;
            let pattern = pattern(pat, cx)?;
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
                        let program = program_in(&l[i + 1..], cx)?;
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
                "modify" => {
                    let mut changes = Vec::new();
                    for c in &al[1..] {
                        changes.push(match (c.atom(), c.head()) {
                            (Some("tapped"), _) => Change::Tapped,
                            // 723.3a: "enters prepared".
                            (Some("prepared"), _) => Change::Prepared,
                            (_, Some("to")) => {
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
                                let a = list(c, "(amount Q)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(amount Q)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Int], "a number")?;
                                Change::Amount(e)
                            }
                            (_, Some("to-player")) => {
                                let a = list(c, "(to-player P)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(to-player P)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Player], "a player")?;
                                Change::DamageToPlayer(e)
                            }
                            (_, Some("with-counters")) => {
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
                            _ => return err(c, "a change: tapped, (to ZONE), (amount Q), (with-counters KIND Q)"),
                        });
                    }
                    ReplaceAction::Modify(changes)
                }
                "as-enters" => {
                    let body = nested(&al[1..], cx)?;
                    ReplaceAction::AsEnters(std::sync::Arc::new(Program {
                        header: Header::default(),
                        body,
                        binds: cx.kinds.clone(),
                    }))
                }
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
        // 603.2d: (trigger-mod PATTERN [:of OBJECTS] (suppress)|(additional N)).
        "trigger-mod" => cx.scoped(|cx| {
            let pat = l.get(1).ok_or_else(|| Error { message: "(trigger-mod PATTERN …)".into(), span: x.span() })?;
            let pattern = pattern(pat, cx)?;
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
            let action = match a.head() {
                Some("suppress") => TriggerAction::Suppress,
                Some("additional") => TriggerAction::Additional(
                    list(a, "(additional N)")?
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
