//! Expressions (arch: language.ir.families): Casting and payment: the mana spent, the costs paid, kicker.

use super::*;

/// The list forms of this subfamily (see `expr`); `None`: not one of them.
pub(super) fn expr_casting(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<(Expr, Ty)>, Error> {
    expr_kit!(head, x, l => one, b);
    Ok(Some(match head {
        //: (mana-spent OBJECT [COLOR|colorless] [:from PRED])
        //: The amount of mana spent to cast the spell, or the spell the permanent was (601.2h, 400.7d): all of
        //: it, or only mana of that color. `:from` counts only mana whose source matched PRED when it was
        //: produced (106.3: "mana from a Treasure"). Yields a number.
        "mana-spent" => {
            let o = l.get(1).ok_or_else(|| Error { message: "(mana-spent X [COLOR])".into(), span: x.span() })?;
            let (e, t) = expr(o, cx)?;
            expect(o, t, &[Ty::Object], "an object")?;
            let (from, rest) = match l.iter().position(|a| a.atom() == Some(":from")) {
                Some(i) => {
                    let p = l.get(i + 1).ok_or_else(|| Error { message: ":from PRED".into(), span: x.span() })?;
                    (Some(source_pred(p, pred(p, cx)?)?), &l[..i])
                }
                None => (None, l),
            };
            if rest.len() > 3 {
                return err(x, "(mana-spent X [COLOR] [:from PRED])");
            }
            let color = match rest.get(2).and_then(Sx::atom) {
                None => None,
                Some("colorless") => Some(5),
                Some(c) => Some(
                    ["white", "blue", "black", "red", "green"]
                        .iter()
                        .position(|n| *n == c)
                        .ok_or_else(|| Error { message: "a color or colorless".into(), span: x.span() })?
                        as u8,
                ),
            };
            (Expr::ManaSpent(b(e), color, from), Ty::Int)
        }
        //: (kicked)
        //: Whether this spell was kicked, or this permanent was a kicked spell (702.33d). Yields yes/no.
        "kicked" => (Expr::Kicked, Ty::Bool),
        //: (times-kicked)
        //: How many times this spell, or the spell this permanent was, was kicked (702.33c, 702.33d). Yields a
        //: number.
        "times-kicked" => (Expr::TimesKicked, Ty::Int),
        //: (colors-spent OBJECT)
        //: The number of colors of mana spent to cast the spell, or the spell the permanent was (105.1, 400.7d):
        //: converge and sunburst (702.44a). Yields a number.
        "colors-spent" => (Expr::ColorsSpent(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (times-paid OBJECT NAME)
        //: How many times the optional cost NAME (`:repeatable`) was paid for the spell, or the spell the permanent
        //: was (702.157a); 0 if it wasn't. Yields a number.
        "times-paid" => {
            let o = one(cx, &[Ty::Object])?;
            let name = l.get(2).ok_or_else(|| Error { message: "(times-paid OBJECT NAME)".into(), span: x.span() })?;
            (Expr::TimesPaid(b(o), atom(name, "a cost name")?.to_string()), Ty::Int)
        }
        //: (paid-with SPELL)
        //: The objects the alternative cost the spell was cast with was paid with (the creature returned, the
        //: cards exiled), as they were then (118.9, 601.2h); on the permanent the spell became too. None if it
        //: wasn't cast with one. `(attack-target (paid-with this))` is what the returned creature attacked.
        //: Yields objects.
        "paid-with" => (Expr::PaidWith(b(one(cx, &[Ty::Object])?)), Ty::Objects),
        //: (mana-potential PLAYER)
        //: An upper bound on the mana the player could have now: their mana pool (106.4) plus one activation of
        //: each mana ability they can activate. The maximum of a "you may pay {X}" choice. Yields a number.
        "mana-potential" => (Expr::ManaPotential(b(one(cx, &[Ty::Player])?)), Ty::Int),
        _ => return Ok(None),
    }))
}
