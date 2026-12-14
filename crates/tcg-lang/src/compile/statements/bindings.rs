//! Statements (arch: language.ir.bindings): Bindings: naming results and values.

use super::*;

/// The statements of this subfamily (see `stmt`); `None`: not one of them.
pub(super) fn stmt_bindings(
    head: &str,
    x: &Sx,
    _l: &[Sx],
    pos: &[&Sx],
    _named: &Named,
    cx: &mut Cx,
) -> Result<Option<Stmt>, Error> {
    Ok(Some(match head {
        //: (as NAME STATEMENT)
        //: Run the statement and bind its result to NAME. A verb or a `together`: the objects it moved or made,
        //: as they became (400.7), drew, tapped, untapped or put counters on (not what moved because of that, 610.3); damage, life gained or lost: the amount; a coin flip: whether it was won; a
        //: die: the number rolled; `may`, `pay`: whether it was done; `for-each`: the objects its body yielded.
        //: Inside `together`, `as` on a verb other than a cast is refused: its events join the one event (101.4).
        "as" if pos.get(1).and_then(|i| i.head()) == Some("each-may") => each_may(pos[1], Some(pos[0]), cx)?,
        //: (each-may NAME PLAYERS BODY…)
        //: "Each opponent may …": each player of PLAYERS, in turn order starting with the active player, chooses
        //: whether to do the body (NAME is that player), then all who chose to do it at once (101.4: choices first,
        //: then the actions, as one event). `as` binds the players who chose to: "for each opponent who does" is
        //: `(count ys)`, "each opponent who doesn't" `(except (opponents) ys)`. A payment in the body is refused
        //: (it would be paid before the others choose).
        "each-may" => each_may(x, None, cx)?,
        //: (vote [:from P] (:options (WORD…) | :for SET) [:secret])
        //: 701.38a: each player, starting with P and in turn order, votes for one of the options (words naming
        //: the effects that follow) or one of the objects or players of SET (read for each voter, `you` being the
        //: vote's controller). 701.38d: a player with additional votes (`extra-vote`) casts them as they vote.
        //: Each vote is made known as it is cast (the voters after know it); `:secret` ("each player secretly
        //: votes, then those votes are revealed"): no player starts it (the active player is asked first) and the
        //: votes are revealed together once all have voted. Bound by `as`: `(as v (vote …))`, read by `votes`
        //: and `most-voted`.
        "vote" => return err(x, "a vote is read through what it binds: (as v (vote …)) (701.38)"),
        "as" => {
            let [name, inner] = pos[..] else { return err(x, "(as NAME STATEMENT)") };
            let mut inner_out = Vec::new();
            cx.yield_into = inner.head() == Some("for-each");
            let compiled = stmt(inner, cx, &mut inner_out);
            cx.yield_into = false;
            compiled?;
            let [s] = <[Stmt; 1]>::try_from(inner_out)
                .map_err(|_| Error { message: "`as` binds one statement".into(), span: inner.span() })?;
            // 101.4: inside a `together`, a verb's events join the one event: nothing binds them alone
            // (a cast isn't one of them).
            if cx.together && matches!(&s, Stmt::Verb(v) if !matches!(v, Verb::PlayFree(..) | Verb::CastPaying(..))) {
                return err(x, "`as` on a verb inside `together` is never bound: bind the `together` itself (101.4)");
            }
            let (ty, kind) = match &s {
                Stmt::Verb(Verb::Damage { .. } | Verb::GainLife { .. } | Verb::LoseLife { .. }) => {
                    (Ty::Int, BindKind::Result)
                }
                Stmt::Verb(Verb::CopySpell { .. } | Verb::CopyCard(_)) => (Ty::Object, BindKind::Moved),
                Stmt::Verb(Verb::FlipCoin(_) | Verb::EnterWithCounters(..)) => (Ty::Bool, BindKind::Result),
                Stmt::Verb(Verb::RollDie(..) | Verb::AddPhases(_)) => (Ty::Int, BindKind::Result),
                Stmt::Verb(_) | Stmt::Together(_) => (Ty::Objects, BindKind::Moved),
                Stmt::ForEach { .. } => (Ty::Objects, BindKind::Live),
                Stmt::May { .. } | Stmt::Pay { .. } => (Ty::Bool, BindKind::Result),
                _ => return err(inner, "`as` binds a verb, may, pay, together or for-each"),
            };
            let bind = cx.bind_name(name, ty, kind, Blank::Refused)?;
            Stmt::As { bind, stmt: Box::new(s) }
        }
        //: (let NAME EXPR)
        //: Bind NAME to the value the expression has now.
        "let" => {
            let [name, e] = pos[..] else { return err(x, "(let NAME EXPR)") };
            let (expr, ty) = expr(e, cx)?;
            let kind = if matches!(ty, Ty::Object | Ty::Objects) { BindKind::Live } else { BindKind::Result };
            let bind = cx.bind_name(name, ty, kind, Blank::Refused)?;
            Stmt::Let { bind, expr }
        }
        //: (yield OBJECTS)
        //: In a `for-each` bound by `as`: add these objects to the set that `as` binds. Anywhere else it is refused
        //: (a `for-each` a prelude definition writes counts as bound: it may be where the definition is used).
        "yield" => {
            let [e] = pos[..] else { return err(x, "(yield EXPR)") };
            if !cx.yields {
                return err(x, "`yield` outside a `for-each` bound by `as` adds to nothing");
            }
            let (v, t) = expr(e, cx)?;
            expect(e, t, &[Ty::Object, Ty::Objects], "objects")?;
            Stmt::Yield(v)
        }
        //: (remember VALUE)
        //: (remember OBJECTS)
        //: This object remembers the value, a choice made as it enters (614.12a); `(chosen)` reads it. Objects
        //: (what was sacrificed as it entered, 607.2) are added to those it remembers, and read by
        //: `(remembered-objects this)`. An object remembers a value or objects, not both.
        "remember" => {
            let [v] = pos[..] else { return err(x, "(remember VALUE)") };
            let (e, t) = expr(v, cx)?;
            expect(v, t, &[Ty::Int, Ty::Object, Ty::Objects], "a value or objects")?;
            Stmt::Remember(e)
        }
        _ => return Ok(None),
    }))
}
