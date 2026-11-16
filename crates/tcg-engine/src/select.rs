//! Selector evaluation (§5.7) and target legality (115, 608.2b).

use alloc::vec::Vec;
use tcg_ir::{PlayerRef, Selector};

use crate::event::ZoneKind;
use crate::ids::{ObjectId, PlayerId, TargetRef};
use crate::state::State;

/// Does `t` match `sel`, from the point of view of `you` (the controller of the effect)?
pub(crate) fn matches(st: &State, sel: &Selector, t: TargetRef, you: PlayerId) -> bool {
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
        Selector::Is(_) => false,
        Selector::Not(x) => !matches(st, x, t, you),
        Selector::And(v) => v.iter().all(|x| matches(st, x, t, you)),
        Selector::Or(v) => v.iter().any(|x| matches(st, x, t, you)),
    }
}

fn obj_in(st: &State, t: TargetRef, z: ZoneKind) -> bool {
    match t {
        TargetRef::Object(o) => st.get(o).is_some_and(|x| x.zone == z),
        TargetRef::Player(_) => false,
    }
}

/// Legal targets for a spell's target slot, in canonical order: players, then permanents in
/// battlefield order, then stack objects bottom to top. A spell can't target itself (115.5).
pub(crate) fn legal_targets(st: &State, sel: &Selector, spell: ObjectId, you: PlayerId, out: &mut Vec<TargetRef>) {
    for p in st.players() {
        let t = TargetRef::Player(p);
        if matches(st, sel, t, you) {
            out.push(t);
        }
    }
    for &o in st.battlefield().iter().chain(st.stack()) {
        if o == spell {
            continue;
        }
        let t = TargetRef::Object(o);
        if matches(st, sel, t, you) {
            out.push(t);
        }
    }
}

pub(crate) fn has_legal_target(st: &State, sel: &Selector, spell: Option<ObjectId>, you: PlayerId) -> bool {
    st.players().any(|p| matches(st, sel, TargetRef::Player(p), you))
        || st
            .battlefield()
            .iter()
            .chain(st.stack())
            .any(|&o| Some(o) != spell && matches(st, sel, TargetRef::Object(o), you))
}
