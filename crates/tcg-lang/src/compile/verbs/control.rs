//! Verbs (arch: language.ir.families): Control and attachment (701.3, 702.95, 724).

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_control(
    head: &str,
    x: &Sx,
    pos: &[&Sx],
    _named: &Named,
    cx: &mut Cx,
) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
        //: (control-next-turn P)
        //: You control that player during their next turn (724.1).
        "control-next-turn" => Verb::ControlNextTurn(typed(0, &[Ty::Player], cx)?),
        //: (unattach OBJECTS)
        //: They become unattached and stay on the battlefield (701.3d).
        "unattach" => Verb::Unattach(objs(0, cx)?),
        //: (attach WHAT OBJECT-OR-PLAYER)
        //: Attach an Aura, Equipment or Fortification to it (701.3a); nothing happens if it can't be attached to
        //: it, already is, or is something else (701.3b).
        "attach" => Verb::Attach { what: typed(0, &[Ty::Object], cx)?, to: typed(1, &[Ty::Object, Ty::Player], cx)? },
        //: (pair A B)
        //: Pair two creatures (soulbond, 702.95a): A and B are one object each.
        "pair" => Verb::Pair(typed(0, &[Ty::Object], cx)?, typed(1, &[Ty::Object], cx)?),
        _ => return Ok(None),
    }))
}
