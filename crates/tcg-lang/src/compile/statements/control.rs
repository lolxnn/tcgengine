//! Statements (arch: language.ir.program): Control flow: optional actions, conditions, repetition, simultaneous actions, payments.

use super::*;

/// The statements of this subfamily (see `stmt`); `None`: not one of them.
pub(super) fn stmt_control(
    head: &str,
    x: &Sx,
    l: &[Sx],
    pos: &[&Sx],
    named: &Named,
    cx: &mut Cx,
) -> Result<Option<Stmt>, Error> {
    Ok(Some(match head {
        //: (may :by P BODY…)
        //: The player chooses whether to do the body, as the effect is applied (608.2d). `as` binds whether
        //: they did.
        "may" => {
            let by = named_expr(named, "by", x, cx, &[Ty::Player])?;
            let body_items: Vec<Sx> = pos.iter().map(|s| (*s).clone()).collect();
            Stmt::May { by, body: nested(&body_items, cx)? }
        }
        //: (if COND THEN… [:else ELSE…])
        //: Do THEN if the condition holds now, ELSE otherwise.
        "if" => {
            let cond_sx = pos.first().ok_or_else(|| Error { message: "(if COND …)".into(), span: x.span() })?;
            let (cond, t) = expr(cond_sx, cx)?;
            expect(cond_sx, t, &[Ty::Bool], "a condition")?;
            let else_at = l.iter().position(|i| i.atom() == Some(":else")).unwrap_or(l.len());
            let then_items: Vec<Sx> = l[2..else_at].to_vec();
            let else_items: Vec<Sx> = l.get(else_at + 1..).map(<[Sx]>::to_vec).unwrap_or_default();
            Stmt::If { cond, then: nested(&then_items, cx)?, otherwise: nested(&else_items, cx)? }
        }
        //: (for-each NAME SET BODY…)
        //: Do the body once for each player, object or target of SET, bound to NAME, in the set's order. SET may
        //: be a number N: N times, NAME counting from 1. `as` binds the objects the body yields.
        "for-each" => {
            let (name, set) = match l {
                [_, n, s, ..] => (n, s),
                _ => return err(x, "(for-each NAME SET BODY…)"),
            };
            let (over, ty) = expr(set, cx)?;
            let elem = match ty {
                Ty::Players => Ty::Player,
                Ty::Objects => Ty::Object,
                Ty::Targets => Ty::Target,
                // (for-each i N BODY…): N times, i = 1..N.
                Ty::Int => Ty::Int,
                _ => return err(set, "for-each ranges over players, objects or a number"),
            };
            let body_items: Vec<Sx> = l[3..].to_vec();
            // Bound by `as`: its body (and a `for-each` inside it) may yield. One a prelude definition
            // writes may be bound where the definition is used.
            let outer = cx.yields;
            cx.yields |= std::mem::take(&mut cx.yield_into) || cx.depth > 0;
            let s = cx.scoped(|cx| {
                let kind = if elem == Ty::Object { BindKind::Live } else { BindKind::Result };
                let bind = cx.bind_name(name, elem, kind, Blank::Allowed)?;
                Ok(Stmt::ForEach { bind, over, body: block(&body_items, cx)? })
            });
            cx.yields = outer;
            s?
        }
        //: (together BODY…)
        //: The body's choices are made in order, then what it does happens at the same time, as one event (101.4,
        //: 608.2e). `as` binds the objects moved. `exile-linked` and `exile-until` are refused inside it (their
        //: links would be lost): collect the objects first, then exile them at once. So is `pay`, which would be
        //: paid before the others choose: make the choices first (`choose … :up-to 1`), then act together. Cards
        //: are drawn after the rest, one at a time (121.2). One inside another is part of its event.
        "together" => {
            let outer = std::mem::replace(&mut cx.together, true);
            let body = nested(&l[1..], cx);
            cx.together = outer;
            let body = body?;
            let text = format!("{body:?}");
            if text.contains("ExileLinked {") || text.contains("ExileUntil(") {
                return err(x, "exile-linked and exile-until inside together would lose their links");
            }
            // 101.4: every choice comes before the actions; a payment would be paid at once.
            if pays(&body) {
                return err(
                    x,
                    "pay (or unless-pays) inside together would be paid at once, before the others choose (101.4): \
                     make the choices first, then do what was chosen in a together",
                );
            }
            Stmt::Together(body)
        }
        //: (cascade-actions PLAYER EXILED)
        //: 702.85b: the actions PLAYER may take "as you cascade" (each `(as-you-cascade NAME …)` rule of the
        //: effects PLAYER controls), with EXILED, the cards this cascade exiled, one after another. The
        //: prelude's cascade runs it after the last card is exiled, before the cast.
        "cascade-actions" => {
            let [p, ex] = pos[..] else { return err(x, "(cascade-actions PLAYER EXILED)") };
            let (player, t) = expr(p, cx)?;
            expect(p, t, &[Ty::Player], "a player")?;
            let (exiled, t) = expr(ex, cx)?;
            expect(ex, t, &[Ty::Objects], "objects")?;
            Stmt::CascadeActions { player, exiled }
        }
        //: (pay (cost …) :by P [:optional])
        //: The player pays the cost during resolution (118.12). `:optional`: they may pay; a player who can't
        //: isn't asked (118.3). `as` binds whether it was paid; the cost's parts bind what was sacrificed,
        //: discarded, exiled, returned or tapped (nothing if it wasn't paid).
        "pay" => {
            let [c] = pos[..] else { return err(x, "(pay (cost …) :by P [:optional])") };
            let cost = cost(c, cx)?;
            Stmt::Pay {
                cost,
                by: named_expr(named, "by", x, cx, &[Ty::Player])?,
                optional: named.contains_key("optional"),
            }
        }
        _ => return Ok(None),
    }))
}
