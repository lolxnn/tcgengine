//! Expressions (ir-v2 §8): Values and arithmetic: literals, bindings, numbers, comparisons, connectives.

use super::*;

/// The list forms of this subfamily (see `expr`); `None`: not one of them.
pub(super) fn expr_values(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<(Expr, Ty)>, Error> {
    expr_kit!(head, x, l => one, b);
    Ok(Some(match head {
        //: (when COND SET)
        //: SET (objects or players) if COND holds, else nothing: a set that exists only under a condition
        //: ("search target opponent's library", only if you can search: 701.23a). Yields SET's kind.
        "when" => {
            let c = l.get(1).ok_or_else(|| Error { message: "(when COND SET)".into(), span: x.span() })?;
            let s = l.get(2).ok_or_else(|| Error { message: "(when COND SET)".into(), span: x.span() })?;
            let (ce, ct) = expr(c, cx)?;
            expect(c, ct, &[Ty::Bool], "a condition")?;
            let (se, st) = expr(s, cx)?;
            expect(s, st, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], "objects or players")?;
            (Expr::When(b(ce), b(se)), st)
        }
        //: (some-player NAME PLAYERS COND)
        //: Whether COND holds for some player of the set, each bound to NAME in turn. Yields yes/no. A player of
        //: the set who has left the game counts when COND reads turn history ("if an opponent lost life this
        //: turn", 800.4i), never for what they are now.
        //: (max-over NAME SET EXPR)
        //: The greatest value of EXPR over a set of players or objects, each bound to NAME in turn; 0 for an
        //: empty set. Yields a number.
        //: (sum-over NAME SET EXPR)
        //: The sum of EXPR over a set of players or objects, each bound to NAME in turn. Yields a number.
        "some-player" | "max-over" | "sum-over" => {
            let [_, n, set, body] = l else { return err(x, format!("({head} NAME SET EXPR)")) };
            let (over, t) = expr(set, cx)?;
            let elem = match (head, t) {
                (_, Ty::Players) => Ty::Player,
                ("max-over" | "sum-over", Ty::Objects) => Ty::Object,
                _ => return err(set, "players (or objects for max-over / sum-over)"),
            };
            let kind = if elem == Ty::Object { BindKind::Live } else { BindKind::Result };
            cx.scoped(|cx| {
                let bind = cx.bind_name(n, elem, kind, Blank::Allowed)?;
                let (e, t) = expr(body, cx)?;
                match head {
                    "some-player" => {
                        expect(body, t, &[Ty::Bool], "a condition")?;
                        Ok((Expr::SomePlayer { bind, over: b(over), cond: b(e) }, Ty::Bool))
                    }
                    "max-over" => {
                        expect(body, t, &[Ty::Int], "a number")?;
                        Ok((Expr::MaxOver { bind, over: b(over), value: b(e) }, Ty::Int))
                    }
                    _ => {
                        expect(body, t, &[Ty::Int], "a number")?;
                        Ok((Expr::SumOver { bind, over: b(over), value: b(e) }, Ty::Int))
                    }
                }
            })?
        }
        //: (mana-times COST N)
        //: The mana cost N times over, as one cost: "[cost] for each age counter" (702.24a). Yields a mana cost.
        "mana-times" => {
            let (m, n) = (l.get(1), l.get(2));
            let (Some(m), Some(n)) = (m, n) else { return err(x, "(mana-times COST N)") };
            let (me, mt) = expr(m, cx)?;
            expect(m, mt, &[Ty::Mana], "a mana cost")?;
            let (ne, nt) = expr(n, cx)?;
            expect(n, nt, &[Ty::Int], "a number")?;
            (Expr::ManaTimes(b(me), b(ne)), Ty::Mana)
        }
        //: (not COND)
        //: Whether the condition is false. Yields yes/no.
        "not" => (Expr::Not(b(one(cx, &[Ty::Bool])?)), Ty::Bool),
        //: (share TARGETS T)
        //: The part of a divided amount announced for the target T, one of the divided target slot TARGETS
        //: (601.2d). Yields a number.
        "share" => {
            let [_, ts, t] = l else { return err(x, "(share TARGETS T)") };
            let (te, _) = expr(ts, cx)?;
            let Expr::Var(b0) = te else { return err(ts, "a divided target binding") };
            let shares = cx
                .shares
                .iter()
                .find(|p| p.0 == b0)
                .map(|p| p.1)
                .ok_or_else(|| Error { message: "that target slot has no division".into(), span: ts.span() })?;
            let (target, _) = expr(t, cx)?;
            (Expr::Share { shares, target: b(target) }, Ty::Int)
        }
        "+" | "-" | "*" | "/" | "<" | "<=" | "=" | ">=" | ">" => {
            let [_, a, c] = l else { return err(x, format!("({head} A B)")) };
            let (ea, ta) = expr(a, cx)?;
            let (ec, tc) = expr(c, cx)?;
            expect(a, ta, &[Ty::Int], "a number")?;
            expect(c, tc, &[Ty::Int], "a number")?;
            match head {
                "+" => (Expr::Add(b(ea), b(ec)), Ty::Int),
                "-" => (Expr::Sub(b(ea), b(ec)), Ty::Int),
                "*" => (Expr::Mul(b(ea), b(ec)), Ty::Int),
                "/" => (Expr::Div(b(ea), b(ec)), Ty::Int),
                op => (Expr::Compare(cmp(op), b(ea), b(ec)), Ty::Bool),
            }
        }
        //: (and COND…)
        //: Whether every condition is true. Yields yes/no.
        //: (or COND…)
        //: Whether at least one condition is true. Yields yes/no.
        "and" | "or" => {
            let mut parts = Vec::new();
            for a in &l[1..] {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Bool], "a condition")?;
                parts.push(e);
            }
            (if head == "and" { Expr::And(parts) } else { Expr::Or(parts) }, Ty::Bool)
        }
        _ => return Ok(None),
    }))
}
