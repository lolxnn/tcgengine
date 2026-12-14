//! Verbs (arch: language.ir.families): The stack: countering, retargeting, casting and playing (601, 701.6, 115.7).

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_stack(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
        //: (play-free CARD [:as-spell PRED])
        //: Play it now without paying its mana cost: as a land (305.1; on your turn with a land play left,
        //: 305.2), or cast (601.2b); of a card with several faces, you choose which, a land face too (701.18b,
        //: 712.9). Where the text says "cast", write `:as-spell any`: never as a land.
        //: `:as-spell`: only as a spell that matches the predicate (601.3e): each face it could be cast as is
        //: judged as the spell it would become ("a spell with mana value 3 or less", "if the resulting spell's mana
        //: value is less"); choose the card with the predicate `as-spell`. `as` binds the spell.
        "play-free" => Verb::PlayFree(typed(0, &[Ty::Object], cx)?, as_spell_opt(named, cx)?),
        //: (cast-paying CARD (cost …) [:as-spell PRED])
        //: Cast it now, paying that cost rather than its mana cost (608.2g; madness), as any face it could be cast
        //: as. `:as-spell` as for `play-free`. `as` binds the spell.
        "cast-paying" => {
            let c = pos.get(1).ok_or_else(|| Error { message: "(cast-paying X (cost …))".into(), span: x.span() })?;
            Verb::CastPaying(typed(0, &[Ty::Object], cx)?, super::costs::cost(c, cx)?, as_spell_opt(named, cx)?)
        }
        //: (retarget SPELL OBJECT [:all])
        //: Change a target of the spell or ability to that object, if it's another legal target; you choose
        //: which one, if several can be changed (115.7a-b). `:all`: every target that can be ("the copy
        //: targets that creature").
        "retarget" => Verb::Retarget {
            spell: typed(0, &[Ty::Object], cx)?,
            to: typed(1, &[Ty::Object], cx)?,
            all: named.contains_key("all"),
        },
        //: (counter SPELL [:to ZONE])
        //: Counter the spell or ability (701.6a); `:to exile` puts it there instead of the graveyard.
        "counter" => Verb::Counter(
            typed(0, &[Ty::Object], cx)?,
            match named.get("to").copied().flatten() {
                Some(z) => Some(zone(z)?),
                None => None,
            },
        ),
        _ => return Ok(None),
    }))
}
