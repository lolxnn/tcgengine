//! Expressions (arch: language.ir.families): History: what happened this turn and this game.

use super::*;

/// The list forms of this subfamily (see `expr`); `None`: not one of them.
pub(super) fn expr_history(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<(Expr, Ty)>, Error> {
    expr_kit!(head, x, l => one, b);
    Ok(Some(match head {
        //: (cast-before SPELL)
        //: The number of other spells cast before the spell this turn, by any player: the storm count (702.40a).
        //: Yields a number.
        "cast-before" => (Expr::CastBefore(b(one(cx, &[Ty::Object])?)), Ty::Int),
        //: (excess-damage OBJECT)
        //: The excess damage most recently dealt to the permanent, "the excess damage dealt this way" (120.10):
        //: 0 when the most recent damage dealt to it had none.
        //: Yields a number.
        "excess-damage" => (Expr::ExcessDamage(b(one(cx, &[Ty::Object, Ty::Objects, Ty::Target])?)), Ty::Int),
        //: (times-resolved-this-turn)
        //: In a resolving ability: how many times this ability of this object has resolved this turn, this
        //: resolution included (608.2): "if this is the second time this ability has resolved this turn" is
        //: `(= (times-resolved-this-turn) 2)`. An ability that didn't resolve (countered, its targets illegal,
        //: 608.2b; its intervening "if" false, 603.4) isn't counted, and the object a permanent becomes after a
        //: zone change counts from none (400.7). Yields a number.
        "times-resolved-this-turn" => (Expr::TimesResolvedThisTurn, Ty::Int),
        //: (action-times PLAYER ACTION)
        //: How many times the player takes the keyword action they would take once: 1, changed by
        //: `(repeat-action ACTION N)` (614.1a). Yields a number.
        "action-times" => {
            let p = one(cx, &[Ty::Player])?;
            let a = l.get(2).and_then(Sx::atom);
            let a = a.ok_or_else(|| Error { message: "(action-times P ACTION)".into(), span: x.span() })?;
            (Expr::ActionTimes(b(p), a.to_string()), Ty::Int)
        }
        //: (attacked-this-combat PLAYER)
        //: The players PLAYER attacked with a creature this combat (508.1b, 702.121a); attacking a planeswalker or
        //: battle isn't attacking a player. Yields players.
        "attacked-this-combat" => (Expr::AttackedThisCombat(b(one(cx, &[Ty::Player])?)), Ty::Players),
        //: (this-turn PATTERN [:total EXPR])
        //: The number of this turn's events matching the event pattern, written as a trigger's is ("creatures
        //: that died this turn"); the names it binds are local to it. Yields a number. `:total EXPR`: instead,
        //: the sum of EXPR over those events, with the pattern's names bound to each event's objects as the
        //: event found them (608.2i): "the total mana value of other spells you've cast this turn" is
        //: `(this-turn (casts s (not (is this)) :by you) :total (mana-value s))`, a spell's {X} counted as
        //: chosen (202.3e).
        "this-turn" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(this-turn PATTERN)".into(), span: x.span() })?;
            match l.get(2).and_then(Sx::atom) {
                Some(":total") => {
                    let ex = l
                        .get(3)
                        .ok_or_else(|| Error { message: "(this-turn PATTERN :total EXPR)".into(), span: x.span() })?;
                    let (p, e) = cx.scoped(|cx| {
                        let p = pattern(pat, cx)?;
                        pattern_used(pat, &p, PatternUse::Count)?;
                        let (e, t) = expr(ex, cx)?;
                        expect(ex, t, &[Ty::Int], "a number")?;
                        Ok((p, e))
                    })?;
                    (Expr::ThisTurnTotal(Box::new(p), Box::new(e)), Ty::Int)
                }
                Some(o) => return err(x, format!("(this-turn PATTERN [:total EXPR]): unknown option {o}")),
                None => {
                    let p = cx.scoped(|cx| pattern(pat, cx))?;
                    pattern_used(pat, &p, PatternUse::Count)?;
                    (Expr::ThisTurn(Box::new(p)), Ty::Int)
                }
            }
        }
        //: (this-game PATTERN)
        //: The number of this game's events matching the event pattern, from its first turn ("you've cast
        //: another spell named … this game"); the names it binds are local to it. Yields a number.
        "this-game" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(this-game PATTERN)".into(), span: x.span() })?;
            let p = cx.scoped(|cx| pattern(pat, cx))?;
            pattern_used(pat, &p, PatternUse::Count)?;
            (Expr::ThisGame(Box::new(p)), Ty::Int)
        }
        //: (last-turn PATTERN)
        //: The number of the previous turn's events matching the event pattern; the names it binds are local to
        //: it. Yields a number. On the first turn there is no previous turn: a comparison with it is false.
        "last-turn" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(last-turn PATTERN)".into(), span: x.span() })?;
            let p = cx.scoped(|cx| pattern(pat, cx))?;
            pattern_used(pat, &p, PatternUse::Count)?;
            (Expr::LastTurn(Box::new(p)), Ty::Int)
        }
        //: (life-gained-this-turn PLAYERS)
        //: The total life those players gained this turn (119.3). Yields a number.
        "life-gained-this-turn" => (Expr::LifeThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?), true), Ty::Int),
        //: (life-lost-this-turn PLAYERS)
        //: The total life those players lost this turn (119.3), damage dealt to them included (120.3a). Yields a
        //: number.
        "life-lost-this-turn" => (Expr::LifeThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?), false), Ty::Int),
        //: (dealt-damage-this-turn PLAYERS)
        //: Whether any of those players was dealt damage this turn (bloodthirst, 702.54a). Yields yes/no.
        "dealt-damage-this-turn" => (Expr::DealtDamageThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Bool),
        //: (commander-casts PLAYERS-OR-OBJECTS)
        //: How many times those players have cast their commanders from the command zone this game (903.8), or,
        //: given commanders, how many times those have been cast from it (702.124d). Yields a number.
        "commander-casts" => {
            (Expr::CommanderCasts(b(one(cx, &[Ty::Player, Ty::Players, Ty::Object, Ty::Objects])?)), Ty::Int)
        }
        _ => return Ok(None),
    }))
}
