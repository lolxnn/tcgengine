//! Selector evaluation (§5.7) and target legality (115, 608.2b).

use alloc::vec::Vec;
use tcg_ir::{PlayerRef, Selector};

use crate::db::CardDb;
use crate::event::ZoneKind;
use crate::ids::{ObjectId, PlayerId, TargetRef};
use crate::state::State;

/// Does `t` match `sel`, from the point of view of `you` (the controller of the effect)?
pub(crate) fn matches(st: &State, db: &CardDb, sel: &Selector, t: TargetRef, you: PlayerId) -> bool {
    match sel {
        Selector::Anything => true,
        Selector::Player => {
            matches!(t, TargetRef::Player(p) if p.0 < st.num_players() && st.player(p).s.lost.is_none())
        }
        Selector::Permanent => obj_in(st, t, ZoneKind::Battlefield),
        // An ability on the stack is not a spell.
        Selector::Spell => obj_in(st, t, ZoneKind::Stack) && matches!(t, TargetRef::Object(o) if !st.is_ability(o)),
        Selector::Type(ty) => match t {
            TargetRef::Object(o) => st.chars(o).is_some_and(|c| c.is(*ty)),
            TargetRef::Player(_) => false,
        },
        Selector::ControlledBy(pr) => match (t, pr) {
            (TargetRef::Object(o), PlayerRef::You) => st.get(o).is_some_and(|x| x.controller == you),
            _ => false,
        },
        Selector::Is(PlayerRef::You) => t == TargetRef::Player(you),
        Selector::Color(col) => match t {
            TargetRef::Object(o) => st.chars(o).is_some_and(|c| c.colors.contains(*col)),
            TargetRef::Player(_) => false,
        },
        Selector::Tapped => matches!(t, TargetRef::Object(o) if st.is_tapped(o)),
        Selector::Subtype(sub) => match t {
            // Basic land types are cached in the characteristics; other subtypes come from the
            // definition (no subtype-changing effects exist yet).
            TargetRef::Object(o) => {
                let bit = crate::chars::basic_type_bit(sub);
                if bit != 0 {
                    st.chars(o).is_some_and(|c| c.basic_types & bit != 0)
                } else {
                    st.get(o).is_some_and(|x| db.set().cards[x.def.0 as usize].faces[0].subtypes.contains(sub))
                }
            }
            TargetRef::Player(_) => false,
        },
        Selector::Keyword(k) => match t {
            TargetRef::Object(o) => st.chars(o).is_some_and(|c| {
                let mut probe = crate::chars::Chars::default();
                crate::chars::apply_keyword(&mut probe, k, true)
                    && c.keywords & probe.keywords == probe.keywords
                    && c.landwalk & probe.landwalk == probe.landwalk
                    && c.protection & probe.protection == probe.protection
            }),
            TargetRef::Player(_) => false,
        },
        Selector::Is(_) => false,
        Selector::Not(x) => !matches(st, db, x, t, you),
        Selector::And(v) => v.iter().all(|x| matches(st, db, x, t, you)),
        Selector::Or(v) => v.iter().any(|x| matches(st, db, x, t, you)),
    }
}

fn obj_in(st: &State, t: TargetRef, z: ZoneKind) -> bool {
    match t {
        TargetRef::Object(o) => st.get(o).is_some_and(|x| x.zone == z),
        TargetRef::Player(_) => false,
    }
}

/// 115.10 / 702.11b / 702.16b: can `source` (controlled by `you`) target `t` at all?
/// Hexproof: not by opponents. Protection: not by sources with the stated quality.
pub(crate) fn targetable(st: &State, t: TargetRef, source: ObjectId, you: PlayerId) -> bool {
    let TargetRef::Object(o) = t else { return true };
    // 115.5: a spell or ability on the stack can't target itself. (Before activation, `source`
    // is the permanent, which its own abilities may target.)
    if o == source && st.get(source).is_some_and(|x| x.zone == crate::event::ZoneKind::Stack) {
        return false;
    }
    let (Some(obj), Some(c)) = (st.get(o), st.chars(o)) else { return false };
    if c.has(crate::chars::kw::HEXPROOF) && obj.controller != you {
        return false;
    }
    if c.protection != 0 {
        let (colors, creature_source) = source_quality(st, source);
        if c.protection & colors & 0x1f != 0 {
            return false;
        }
        if c.protection & crate::chars::prot::CREATURES != 0 && creature_source {
            return false;
        }
    }
    true
}

/// The colors of a spell or ability's source, and whether it is a creature (702.16b: "abilities
/// from a source with the stated quality"). For an ability, its source as it currently exists or
/// last existed.
pub(crate) fn source_quality(st: &State, source: ObjectId) -> (u8, bool) {
    let c = if st.is_ability(source) {
        st.cold(source).and_then(|cd| cd.source).and_then(|s| st.chars_or_lki(s)).map(|(c, _)| c)
    } else {
        st.chars(source).copied()
    };
    c.map_or((0, false), |c| (c.colors.0, c.is(tcg_ir::CardType::Creature)))
}

/// A legal target: matches the predicate and can be targeted by this source.
pub(crate) fn legal(st: &State, db: &CardDb, sel: &Selector, t: TargetRef, source: ObjectId, you: PlayerId) -> bool {
    matches(st, db, sel, t, you) && targetable(st, t, source, you)
}

/// Legal targets for a target slot, in canonical order: players, then permanents in battlefield
/// order, then stack objects bottom to top. `source` is the spell or ability (or, before casting,
/// the card that will become the spell).
pub(crate) fn legal_targets(
    st: &State,
    db: &CardDb,
    sel: &Selector,
    source: ObjectId,
    you: PlayerId,
    out: &mut Vec<TargetRef>,
) {
    for p in st.players() {
        let t = TargetRef::Player(p);
        if legal(st, db, sel, t, source, you) {
            out.push(t);
        }
    }
    for &o in st.battlefield().iter().chain(st.stack()) {
        let t = TargetRef::Object(o);
        if legal(st, db, sel, t, source, you) {
            out.push(t);
        }
    }
}

pub(crate) fn has_legal_target(st: &State, db: &CardDb, sel: &Selector, source: ObjectId, you: PlayerId) -> bool {
    st.players().any(|p| legal(st, db, sel, TargetRef::Player(p), source, you))
        || st.battlefield().iter().chain(st.stack()).any(|&o| legal(st, db, sel, TargetRef::Object(o), source, you))
}
