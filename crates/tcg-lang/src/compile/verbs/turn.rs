//! Verbs (arch: language.ir.families): Turns, phases and combat (500, 506).

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_turn(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
        //: (remove-from-combat OBJECTS)
        //: Remove them from combat (506.4).
        "remove-from-combat" => Verb::RemoveFromCombat(objs(0, cx)?),
        //: (skip-next-combat P)
        //: The player skips their next combat phase (500.11).
        "skip-next-combat" => Verb::SkipNextCombat(typed(0, &[Ty::Player], cx)?),
        //: (end-turn)
        //: End the turn (725.1).
        "end-turn" => Verb::EndTurn,
        //: (extra-turn P)
        //: The player takes an extra turn after this one (500.7).
        "extra-turn" => Verb::ExtraTurn(typed(0, &[Ty::Player], cx)?),
        //: (additional-phases combat|main…)
        //: After this phase, there are these additional phases, in this order ("an additional combat phase
        //: followed by an additional main phase", 500.8); the most recently added come first. `as` binds the
        //: first combat phase among them, for `(step-begins STEP :in PHASE)`.
        "additional-phases" => {
            let mut phases = Vec::new();
            for p in pos {
                phases.push(match p.atom() {
                    Some("combat") => PhaseName::Combat,
                    Some("main") => PhaseName::Main,
                    _ => return err(p, "a phase to add is `combat` or `main` (500.8)"),
                });
            }
            if phases.is_empty() {
                return err(x, "(additional-phases combat|main…)");
            }
            Verb::AddPhases(phases)
        }
        //: (become-saddled OBJECTS [:by CREATURES])
        //: They become saddled until end of turn (702.171a); `:by` records the creatures that saddled them.
        "become-saddled" => Verb::BecomeSaddled(
            objs(0, cx)?,
            match named.get("by").copied().flatten() {
                Some(c) => {
                    let (e, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Object, Ty::Objects], "the creatures that saddled it")?;
                    Some(e)
                }
                None => None,
            },
        ),
        _ => return Ok(None),
    }))
}
