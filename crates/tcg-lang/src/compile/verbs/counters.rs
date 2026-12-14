//! Verbs (arch: language.ir.families): Counters (122).

use super::*;

/// The forms of this subfamily (see `verb`); `None`: not one of them.
pub(super) fn verb_counters(
    head: &str,
    x: &Sx,
    pos: &[&Sx],
    named: &Named,
    cx: &mut Cx,
) -> Result<Option<Verb>, Error> {
    verb_kit!(head, x, pos => objs, typed);
    Ok(Some(match head {
        //: (put-counters OBJECTS-OR-PLAYERS KIND N [:by P])
        //: Put N counters of that kind on each (122.1; players: poison, 122.1f). `:by`: the player who puts them
        //: ("each player puts …", 122.6); you, left out.
        "put-counters" => Verb::PutCounters {
            objs: {
                if let Some(k) = pos.get(1) {
                    super::counter_kind_supported(k)?;
                }
                typed(0, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], cx)?
            },
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(put-counters OBJS KIND N)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
            n: typed(2, &[Ty::Int], cx)?,
            by: match named.get("by").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None => None,
            },
        },
        //: (double-counters OBJECTS KIND)
        //: Double the number of counters of that kind on each (701.10e); KIND `any`: of each kind.
        "double-counters" => Verb::DoubleCounters {
            objs: {
                if let Some(k) = pos.get(1) {
                    super::counter_kind_supported(k)?;
                }
                objs(0, cx)?
            },
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(double-counters OBJS KIND)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
        },
        //: (add-counter-of-each-kind OBJECTS-OR-PLAYERS [:by P])
        //: One more counter of each kind each already has: what proliferate does to what was chosen (701.34a).
        "add-counter-of-each-kind" => {
            let targets = typed(0, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], cx)?;
            let by = match named.get("by").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None => None,
            };
            Verb::AddCounterOfEachKind(targets, by)
        }
        //: (put-counters-of X Y)
        //: Put onto Y as many counters of each kind as X had, X read as it last was if it left ("put its counters
        //: on …", 122.8); nothing is removed from X.
        "put-counters-of" => {
            Verb::PutCountersOf { of: typed(0, &[Ty::Object], cx)?, onto: typed(1, &[Ty::Object], cx)? }
        }
        //: (remove-counters OBJECTS-OR-PLAYERS KIND N)
        //: Remove N counters of that kind from each, or as many as it has (122.1).
        "remove-counters" => Verb::RemoveCounters {
            objs: typed(0, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], cx)?,
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(remove-counters OBJ KIND N)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
            n: typed(2, &[Ty::Int], cx)?,
        },
        _ => return Ok(None),
    }))
}
