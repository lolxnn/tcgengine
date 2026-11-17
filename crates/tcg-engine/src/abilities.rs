//! Activated abilities (602) and mana abilities (605): which programs belong to a stack object,
//! which mana sources a player can use, and whether an ability can be activated.

use alloc::vec::Vec;
use tcg_ir::{CardType, ManaType};

use crate::db::{ActivatedProg, CardDb, ManaOut, SpellProg};
use crate::ids::{ObjectId, PlayerId};
use crate::protocol::Response;
use crate::state::{ACTIVATED, ManaProfile, NOT_ABILITY, State};

/// The effect program of a stack object: a spell, a triggered or an activated ability.
pub(crate) fn prog_of<'a>(st: &State, db: &'a CardDb, obj: ObjectId) -> Option<&'a SpellProg> {
    let o = st.get(obj)?;
    let info = db.info(o.def);
    match o.ability {
        NOT_ABILITY => info.spell.as_ref(),
        a if a & ACTIVATED != 0 => info.activated.get((a & !ACTIVATED) as usize).map(|x| &x.prog),
        a => info.triggers.get(a as usize).map(|t| &t.prog),
    }
}

/// 602.5a / 302.6: a creature's {T} abilities need it to have been controlled since the turn began.
fn tap_ok(st: &State, source: ObjectId) -> bool {
    let Some(c) = st.chars(source) else { return false };
    let sick_creature = c.is(CardType::Creature) && crate::combat::sick(st, source);
    !st.is_tapped(source) && !sick_creature
}

/// A permanent's mana abilities that can be activated now: (index or None for the intrinsic
/// basic-land ability, output).
fn mana_abilities(st: &State, db: &CardDb, source: ObjectId) -> Vec<(Option<u16>, ManaOut)> {
    let mut v = Vec::new();
    let (Some(o), Some(c)) = (st.get(source), st.chars(source)) else { return v };
    if !tap_ok(st, source) {
        return v;
    }
    if c.land_mana != 0 {
        v.push((None, ManaOut::OneOf(c.land_mana))); // 305.6: one ability per basic land type
    }
    for (i, a) in db.info(o.def).activated.iter().enumerate() {
        if let Some(m) = &a.mana {
            v.push((Some(i as u16), m.clone()));
        }
    }
    v
}

/// Priority/payment responses for mana abilities of `who`'s permanents, in battlefield order.
pub(crate) fn mana_options(st: &State, db: &CardDb, who: PlayerId, out: &mut Vec<Response>) {
    for &p in st.battlefield() {
        if st.get(p).is_none_or(|o| o.controller != who) {
            continue;
        }
        let mut mask = 0u8;
        for (_, m) in mana_abilities(st, db, p) {
            mask |= m.mask();
        }
        for t in ManaType::ALL {
            if mask & (1 << t as u8) != 0 {
                out.push(Response::ActivateMana { source: p, mana: t });
            }
        }
    }
}

/// 605.3b: activate a mana ability of `source` that can produce `mana`; it resolves immediately.
pub(crate) fn activate_mana(st: &mut State, db: &CardDb, who: PlayerId, source: ObjectId, mana: ManaType) -> bool {
    let Some((_, out)) = mana_abilities(st, db, source).into_iter().find(|(_, m)| m.mask() & (1 << mana as u8) != 0)
    else {
        return false;
    };
    st.ev_tap(source);
    match out {
        ManaOut::OneOf(_) => st.ev_add_mana(who, mana, source),
        ManaOut::Fixed(c) => {
            for t in ManaType::ALL {
                for _ in 0..c.pips[t as usize] {
                    st.ev_add_mana(who, t, source);
                }
            }
        }
    }
    true
}

/// The mana `source` could contribute now, as (mask, units) pairs (§5.6 affordability).
pub(crate) fn contribution(st: &State, db: &CardDb, source: ObjectId) -> Vec<(u8, u32)> {
    // A source taps for one of its mana abilities: count the best single ability, and treat it
    // as `units` units of its mask (exact for every mana ability the gate admits).
    let mut best: Option<(u8, u32)> = None;
    for (_, m) in mana_abilities(st, db, source) {
        let cand = (m.mask(), m.units());
        best = match best {
            None => Some(cand),
            Some(b) if cand.1 > b.1 || (cand.1 == b.1 && cand.0.count_ones() > b.0.count_ones()) => Some(cand),
            b => b,
        };
    }
    best.into_iter().collect()
}

/// From-scratch affordability profile for `p`.
pub(crate) fn profile(st: &State, db: &CardDb, p: PlayerId, except: Option<ObjectId>) -> ManaProfile {
    let mut prof = ManaProfile::default();
    for &o in st.battlefield() {
        if Some(o) == except || st.get(o).is_none_or(|x| x.controller != p) {
            continue;
        }
        for (mask, units) in contribution(st, db, o) {
            prof.by_mask[mask as usize & 63] += units;
        }
    }
    prof
}

/// Can `who` activate non-mana ability `idx` of `source` now (costs payable, targets exist)?
pub(crate) fn can_activate(st: &State, db: &CardDb, who: PlayerId, source: ObjectId, idx: u16) -> bool {
    let Some(o) = st.get(source) else { return false };
    if o.controller != who || o.zone != crate::event::ZoneKind::Battlefield {
        return false;
    }
    let Some(a): Option<&ActivatedProg> = db.info(o.def).activated.get(idx as usize) else { return false };
    if a.mana.is_some() {
        return false;
    }
    if a.cost.tap && !tap_ok(st, source) {
        return false;
    }
    // Paying {T} taps the source, so it can't also make mana for the same cost.
    let prof = if a.cost.tap { profile(st, db, who, Some(source)) } else { st.afford(who).clone() };
    if !crate::mana::affordable(&a.cost.mana, &prof, &st.player(who).pool) {
        return false;
    }
    a.prog.targets.iter().all(|sel| crate::select::has_legal_target(st, db, sel, source, who))
}

/// Non-mana activated abilities `who` could activate, as responses in canonical order.
pub(crate) fn activation_options(st: &State, db: &CardDb, who: PlayerId, out: &mut Vec<Response>) {
    for &p in st.battlefield() {
        let Some(o) = st.get(p) else { continue };
        if o.controller != who {
            continue;
        }
        for i in 0..db.info(o.def).activated.len() as u16 {
            if can_activate(st, db, who, p, i) {
                out.push(Response::Activate { source: p, ability: i });
            }
        }
    }
}
