//! Verbs (arch: language.ir.families): Designations and chance: the monarch, the city's blessing, day and night, keyword actions, coins and dice.

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_designations(
    head: &str,
    x: &Sx,
    pos: &[&Sx],
    named: &Named,
    cx: &mut Cx,
) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
        //: (flip-coin P)
        //: The player flips a coin (705.1); `as` binds whether they won the flip.
        "flip-coin" => Verb::FlipCoin(typed(0, &[Ty::Player], cx)?),
        //: (roll-die P N)
        //: The player rolls an N-sided die (706.2); `as` binds the number rolled.
        "roll-die" => Verb::RollDie(typed(0, &[Ty::Player], cx)?, typed(1, &[Ty::Int], cx)?),
        //: (get-city-blessing P)
        //: The player gets the city's blessing for the rest of the game (702.131a).
        "get-city-blessing" => Verb::GetCityBlessing(typed(0, &[Ty::Player], cx)?),
        //: (become-monarch P)
        //: The player becomes the monarch (726.1).
        "become-monarch" => Verb::BecomeMonarch(typed(0, &[Ty::Player], cx)?),
        //: (become-day)
        //: It becomes day (732.1): from night, "night becomes day" (732.1a); from neither, the first designation.
        //: Nothing happens if it is day already. As it becomes day, each nightbound permanent back face up
        //: transforms (702.145e).
        "become-day" => Verb::BecomeDayNight(false),
        //: (become-night)
        //: It becomes night (732.1), as `become-day`; as it does, each daybound permanent front face up transforms
        //: (702.145b).
        "become-night" => Verb::BecomeDayNight(true),
        //: (designate OBJECTS NAME [VALUE])
        //: They get the designation NAME, a marker that lasts until they leave the battlefield and isn't
        //: copiable (701.37b, 701.54b), with a number read by `designation-value` (1 if omitted).
        "designate" => {
            let n = pos
                .get(1)
                .ok_or_else(|| Error { message: "(designate OBJECTS NAME [VALUE])".into(), span: x.span() })?;
            let v = if pos.len() > 2 { typed(2, &[Ty::Int], cx)? } else { Expr::Int(1) };
            Verb::Designate(objs(0, cx)?, atom(n, "a designation")?.to_string(), Some(v))
        }
        //: (undesignate OBJECTS NAME)
        //: They lose the designation NAME.
        "undesignate" => {
            let n = pos.get(1).ok_or_else(|| Error { message: "(undesignate OBJECTS NAME)".into(), span: x.span() })?;
            Verb::Designate(objs(0, cx)?, atom(n, "a designation")?.to_string(), None)
        }
        //: (keyword-action P NAME [OBJECT] [:with OTHER])
        //: Records that the player performed that keyword action, for "whenever you scry" triggers (701.22d);
        //: with OBJECT, that the object performed it ("whenever a creature you control connives", 701.50f);
        //: `:with`, the other object the action involved (the creature an exploit sacrificed, 702.110b),
        //: read by the `:with` of `performs` and `acts`.
        "keyword-action" => {
            let n = pos
                .get(1)
                .ok_or_else(|| Error { message: "(keyword-action P NAME [OBJECT])".into(), span: x.span() })?;
            let o = if pos.len() > 2 { Some(typed(2, &[Ty::Object], cx)?) } else { None };
            let with = match named.get("with").copied().flatten() {
                Some(w) => {
                    let (e, t) = expr(w, cx)?;
                    expect(w, t, &[Ty::Object, Ty::Objects], "the other object")?;
                    Some(e)
                }
                None => None,
            };
            Verb::KeywordAction(typed(0, &[Ty::Player], cx)?, atom(n, "an action")?.to_string(), o, with)
        }
        _ => return Ok(None),
    }))
}
