//! Verbs (arch: language.ir.families): Damage and life (120, 119, 104).

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_damage(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
        //: (remove-damage OBJECTS)
        //: Remove all damage marked on them (a part of regeneration, 701.19a).
        "remove-damage" => Verb::RemoveDamage(objs(0, cx)?),
        //: (win-game P)
        //: The player wins the game (104.2b), also if an opponent can't lose.
        "win-game" => Verb::WinGame(typed(0, &[Ty::Player], cx)?),
        //: (lose-game P)
        //: The player loses the game (104.3e) and leaves it (104.5, 800.4a); one who can't lose doesn't (101.2).
        //: Several at once ("each opponent loses the game"): `(together (for-each p PLAYERS (lose-game p)))`,
        //: one batch, so they lose together and, if no one is left, the game is a draw (104.4a).
        "lose-game" => Verb::LoseGame(typed(0, &[Ty::Player], cx)?),
        //: (damage SOURCE N TARGET [:unpreventable])
        //: The source deals N damage to the object, player or target (120.1), not to a permanent that isn't a
        //: creature, planeswalker or battle (120.1a); `:unpreventable` is "can't be prevented" (615.12).
        "damage" => Verb::Damage {
            source: typed(0, &[Ty::Object], cx)?,
            amount: typed(1, &[Ty::Int], cx)?,
            to: typed(2, &[Ty::Object, Ty::Player, Ty::Target], cx)?,
            unpreventable: named.contains_key("unpreventable"),
        },
        //: (gain-life P N)
        //: The player gains N life (119.3).
        "gain-life" => Verb::GainLife { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        //: (lose-life P N)
        //: The player loses N life (119.3).
        "lose-life" => Verb::LoseLife { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        _ => return Ok(None),
    }))
}
