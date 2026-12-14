//! Modifications (arch: language.ir.families): Combat rules: attacking and blocking (508, 509).

use super::*;

/// The list forms of this subfamily (see `modification`); `None`: not one of them.
pub(super) fn modification_combat(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<Mod>, Error> {
    mod_kit!(head, x, l => num, types, words);
    Ok(Some(match head {
        //: (cant-attack [:defender | :unless NAME CONDITION])
        //: Objects: these creatures can't attack (508.1c). `:defender` is the restriction of defender (702.3b),
        //: which `attacks-despite-defender` lifts. `:unless` forbids attacking a player, or a planeswalker they
        //: control, for whom CONDITION, with NAME bound to that player, is false.
        "cant-attack" => match l.get(1).and_then(Sx::atom) {
            None => Mod::CantAttack,
            Some(":defender") => Mod::CantAttackDefender,
            Some(":unless") => {
                let [_, _, n, c] = l else { return err(x, "(cant-attack :unless NAME CONDITION)") };
                cx.scoped(|cx| {
                    let bind = cx.bind_name(n, Ty::Player, BindKind::Result, Blank::Allowed)?;
                    let (cond, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Bool], "a condition")?;
                    Ok(Mod::CantAttackUnless { bind, cond })
                })?
            }
            Some(_) => return err(&l[1], "(cant-attack [:defender | :unless NAME CONDITION])"),
        },
        //: (attacks-despite-defender)
        //: Objects: they can attack as though they didn't have defender: it lifts `(cant-attack :defender)`
        //: (702.3b), no other restriction.
        "attacks-despite-defender" => Mod::AttacksDespiteDefender,
        //: (assign-as-though-unblocked)
        //: Objects: when one of these attackers is blocked, its controller may have it assign its combat damage
        //: as though it weren't blocked, to what it attacks (510.1b) instead of to its blockers (510.1c).
        "assign-as-though-unblocked" => Mod::AssignAsThoughUnblocked,
        //: (damage-by-toughness)
        //: Objects: each of these creatures assigns combat damage equal to its toughness rather than its power
        //: (an exception to 510.1a). Its power doesn't change, and other damage it deals isn't affected.
        "damage-by-toughness" => Mod::DamageByToughness,
        //: (may-exert-as-attacks)
        //: Objects: "you may exert this creature as it attacks" (701.43d): an optional cost to attack, its
        //: controller asked as it is declared an attacker (508.1g) and the exert paid with the other costs to
        //: attack (508.1h-j). "When you do" is `(triggered (performs x (is this) :action exert) …)`, linked to
        //: it (607.2h): a card with this has no other way to exert itself. "If this creature hasn't been
        //: exerted this turn, you may …" is a `:if` on its static.
        "may-exert-as-attacks" => Mod::MayExertAsAttacks,
        //: (attack-tax PLAYER (cost …) [:player-only])
        //: Objects: each of these creatures can't attack PLAYER, or a planeswalker they control, unless its
        //: controller pays the cost; it is added to the total cost to attack (508.1h), and no requirement
        //: forces paying it (508.1d). `:player-only`: attacking that player only, not their planeswalkers
        //: ("creatures can't attack you unless …").
        "attack-tax" => {
            const USAGE: &str = "(attack-tax PLAYER (cost …) [:player-only])";
            let (p, c, player_only) = match l {
                [_, p, c] => (p, c, false),
                [_, p, c, o] if o.atom() == Some(":player-only") => (p, c, true),
                _ => return err(x, USAGE),
            };
            let (player, t) = expr(p, cx)?;
            expect(p, t, &[Ty::Player], "a player")?;
            Mod::AttackTax { player, cost: cost(c, cx)?, player_only }
        }
        //: (cant-block)
        //: Objects: these creatures can't block (509.1b).
        "cant-block" => Mod::CantBlock,
        //: (block-additional [N])
        //: Objects: each can block N more creatures each combat than the one it normally can (509.1a); N is a
        //: number, 1 if omitted, and several of these add up.
        "block-additional" => Mod::BlockAdditional(match l.get(1) {
            None => Expr::Int(1),
            Some(n) => {
                let (e, t) = expr(n, cx)?;
                expect(n, t, &[Ty::Int], "a number")?;
                e
            }
        }),
        //: (block-restriction PRED)
        //: Objects: these attackers can't be blocked except by creatures matching PRED (509.1b); flying is `(or
        //: (has flying) (has reach))` (702.9b). In PRED, `it` is the attacker: `(not (power > (power it)))`.
        "block-restriction" => Mod::BlockRestriction(pred(
            l.get(1).ok_or_else(|| Error { message: "(block-restriction PRED)".into(), span: x.span() })?,
            cx,
        )?),
        //: (unblockable)
        //: Objects: these attackers can't be blocked (509.1b).
        "unblockable" => Mod::Unblockable,
        //: (can-block-only PRED)
        //: Objects: these creatures can block only attackers matching PRED (509.1b).
        "can-block-only" => Mod::CanBlockOnly(pred(
            l.get(1).ok_or_else(|| Error { message: "(can-block-only PRED)".into(), span: x.span() })?,
            cx,
        )?),
        //: (lure)
        //: Objects: all creatures able to block one of these attackers do so (a blocking requirement on each,
        //: 509.1c).
        "lure" => Mod::MustBeBlockedByAll,
        //: (must-be-blocked)
        //: Objects: each of these attackers must be blocked if able, by at least one creature (509.1c).
        "must-be-blocked" => Mod::MustBeBlocked,
        //: (must-attack [OBJECT|PLAYER])
        //: Objects: these creatures attack each combat if able (508.1d); with an argument, they attack that
        //: player or that planeswalker if able. A cost to attack is never paid for it.
        "must-attack" => match l.get(1) {
            None => Mod::MustAttack(None),
            Some(a) => {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Object, Ty::Player], "an object or a player")?;
                Mod::MustAttack(Some(e))
            }
        },
        //: (goaded PLAYERS)
        //: Objects: these creatures are goaded by PLAYERS: each attacks each combat if able, and attacks a
        //: player other than those if able (701.15b). The prelude's `(goad X)` writes it.
        "goaded" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(goaded PLAYERS)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player, Ty::Players], "the goading player")?;
            Mod::Goaded(e)
        }
        //: (must-attack-other-than PLAYERS)
        //: Objects: these creatures attack each combat if able and attack a player other than PLAYERS if able
        //: (508.1d), without being goaded (Kardur, Doomscourge). Each such effect is its own requirement.
        "must-attack-other-than" => {
            let a =
                l.get(1).ok_or_else(|| Error { message: "(must-attack-other-than PLAYERS)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player, Ty::Players], "players")?;
            Mod::MustAttackOtherThan(e)
        }
        //: (must-block [ATTACKER])
        //: Objects: these creatures block ATTACKER (an object, or several) if able; without ATTACKER, they
        //: block if able, whichever attacker ("blocks each combat if able", "blocks this turn if able"; 509.1c).
        "must-block" => match l.get(1) {
            None => Mod::MustBlockAny,
            Some(a) => {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Object, Ty::Objects], "an attacker")?;
                Mod::MustBlock(e)
            }
        },
        //: (min-blockers N)
        //: Objects: these attackers can't be blocked except by N or more creatures, N a literal number
        //: (509.1b); menace is 2 (702.111b). Of several, the largest counts.
        "min-blockers" => Mod::MinBlockers(
            l.get(1)
                .and_then(Sx::atom)
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| Error { message: "(min-blockers N)".into(), span: x.span() })?,
        ),
        _ => return Ok(None),
    }))
}
