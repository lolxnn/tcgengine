//! Statements (arch: language.ir.program): Effects and later abilities: continuous effects, delayed and reflexive triggers.

use super::*;

/// The statements of this subfamily (see `stmt`); `None`: not one of them.
pub(super) fn stmt_effects(
    head: &str,
    x: &Sx,
    l: &[Sx],
    _pos: &[&Sx],
    _named: &Named,
    cx: &mut Cx,
) -> Result<Option<Stmt>, Error> {
    Ok(Some(match head {
        //: (delayed PATTERN [:once] [:this-turn] [:next-turn] [:forever] [:if COND] (target …)… BODY…)
        //: Create a delayed triggered ability, which keeps this program's bindings (603.7). Its lifetime is
        //: always stated (603.7b: once, unless the text states a duration): `:once`: it triggers the next time
        //: only; `:this-turn`: each time until this turn ends; `:next-turn`: during the next turn only (with
        //: `:once`, the first time in it); `:forever`: each time, for the rest of the game (alone). With none of
        //: them it is refused. `:if`: an
        //: intervening "if" (603.4): it triggers only if COND holds as the event happens (a `:once` ability that
        //: didn't trigger keeps waiting), and does nothing if COND doesn't hold as it resolves. Its targets are
        //: chosen as it is put on the stack (603.3d).
        "delayed" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(delayed PATTERN …)".into(), span: x.span() })?;
            cx.scoped(|cx| {
                let pattern = pattern(pat, cx)?;
                pattern_used(pat, &pattern, PatternUse::Delayed)?;
                let mut i = 2;
                let (mut once, mut this_turn, mut next_turn, mut forever) = (false, false, false, false);
                let mut cond = None;
                while let Some(a) = l.get(i).and_then(Sx::atom) {
                    match a {
                        ":once" => once = true,
                        ":this-turn" => this_turn = true,
                        ":next-turn" => next_turn = true,
                        ":forever" => forever = true,
                        ":if" => {
                            let c =
                                l.get(i + 1).ok_or_else(|| Error { message: ":if COND".into(), span: l[i].span() })?;
                            let (e, t) = expr(c, cx)?;
                            expect(c, t, &[Ty::Bool], "a condition")?;
                            cond = Some(e);
                            i += 1;
                        }
                        _ => return err(&l[i], ":once, :this-turn, :next-turn, :forever or :if"),
                    }
                    i += 1;
                }
                if forever && (once || this_turn || next_turn) {
                    return err(
                        x,
                        "(delayed …): `:forever` is the whole lifetime: not with :once, :this-turn or :next-turn",
                    );
                }
                if !(forever || once || this_turn || next_turn) {
                    return err(
                        x,
                        "(delayed …) states its lifetime: :once, :this-turn, :next-turn or :forever (603.7b: a delayed \
                         triggered ability triggers only once unless it has a stated duration)",
                    );
                }
                let mut header = Header { cond, ..Header::default() };
                while let Some(f) = l.get(i).filter(|f| f.head() == Some("target")) {
                    let earlier: Vec<Bind> = header.targets.iter().map(|t| t.bind).collect();
                    header.targets.push(target_form(f, cx, &earlier)?);
                    i += 1;
                }
                // (Its body runs later, when `this` is what the object became: not `as-enters`'.)
                let outer = std::mem::replace(&mut cx.as_enters, false);
                let body = block(&l[i..], cx);
                cx.as_enters = outer;
                let body = body?;
                let program = std::sync::Arc::new(Program { header, body, binds: cx.kinds.clone() });
                Ok(Stmt::Delayed { pattern, once, this_turn, next_turn, program })
            })?
        }
        //: (reflexive (target …)… BODY…)
        //: A reflexive triggered ability, "when you do" (603.12): it triggers as this statement runs, so it is
        //: written where the action is known to have been done (inside the `if` that tests it). Its targets are
        //: chosen as it is put on the stack.
        "reflexive" => cx.scoped(|cx| {
            let mut header = Header::default();
            let mut i = 1;
            while let Some(f) = l.get(i).filter(|f| f.head() == Some("target")) {
                let earlier: Vec<Bind> = header.targets.iter().map(|t| t.bind).collect();
                header.targets.push(target_form(f, cx, &earlier)?);
                i += 1;
            }
            let body = block(&l[i..], cx)?;
            let program = std::sync::Arc::new(Program { header, body, binds: cx.kinds.clone() });
            Ok(Stmt::Reflexive { program })
        })?,
        //: (effect :end-of-turn | :forever | :until-your-next-turn | :until-end-of-your-next-turn
        //:   | :until-your-next-end-step | :until-control-lost | (:during-next-turn-of P) | (:through-next-untap-of P)
        //:   | (:next-time [:this-turn]) | (:while COND) RULE…)
        //: Create a continuous effect with these rules that lasts for the duration (611.2a); the objects it
        //: affects are fixed as it begins (611.2c). `:end-of-turn` ends in the cleanup step (514.2);
        //: `:until-your-next-end-step` as your next end step begins (513.1; not the one under way);
        //: `(:next-time)` is used up the first time it applies (615.8, 701.19a), and its rules are `replace` or
        //: `prevent`; `(:while COND)` is "for as long as", and doesn't resume once COND fails (611.2b).
        //: `:until-control-lost` ends the first time no object it affects is under your control, following a
        //: spell onto the battlefield (400.7a; suspend's haste, 702.62a): one of its rules affects objects.
        "effect" => {
            let d = l.get(1).ok_or_else(|| Error { message: "(effect DURATION RULE…)".into(), span: x.span() })?;
            // A duration given as a list is checked against its shape (an option too many was ignored).
            let shape = match d.head() {
                Some(":during-next-turn-of") => Some("(:during-next-turn-of P)"),
                Some(":through-next-untap-of") => Some("(:through-next-untap-of P)"),
                Some(":next-time") => Some("(:next-time [:this-turn])"),
                Some(":while") => Some("(:while COND)"),
                _ => None,
            };
            if let Some(s) = shape {
                super::signature::shape(d, s)?;
            }
            let duration = match (d.atom(), d.head()) {
                (Some(":end-of-turn"), _) => Duration::EndOfTurn,
                (Some(":forever"), _) => Duration::Forever,
                (Some(":until-your-next-turn"), _) => Duration::UntilYourNextTurn,
                (Some(":until-end-of-your-next-turn"), _) => Duration::ThroughYourNextTurn,
                (Some(":until-control-lost"), _) => Duration::UntilControlLost,
                (Some(":until-your-next-end-step"), _) => Duration::UntilYourNextEndStep,
                (_, Some(":during-next-turn-of")) => {
                    let p = list(d, "(:during-next-turn-of P)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(:during-next-turn-of P)".into(), span: d.span() })?;
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Duration::DuringNextTurnOf(e)
                }
                (_, Some(":through-next-untap-of")) => {
                    let p = list(d, "(:through-next-untap-of P)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(:through-next-untap-of P)".into(), span: d.span() })?;
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Duration::ThroughNextUntapOf(e)
                }
                (_, Some(":next-time")) => Duration::NextTime {
                    this_turn: list(d, "(:next-time)")?[1..].iter().any(|a| a.atom() == Some(":this-turn")),
                },
                (_, Some(":while")) => {
                    let c = list(d, "(:while COND)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(:while COND)".into(), span: d.span() })?;
                    let (e, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Bool], "a condition")?;
                    Duration::While(e)
                }
                _ => return err(x, "(effect :end-of-turn|:forever|(:next-time [:this-turn])|(:while COND) RULE…)"),
            };
            let mut on_objects = false;
            let rules = l[2..]
                .iter()
                .map(|r| {
                    cx.affected = None;
                    let rule = rule(r, cx);
                    on_objects |= matches!(rule, Ok(Rule::Affect { .. })) && cx.affected == Some(Ty::Object);
                    rule
                })
                .collect::<Result<Vec<_>, _>>()?;
            // 611.2c: an effect's spells would be those on the stack as it begins: "spells you cast" is a static's.
            if rules.iter().any(
                |r| matches!(r, Rule::Affect { mods, .. } if mods.iter().any(|m| matches!(m, Mod::SpellsHave(..)))),
            ) {
                return err(
                    x,
                    "`spells-have` is for a static ability: an effect's spells would be fixed as it begins (611.2c)",
                );
            }
            // 615.8, 701.19a: only a replacement or prevention is used up as it applies.
            if matches!(duration, Duration::NextTime { .. }) && !rules.iter().all(|r| matches!(r, Rule::Replace { .. }))
            {
                return err(
                    x,
                    "`(:next-time)` lasts until a replacement or prevention applies: its rules must be `replace` or `prevent` (615.8)",
                );
            }
            // 611.2a: "until you lose control of it" ends when no object it affects is yours: an
            // effect that affects no object would end at once.
            // 601.2b, 106.3: an optional cost and "spend only mana from …" are read from a card's own
            // static abilities, never from an effect.
            if rules.iter().any(|r| {
                matches!(r, Rule::Affect { mods, .. }
                    if mods.iter().any(|m| matches!(m, Mod::OptionalCost { .. } | Mod::SpendOnlyFrom(_))))
            }) {
                return err(
                    x,
                    "`optional-cost` and `spend-only-from` are read from a card's own static abilities, not an effect (601.2b, 106.3)",
                );
            }
            if duration == Duration::UntilControlLost && !on_objects {
                return err(
                    x,
                    "`:until-control-lost` needs a rule that affects objects: it ends when none is yours (611.2a)",
                );
            }
            Stmt::Effect { duration, rules }
        }
        _ => return Ok(None),
    }))
}
