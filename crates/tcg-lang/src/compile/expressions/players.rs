//! Expressions (arch: language.ir.families): Players: who, their life, whose turn it is.

use super::*;

/// The list forms of this subfamily (see `expr`); `None`: not one of them.
pub(super) fn expr_players(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<(Expr, Ty)>, Error> {
    expr_kit!(head, x, l => one, b);
    Ok(Some(match head {
        //: (some-player NAME PLAYERS COND)
        //: Whether COND holds for some player of the set, each bound to NAME in turn. Yields yes/no. A player of
        //: the set who has left the game counts when COND reads turn history ("if an opponent lost life this
        //: turn", 800.4i), never for what they are now.
        "some-player" => {
            let [_, n, set, body] = l else { return err(x, "(some-player NAME PLAYERS COND)") };
            let (over, t) = expr(set, cx)?;
            if t != Ty::Players {
                return err(set, "players");
            }
            cx.scoped(|cx| {
                let bind = cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Allowed)?;
                let (e, t) = expr(body, cx)?;
                expect(body, t, &[Ty::Bool], "a condition")?;
                Ok((Expr::SomePlayer { bind, over: b(over), cond: b(e) }, Ty::Bool))
            })?
        }
        //: (players)
        //: Every player still in the game, in turn order from the active player (101.4). Yields players.
        "players" => (Expr::Players, Ty::Players),
        //: (players-from P)
        //: Every player still in the game, in turn order starting with P ("starting with you, each player …",
        //: 101.4). Yields players.
        "players-from" => (Expr::PlayersFrom(b(one(cx, &[Ty::Player])?)), Ty::Players),
        //: (defending-players)
        //: Every defending player of this combat, in turn order: one with two players (506.2), each opponent
        //: the active player may attack otherwise (802.2). Yields players.
        "defending-players" => (Expr::DefendingPlayers, Ty::Players),
        //: (except PLAYERS PLAYERS)
        //: The first players without the second, "each other opponent". Yields players.
        "except" => {
            let mut part = |i: usize| -> Result<Expr, Error> {
                let a = l.get(i).ok_or_else(|| Error { message: "(except PLAYERS PLAYERS)".into(), span: x.span() })?;
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Player, Ty::Players], "players")?;
                Ok(e)
            };
            let (a, c) = (part(1)?, part(2)?);
            (Expr::PlayersExcept(b(a), b(c)), Ty::Players)
        }
        //: (opponents [PLAYER])
        //: The opponents of the player (default: you): every other player in the game (102.2). Yields players.
        "opponents" => {
            let of = if l.len() > 1 { one(cx, &[Ty::Player])? } else { Expr::You };
            (Expr::Opponents(b(of)), Ty::Players)
        }
        // A target that may be a player ("target player or planeswalker"): a player is their own
        // ("creatures controlled by that player or by that planeswalker's controller").
        //: (controller-of OBJECT)
        //: The controller of the object (110.2), as it last existed if it has left (608.2h); given a target that
        //: is a player, that player. Yields a player.
        "controller-of" => (Expr::ControllerOf(b(one(cx, &[Ty::Object, Ty::Target])?)), Ty::Player),
        //: (owner-of OBJECT)
        //: The owner of the object (108.3), as it last existed if it has left (608.2h). Yields a player.
        "owner-of" => (Expr::OwnerOf(b(one(cx, &[Ty::Object])?)), Ty::Player),
        //: (active-player)
        //: The player whose turn it is (102.1). Yields a player.
        "active-player" => (Expr::ActivePlayer, Ty::Player),
        //: (your-turn)
        //: Whether you are the active player, "during your turn" (102.1). Yields yes/no.
        "your-turn" => (Expr::YourTurn, Ty::Bool),
        //: (starting-life PLAYER)
        //: The player's starting life total (103.4): 20, or the variant's (40 in Commander, 103.4c). Yields a
        //: number.
        "starting-life" => (Expr::StartingLife(b(one(cx, &[Ty::Player])?)), Ty::Int),
        //: (cost-opponent OBJECT NAME)
        //: The opponent chosen as the optional cost NAME (`:opponent`) was paid for the spell, or the permanent
        //: it became (702.174a); no player if it wasn't. Yields a player.
        "cost-opponent" => {
            let o = one(cx, &[Ty::Object])?;
            let name =
                l.get(2).ok_or_else(|| Error { message: "(cost-opponent OBJECT NAME)".into(), span: x.span() })?;
            (Expr::CostOpponent(b(o), atom(name, "a cost name")?.to_string()), Ty::Player)
        }
        //: (defending-player [ATTACKER])
        //: The player the attacker (default: this creature) attacks or was attacking, or who controls the
        //: planeswalker it attacks (506.2, 802.2a). Without an attacker and with this not attacking: the only
        //: defending player, none if there are several; in a spell, which never attacks, it is refused at load.
        //: Yields a player.
        "defending-player" if l.len() > 1 => (Expr::DefendingPlayerOf(b(one(cx, &[Ty::Object])?)), Ty::Player),
        "defending-player" => (Expr::DefendingPlayer, Ty::Player),
        //: (during STEP)
        //: Whether the current step or main phase is the named one (500.1). Yields yes/no.
        "during" => {
            let st = l.get(1).ok_or_else(|| Error { message: "(during STEP)".into(), span: x.span() })?;
            (Expr::During(step_named(st)?), Ty::Bool)
        }
        //: (players-or OBJECTS [PLAYERS])
        //: A set of targets to choose from: any player (of PLAYERS), or one of the objects ("any target", 115.4;
        //: "target player or planeswalker"; "target opponent or …" with `(opponents)`). Yields targets. Only a
        //: `target` slot's set: anywhere else its players would be dropped, and it is refused.
        "players-or" => {
            // 115.4: only a target slot reads the players; as a value they would be dropped.
            if !cx.target_set {
                return err(x, "`players-or` is a set of targets: only a `target` slot reads its players (115.4)");
            }
            let a = l.get(1).ok_or_else(|| Error { message: "(players-or OBJECTS)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Objects], "objects")?;
            if let Some(p) = l.get(2) {
                let (players, t) = expr(p, cx)?;
                expect(p, t, &[Ty::Player, Ty::Players], "players")?;
                return Ok(Some((Expr::PlayersAmongOr { players: b(players), objects: b(e) }, Ty::Targets)));
            }
            (Expr::PlayersOrObjects { players: true, objects: b(e) }, Ty::Targets)
        }
        //: (commanders-of PLAYERS)
        //: Those players' commanders, in whatever zone they are (903.3e). Yields objects.
        "commanders-of" => (Expr::CommandersOf(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Objects),
        //: (life-can-change PLAYER)
        //: Whether the player's life total can change: no "life total can't change" rule applies to them. An
        //: exchange involving a life total needs it (119.7, 119.8, 701.12a). Yields yes/no.
        "life-can-change" => (Expr::LifeCanChange(b(one(cx, &[Ty::Player])?)), Ty::Bool),
        //: (life-can-become PLAYER N)
        //: Whether the player's life total can become N: equal to it now, or the life it takes to get
        //: there can be gained (no "can't gain life", 119.7) or lost (no "can't lose life", 119.8),
        //: and their life total can change. An exchange of life totals needs it for both players
        //: (701.12a, 701.12c, 701.12g). Yields yes/no.
        "life-can-become" => {
            let (p, pt) = expr(
                l.get(1).ok_or_else(|| Error { message: "(life-can-become PLAYER N)".into(), span: x.span() })?,
                cx,
            )?;
            expect(&l[1], pt, &[Ty::Player], "a player")?;
            let (n, nt) = expr(
                l.get(2).ok_or_else(|| Error { message: "(life-can-become PLAYER N)".into(), span: x.span() })?,
                cx,
            )?;
            expect(&l[2], nt, &[Ty::Int], "a number")?;
            if l.len() > 3 {
                return Err(Error { message: "(life-can-become PLAYER N) takes two arguments".into(), span: x.span() });
            }
            (Expr::LifeCanBecome(b(p), b(n)), Ty::Bool)
        }
        //: (life PLAYER)
        //: The player's life total. Yields a number.
        "life" => (Expr::Life(b(one(cx, &[Ty::Player])?)), Ty::Int),
        //: (enchanted-player)
        //: The player this Aura is attached to (303.4b); none if there is none. Yields a player.
        "enchanted-player" => (Expr::EnchantedPlayer, Ty::Player),
        _ => return Ok(None),
    }))
}
