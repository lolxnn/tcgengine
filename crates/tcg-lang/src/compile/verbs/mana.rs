//! Verbs (arch: language.ir.families): Mana (106).

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_mana(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
        //: (add-mana P MANA [:times N] [:only PRED] [:rider (PRED MOD…)] [:until end-of-turn|end-of-combat] [:when-spent (PRED BODY…)])
        //: Add mana to the player's pool (106.4). MANA is symbols (`{G}{G}`, `{C}`), `(one-of W U B R G)` for one
        //: mana of a chosen color, `(one-of-identity PLAYERS)`, or `(one-of-produced OBJECTS [:colors])`: one
        //: mana of a type (`:colors`: of a color) that one of those permanents could produce (106.7), or
        //: `(one-of-colors OBJECTS)`: of a color one of those objects has ("any color among legendary creatures
        //: you control", "any of the exiled card's colors"; none if they're colorless, read as they last
        //: existed if gone), or
        //: `(color-mana ARG…)`: of a color among ARG… (a mana symbol, part of the color identity, or a color
        //: index 0..5 W U B R G C, which isn't: "mana of the chosen color", 903.4), the player choosing; or
        //: `(one-of-tapped-for OBJECT)`: of a type that permanent's tap for mana produced ("any type that land
        //: produced"; in a `(becomes-tapped x … :for-mana)` trigger, which resolves after that mana ability, 605.4a). `:times`
        //: adds it N times; `:only` restricts what it may be spent on (106.6). `:rider (PRED MOD…)`: a spell matching
        //: PRED it's spent on gets the modifications (106.6: "and that spell can't be countered"). `:until`:
        //: "until end of turn, you don't lose this mana as steps and phases end" (an exception to 106.4).
        //: `:when-spent (PRED BODY…)`: "when that mana is spent to cast a [PRED] spell, BODY": a triggered ability
        //: of the mana ability's source (603.7a), which triggers as that mana is spent on a spell matching PRED; in
        //: BODY, `it` is that spell and the program's other names keep their values. MANA is then one mana, without
        //: `:times`. Mana spent on an ability, or lost, triggers nothing (106.6).
        "add-mana" => {
            let who = typed(0, &[Ty::Player], cx)?;
            let m = pos.get(1).ok_or_else(|| Error { message: "(add-mana P MANA)".into(), span: x.span() })?;
            // The mana specs read inline, checked against their shapes (an extra argument was ignored).
            let spec = match m.head() {
                Some("one-of-identity") => Some("(one-of-identity P)"),
                Some("one-of-tapped-for") => Some("(one-of-tapped-for OBJECT)"),
                Some("one-of-produced") => Some("(one-of-produced OBJECTS [:colors])"),
                Some("one-of-colors") => Some("(one-of-colors OBJECTS)"),
                _ => None,
            };
            if let Some(s) = spec {
                super::signature::shape(m, s)?;
            }
            let mana = match m.head() {
                // (one-of-identity P): 903.4, a color of P's commanders' identity.
                Some("one-of-identity") => {
                    let a = list(m, "(one-of-identity P)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(one-of-identity P)".into(), span: m.span() })?;
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Player, Ty::Players], "players")?;
                    ManaSpec::Identity(e)
                }
                // (one-of-produced OBJECTS [:colors]): 106.7.
                // (color-mana ARG…): one mana of a color among the args, symbols or color indexes.
                Some("color-mana") => {
                    let ml = list(m, "(color-mana ARG…)")?;
                    if ml.len() < 2 {
                        return err(m, "(color-mana ARG…): a mana symbol or a color index (0..5 W U B R G C)");
                    }
                    let mut args = Vec::new();
                    for a in &ml[1..] {
                        let (e, t) = expr(a, cx)?;
                        expect(a, t, &[Ty::Int, Ty::Mana], "a mana symbol or a color index")?;
                        args.push(e);
                    }
                    ManaSpec::Colors(args)
                }
                // (one-of-colors OBJECTS): a color those objects have.
                Some("one-of-colors") => {
                    let a = list(m, "(one-of-colors OBJECTS)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(one-of-colors OBJECTS)".into(), span: m.span() })?;
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Object, Ty::Objects], "objects")?;
                    ManaSpec::ColorsOf(e)
                }
                // (one-of-tapped-for OBJECT): a type that permanent's tap for mana just produced.
                Some("one-of-tapped-for") => {
                    let a = list(m, "(one-of-tapped-for OBJECT)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(one-of-tapped-for OBJECT)".into(), span: m.span() })?;
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Object], "an object")?;
                    ManaSpec::TappedFor(e)
                }
                Some("one-of-produced") => {
                    let ml = list(m, "(one-of-produced OBJECTS [:colors])")?;
                    let a = ml.get(1).ok_or_else(|| Error {
                        message: "(one-of-produced OBJECTS [:colors])".into(),
                        span: m.span(),
                    })?;
                    let (e, t) = expr(a, cx)?;
                    expect(a, t, &[Ty::Object, Ty::Objects], "objects")?;
                    let colors = match ml.get(2) {
                        None => false,
                        Some(f) if f.atom() == Some(":colors") => true,
                        Some(f) => return err(f, ":colors"),
                    };
                    ManaSpec::CouldProduce { of: e, colors }
                }
                Some("one-of") => {
                    let mut colors = Vec::new();
                    for c in &list(m, "one-of")?[1..] {
                        colors.push(match atom(c, "color")? {
                            "W" => 0,
                            "U" => 1,
                            "B" => 2,
                            "R" => 3,
                            "G" => 4,
                            _ => return err(c, "W U B R or G"),
                        });
                    }
                    ManaSpec::OneOf(colors)
                }
                // 106.1b: {C} is colorless mana; produced, it's the generic part of the spec.
                Some(_) | None if m.atom().is_some_and(|a| a.contains("{C}")) => {
                    let text = m.atom().unwrap_or("");
                    let c = text.matches("{C}").count() as u32;
                    let rest = text.replace("{C}", "");
                    let mut cost = if rest.is_empty() {
                        tcg_ir::ManaCost::default()
                    } else {
                        tcg_ir::ManaCost::parse(&rest)
                            .ok_or_else(|| Error { message: format!("unsupported mana {text}"), span: m.span() })?
                    };
                    cost.generic += c;
                    ManaSpec::Exactly(cost)
                }
                _ => ManaSpec::Exactly(mana(m)?),
            };
            let times = match named.get("times").copied().flatten() {
                Some(q) => {
                    let (e, t) = expr(q, cx)?;
                    expect(q, t, &[Ty::Int], "a number")?;
                    Some(e)
                }
                None => None,
            };
            let only = match named.get("only").copied().flatten() {
                Some(q) => Some(pred(q, cx)?),
                None => None,
            };
            // :rider (PRED MOD…): what a spell matching PRED this mana is spent on gets.
            let rider = match named.get("rider").copied().flatten() {
                Some(q) => {
                    let ql = list(q, ":rider (PRED MOD…)")?;
                    let (p, ms) = ql
                        .split_first()
                        .ok_or_else(|| Error { message: ":rider (PRED MOD…)".into(), span: q.span() })?;
                    let p = pred(p, cx)?;
                    let saved = cx.it.replace(Ty::Object);
                    let mods =
                        ms.iter().map(|m| super::modifications::modification(m, cx)).collect::<Result<Vec<_>, _>>();
                    cx.it = saved;
                    Some((p, mods?))
                }
                None => None,
            };
            let until = match named.get("until").copied().flatten() {
                None => None,
                Some(q) => Some(match atom(q, "end-of-turn or end-of-combat")? {
                    "end-of-turn" => tcg_ir::ManaLasts::EndOfTurn,
                    "end-of-combat" => tcg_ir::ManaLasts::EndOfCombat,
                    _ => return err(q, "end-of-turn or end-of-combat"),
                }),
            };
            // :when-spent (PRED BODY…): a triggered ability that triggers as this mana is spent on a spell
            // matching PRED, `it` that spell (603.7a).
            let when_spent = match named.get("when-spent").copied().flatten() {
                Some(q) => {
                    let ql = list(q, ":when-spent (PRED BODY…)")?;
                    let [p, body @ ..] = ql else { return err(q, ":when-spent (PRED BODY…)") };
                    if body.is_empty() {
                        return err(q, ":when-spent (PRED BODY…): what the triggered ability does");
                    }
                    // (One mana: "that mana" spent on two spells, or twice on one, would trigger per unit.)
                    let one = match &mana {
                        ManaSpec::Exactly(c) => c.generic + c.colored.iter().sum::<u32>() == 1,
                        _ => true,
                    };
                    if !one || times.is_some() {
                        return err(q, ":when-spent is for one mana: its ability triggers for each unit spent");
                    }
                    let spells = pred(p, cx)?;
                    let saved = cx.it.take();
                    let r = cx.scoped(|cx| {
                        let spell = cx.bind("it", Ty::Object, BindKind::Result);
                        let body = super::statements::block(body, cx)?;
                        let header = tcg_ir::Header::default();
                        Ok((spell, std::sync::Arc::new(tcg_ir::Program { header, body, binds: cx.kinds.clone() })))
                    });
                    cx.it = saved;
                    let (spell, program) = r?;
                    Some(Box::new(tcg_ir::WhenSpent { spells, spell, program }))
                }
                None => None,
            };
            Verb::AddMana { who, mana, times, only, rider, until, when_spent }
        }
        _ => return Ok(None),
    }))
}
