//! Expressions (arch: language.ir.families): Votes and designations: votes, the monarch, the city's blessing, day and night.

use super::*;

/// The list forms of this subfamily (see `expr`); `None`: not one of them.
pub(super) fn expr_votes(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<(Expr, Ty)>, Error> {
    expr_kit!(head, x, l => one, b);
    Ok(Some(match head {
        //: (designation-value OBJECT NAME)
        //: The value the object's designation of that name was given with (701.37c: the X of "monstrosity X");
        //: 0 if it doesn't have the designation. Yields a number.
        "designation-value" => {
            let o = one(cx, &[Ty::Object, Ty::Objects])?;
            let n =
                l.get(2).ok_or_else(|| Error { message: "(designation-value OBJECT NAME)".into(), span: x.span() })?;
            (Expr::DesignationValue(b(o), atom(n, "a designation")?.to_string()), Ty::Int)
        }
        //: (has-city-blessing PLAYER)
        //: Whether the player has the city's blessing (702.131c). Yields yes/no.
        "has-city-blessing" => (Expr::HasCityBlessing(b(one(cx, &[Ty::Player])?)), Ty::Bool),
        //: (votes VOTE [CHOICE] [:by P])
        //: The number of votes of the vote bound by `(as v (vote …))` (701.38): for CHOICE (one of its options in
        //: words, or an object or player it was for), cast by P; with neither, all of them. "If grace gets more
        //: votes" is `(> (votes v grace) (votes v condemnation))`; "for each money vote, … the voter" is
        //: `(for-each p (players) (for-each _ (votes v money :by p) …))`. Yields a number.
        "votes" => {
            const SHAPE: &str = "(votes VOTE [CHOICE] [:by P])";
            let (v, words, kind) = vote_named(l.get(1), x, cx)?;
            let (pos, named) = super::args(&l[2..], &[]);
            let choice = match pos[..] {
                [] => None,
                [c] => Some(b(match &words {
                    Some(words) => {
                        let w = atom(c, "an option of the vote")?;
                        let i = words.iter().position(|o| o == w).ok_or_else(|| Error {
                            message: format!("`{w}` isn't an option of the vote: {}", words.join(", ")),
                            span: c.span(),
                        })?;
                        Expr::Int(i as i64)
                    }
                    None => {
                        let (e, t) = expr(c, cx)?;
                        expect(c, t, &[kind], "what the vote is for")?;
                        e
                    }
                })),
                _ => return err(x, SHAPE),
            };
            let by = match named.get("by").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(b(e))
                }
                None => None,
            };
            named.finish(x)?;
            (Expr::VotesFor { votes: b(v), choice, by }, Ty::Int)
        }
        //: (most-voted VOTE)
        //: The objects or players with the most votes, or tied for the most, in a vote for objects or players
        //: (701.38): "each permanent with the most votes or tied for most votes". Yields objects or players.
        "most-voted" => {
            let (v, words, kind) = vote_named(l.get(1), x, cx)?;
            if words.is_some() || l.len() != 2 {
                return err(
                    x,
                    "(most-voted VOTE): of a vote for objects or players (options are compared with `votes`)",
                );
            }
            (Expr::MostVoted(b(v)), if kind == Ty::Player { Ty::Players } else { Ty::Objects })
        }
        //: (is-monarch PLAYER)
        //: Whether the player is the monarch (726.1). Yields yes/no.
        "is-monarch" => (Expr::IsMonarch(b(one(cx, &[Ty::Player])?)), Ty::Bool),
        //: (is-day)
        //: Whether it is day (732.1): false while it is neither day nor night, as the game starts. "If it's neither
        //: day nor night" is `(not (or (is-day) (is-night)))`. Yields yes/no.
        "is-day" => (Expr::IsDayNight(false), Ty::Bool),
        //: (is-night)
        //: Whether it is night (732.1); false while it is neither. Yields yes/no.
        "is-night" => (Expr::IsDayNight(true), Ty::Bool),
        _ => return Ok(None),
    }))
}
