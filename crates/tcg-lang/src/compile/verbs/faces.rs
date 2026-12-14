//! Verbs (arch: language.ir.families): Faces and status: transforming, turning face up or down, phasing, tapping, preparing, doors.

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_faces(head: &str, x: &Sx, pos: &[&Sx], _named: &Named, cx: &mut Cx) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
        //: (phase-out OBJECTS)
        //: They phase out (702.26a).
        "phase-out" => Verb::PhaseOut(objs(0, cx)?),
        //: (transform OBJECTS)
        //: Turn each double-faced permanent's other face up (701.27a); a daybound or nightbound one
        //: transforms only as it becomes night or day, never by this (702.145b, 702.145e).
        "transform" => Verb::Transform(objs(0, cx)?),
        //: (turn-face-down OBJECTS)
        //: Turn them face down (708.2), not double-faced ones (712.13); those who knew the cards still do.
        "turn-face-down" => Verb::TurnFace { objs: objs(0, cx)?, down: true },
        //: (manifest CARDS)
        //: Put each onto the battlefield face down as a 2/2 creature (701.40a).
        "manifest" => Verb::PutFaceDown { objs: objs(0, cx)?, cloak: false },
        //: (cloak CARDS)
        //: As manifest, with ward {2} (701.58a).
        "cloak" => Verb::PutFaceDown { objs: objs(0, cx)?, cloak: true },
        //: (turn-face-up OBJECTS)
        //: Turn them face up (708.8); an instant or sorcery card is revealed and stays face down (701.40g).
        "turn-face-up" => Verb::TurnFace { objs: objs(0, cx)?, down: false },
        //: (encode CARD CREATURE)
        //: Exile the card encoded on the creature (702.99a-b), which `(encoded-on CARD)` then reads. Nothing
        //: happens if the card is a spell not represented by a card (a copy, 702.99a) or the creature isn't
        //: a creature on the battlefield; a card already in exile is encoded where it is.
        "encode" => Verb::Encode { card: typed(0, &[Ty::Object], cx)?, on: typed(1, &[Ty::Object], cx)? },
        //: (tap OBJECTS)
        //: Tap them (701.26a).
        "tap" => Verb::Tap(objs(0, cx)?),
        //: (prepare OBJECTS)
        //: They become prepared (723.3a).
        "prepare" => Verb::Prepare(objs(0, cx)?),
        //: (unprepare OBJECTS)
        //: They become unprepared (723.3b).
        "unprepare" => Verb::Unprepare(objs(0, cx)?),
        //: (untap OBJECTS)
        //: Untap them (701.26b).
        "untap" => Verb::Untap(objs(0, cx)?),
        _ => return Ok(None),
    }))
}
