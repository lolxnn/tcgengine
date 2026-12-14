//! Modifications (arch: language.ir.families): Copy and control: layers 1 and 2 (613.1a-b).

use super::*;

/// The list forms of this subfamily (see `modification`); `None`: not one of them.
pub(super) fn modification_copy(head: &str, x: &Sx, l: &[Sx], cx: &mut Cx) -> Result<Option<Mod>, Error> {
    mod_kit!(head, x, l => num, types, words);
    Ok(Some(match head {
        //: (copy-of OBJECT [:except MOD…])
        //: Objects: each becomes a copy of OBJECT, taking its copiable values (707.2), in layer 1 (613.1a). The
        //: exceptions become part of the copiable values (707.9b): only add-types, add-subtypes, remove-
        //: supertypes, grant-own, set-base-pt with literal numbers, and add-ability of a keyword with literal
        //: arguments.
        "copy-of" => {
            let a = l
                .get(1)
                .ok_or_else(|| Error { message: "(copy-of OBJECT [:except MOD…])".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Object], "an object")?;
            let except = match l.get(2).and_then(Sx::atom) {
                Some(":except") => l[3..].iter().map(|m| modification(m, cx)).collect::<Result<Vec<_>, _>>()?,
                _ => Vec::new(),
            };
            // 707.9b: the exceptions the copy effect applies; any other was once compiled and
            // silently dropped (Voq's menace, found by XMage).
            for (m, src) in except.iter().zip(l.get(3..).unwrap_or(&[])) {
                let ok = match m {
                    Mod::AddSubtypes(_)
                    | Mod::AddTypes(_)
                    | Mod::RemoveSupertypes(_)
                    | Mod::GrantOwn(_)
                    | Mod::NoManaCost => true,
                    Mod::SetBasePt(Expr::Int(_), Expr::Int(_)) => true,
                    Mod::AddAbility(a) => match a.as_ref() {
                        Ability::Keyword(_, es) => es
                            .iter()
                            .all(|e| matches!(e, Expr::Int(_) | Expr::Mana(_) | Expr::PredLit(_) | Expr::CostLit(_))),
                        _ => false,
                    },
                    _ => false,
                };
                if !ok {
                    return err(src, "this exception isn't supported by copy-of (707.9b)");
                }
            }
            Mod::CopyOf(e, except)
        }
        //: (copy-enters-with KIND N [:if PRED])
        //: Objects: in the same `affect` as a `copy-of`, in an `as-enters` program: "except it enters with N
        //: additional KIND counters on it" (707.9e): an additional effect, not part of the copiable values.
        //: It happens only if that copy effect is the last one applied as the object enters. `:if`: only if
        //: the copy matches PRED (707.9f). N is fixed as the copy effect begins. In a static it is refused.
        "copy-enters-with" => {
            let (k, n, p) = match l {
                [_, k, n] => (k, n, None),
                [_, k, n, f, p] if f.atom() == Some(":if") => (k, n, Some(p)),
                _ => return err(x, "(copy-enters-with KIND N [:if PRED])"),
            };
            super::counter_kind_supported(k)?;
            let kind = atom(k, "counter kind")?.to_string();
            let (n, t) = expr(n, cx)?;
            expect(&l[2], t, &[Ty::Int], "a number")?;
            Mod::CopyEntersWith(kind, n, p.map(|p| pred(p, cx)).transpose()?)
        }
        //: (control PLAYER)
        //: Objects: PLAYER controls them, in layer 2 (613.1b). Not spells (`(spells …)`, refused): a spell's
        //: controller is who cast it (112.2).
        "control" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(control PLAYER)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player], "a player")?;
            Mod::Control(e)
        }
        _ => return Ok(None),
    }))
}
