//! Combat rules (506–511): attack and block legality, and combat damage assignment including
//! first/double strike (702.4, 702.7), trample (702.19) and deathtouch (702.2c).

use alloc::vec::Vec;
use tcg_ir::CardType;

use crate::chars::{kw, prot};
use crate::ids::{ObjectId, PlayerId, TargetRef};
use crate::protocol::Response;
use crate::state::State;

/// 302.6: summoning sickness.
pub(crate) fn sick(st: &State, o: ObjectId) -> bool {
    let Some(x) = st.get(o) else { return true };
    let since_turn_start = x.control_since < st.player(x.controller).s.last_turn_started;
    !since_turn_start && !st.chars(o).is_some_and(|c| c.has(kw::HASTE))
}

/// 508.1a–c. No attack requirements exist yet, so each declaration is checked against
/// restrictions only, in linear time (§4.7).
pub(crate) fn attack_options(st: &State, active: PlayerId, declared: &[(ObjectId, PlayerId)], out: &mut Vec<Response>) {
    let defenders: Vec<PlayerId> = st.players_in_game().filter(|&p| p != active).collect();
    for &o in st.battlefield() {
        let Some(x) = st.get(o) else { continue };
        let Some(c) = st.chars(o) else { continue };
        if x.controller != active || !c.is(CardType::Creature) || st.is_tapped(o) || c.has(kw::DEFENDER) || sick(st, o)
        {
            continue;
        }
        if declared.iter().any(|d| d.0 == o) {
            continue;
        }
        for &d in &defenders {
            out.push(Response::Attack { attacker: o, defender: d });
        }
    }
}

/// Basic land types among lands `p` controls (for landwalk, 702.14c).
fn land_types(st: &State, p: PlayerId) -> u8 {
    st.bf_of_type(p, CardType::Land).fold(0, |acc, l| acc | st.chars(l).map_or(0, |c| c.basic_types))
}

/// Can `blocker` block `attacker`, considering only per-pair restrictions (509.1b)?
pub(crate) fn can_block(st: &State, blocker: ObjectId, attacker: ObjectId, defender: PlayerId) -> bool {
    let (Some(b), Some(a)) = (st.chars(blocker), st.chars(attacker)) else { return false };
    if a.has(kw::CANT_BE_BLOCKED) || b.has(kw::CANT_BLOCK) {
        return false;
    }
    // 702.9b / 702.17b: flying can be blocked only by flying or reach.
    if a.has(kw::FLYING) && !b.has(kw::FLYING) && !b.has(kw::REACH) {
        return false;
    }
    if b.has(kw::BLOCKS_ONLY_FLYING) && !a.has(kw::FLYING) {
        return false;
    }
    // 702.13b: intimidate.
    if a.has(kw::INTIMIDATE) && !b.is(CardType::Artifact) && a.colors.0 & b.colors.0 == 0 {
        return false;
    }
    // 702.14c: landwalk.
    if a.landwalk != 0 && a.landwalk & land_types(st, defender) != 0 {
        return false;
    }
    // 702.16f: protection.
    if a.protection & b.colors.0 & 0x1f != 0 || a.protection & prot::CREATURES != 0 {
        return false;
    }
    true
}

/// 509.1a–b: (blocker, attacker) pairs the defending player may still add.
pub(crate) fn block_options(
    st: &State,
    defender: PlayerId,
    declared: &[(ObjectId, ObjectId)],
    out: &mut Vec<Response>,
) {
    for &b in st.battlefield() {
        let Some(x) = st.get(b) else { continue };
        let Some(bc) = st.chars(b) else { continue };
        if x.controller != defender
            || !bc.is(CardType::Creature)
            || st.is_tapped(b)
            || declared.iter().any(|d| d.0 == b)
        {
            continue;
        }
        for &(a, d) in &st.combat().attackers {
            if d == defender && can_block(st, b, a, defender) {
                out.push(Response::Block { blocker: b, attacker: a });
            }
        }
    }
}

/// 509.1c: restrictions on the declaration as a whole. Menace (702.111b): an attacker with
/// menace can't be blocked except by two or more creatures.
pub(crate) fn blocks_valid(st: &State, declared: &[(ObjectId, ObjectId)]) -> bool {
    st.combat().attackers.iter().all(|&(a, _)| {
        let n = declared.iter().filter(|d| d.1 == a).count();
        n != 1 || !st.chars(a).is_some_and(|c| c.has(kw::MENACE))
    })
}

// ---------------------------------------------------------------------------------------------
// Combat damage

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Assignment {
    pub attacker: ObjectId,
    pub blockers: Vec<ObjectId>,
    pub power: u32,
    /// With trample: the player the attacker is attacking.
    pub trample_to: Option<PlayerId>,
    pub deathtouch: bool,
}

#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub(crate) struct Dmg {
    pub planned: bool,
    pub pending: Vec<Assignment>,
    pub i: usize,
    pub j: usize,
    pub started: bool,
    pub remaining: u32,
    /// Some blocker of the current assignment got less than lethal damage (702.19b).
    pub short: bool,
    pub assigned: Vec<(ObjectId, TargetRef, u32)>,
}

/// Creatures in combat (attackers, then blockers), in declaration order.
fn in_combat(st: &State) -> Vec<ObjectId> {
    let c = st.combat();
    let mut v: Vec<ObjectId> = c.attackers.iter().map(|a| a.0).collect();
    for &(b, _) in &c.blocks {
        if !v.contains(&b) {
            v.push(b);
        }
    }
    v.retain(|&o| st.is_live(o));
    v
}

fn has_fs(st: &State, o: ObjectId) -> bool {
    st.chars(o).is_some_and(|c| c.has(kw::FIRST_STRIKE) || c.has(kw::DOUBLE_STRIKE))
}

/// 702.4b / 702.7b: who assigns combat damage in this combat damage step. Returns the
/// participants and, if this is the first of two steps, the creatures that had first or double
/// strike as it began (the caller records them and adds the second step).
pub(crate) fn participants(st: &State) -> (Vec<ObjectId>, Option<Vec<ObjectId>>) {
    let all = in_combat(st);
    match &st.combat().first_strike {
        None => {
            let fs: Vec<ObjectId> = all.iter().copied().filter(|&o| has_fs(st, o)).collect();
            if fs.is_empty() { (all, None) } else { (fs.clone(), Some(fs)) }
        }
        Some(had) => {
            let second = all
                .into_iter()
                .filter(|o| !had.contains(o) || st.chars(*o).is_some_and(|c| c.has(kw::DOUBLE_STRIKE)))
                .collect();
            (second, None)
        }
    }
}

/// 510.1: work out the assignments. Simple cases are assigned directly; attackers blocked by
/// two or more creatures, or with trample, become decisions for their controller.
pub(crate) fn plan(st: &State, who: &[ObjectId], d: &mut Dmg) {
    let combat = st.combat();
    for &(a, def) in &combat.attackers {
        if !who.contains(&a) {
            continue;
        }
        let Some(c) = st.chars(a) else { continue };
        let power = c.power.max(0) as u32; // 510.1a
        if power == 0 {
            continue;
        }
        let trample = c.has(kw::TRAMPLE);
        if !combat.blocked.contains(&a) {
            d.assigned.push((a, TargetRef::Player(def), power)); // 510.1b
            continue;
        }
        let blockers: Vec<ObjectId> =
            combat.blocks.iter().filter(|x| x.1 == a && st.is_live(x.0)).map(|x| x.0).collect();
        match (blockers.len(), trample) {
            (0, true) => d.assigned.push((a, TargetRef::Player(def), power)), // 702.19d
            (0, false) => {}                                                  // 510.1c
            (1, false) => d.assigned.push((a, TargetRef::Object(blockers[0]), power)),
            _ => d.pending.push(Assignment {
                attacker: a,
                blockers,
                power,
                trample_to: trample.then_some(def),
                deathtouch: c.has(kw::DEATHTOUCH),
            }),
        }
    }
    // 510.1d: blockers (each blocks one attacker here) are assigned after attackers.
    for &(b, a) in &combat.blocks {
        if !who.contains(&b) {
            continue;
        }
        let Some(c) = st.chars(b) else { continue };
        let power = c.power.max(0) as u32;
        if power > 0 && st.get(a).is_some_and(|x| x.zone == crate::event::ZoneKind::Battlefield) {
            d.assigned.push((b, TargetRef::Object(a), power));
        }
    }
}

/// 702.19b: lethal damage for a blocker, counting damage already marked and damage assigned to
/// it earlier in this step. With deathtouch any nonzero amount is lethal (702.2c).
pub(crate) fn lethal(st: &State, d: &Dmg, blocker: ObjectId, deathtouch: bool) -> u32 {
    let Some(c) = st.chars(blocker) else { return 0 };
    let marked = st.get(blocker).map_or(0, |x| x.damage) as i64;
    let incoming: i64 = d.assigned.iter().filter(|x| x.1 == TargetRef::Object(blocker)).map(|x| x.2 as i64).sum();
    let need = (c.toughness as i64 - marked - incoming).max(0) as u32;
    if deathtouch { need.min(1) } else { need }
}

/// The next assignment decision, or `None` when all damage is assigned. Forced choices are made
/// here without asking. Returns (attacker, blocker, min, max).
pub(crate) fn next_decision(st: &State, d: &mut Dmg) -> Option<(ObjectId, ObjectId, u32, u32)> {
    while d.i < d.pending.len() {
        let a = d.pending[d.i].clone();
        if !d.started {
            d.started = true;
            d.remaining = a.power;
            d.j = 0;
            d.short = false;
        }
        if d.j >= a.blockers.len() {
            // Trample: the rest goes to the player (validity was enforced along the way).
            if let (Some(p), true) = (a.trample_to, d.remaining > 0) {
                d.assigned.push((a.attacker, TargetRef::Player(p), d.remaining));
            }
            d.i += 1;
            d.started = false;
            continue;
        }
        let last = d.j + 1 == a.blockers.len();
        let blocker = a.blockers[d.j];
        let (min, max) = match (a.trample_to, last) {
            // Without trample the last blocker takes whatever is left (510.1c).
            (None, true) => (d.remaining, d.remaining),
            // With trample, the player can get damage only if every blocker got lethal damage.
            (Some(_), true) if d.short => (d.remaining, d.remaining),
            (Some(_), true) => (lethal(st, d, blocker, a.deathtouch).min(d.remaining), d.remaining),
            _ => (0, d.remaining),
        };
        if min == max {
            assign(st, d, min);
            continue;
        }
        return Some((a.attacker, blocker, min, max));
    }
    None
}

/// Record `n` damage from the current attacker to the current blocker.
pub(crate) fn assign(st: &State, d: &mut Dmg, n: u32) {
    let a = d.pending[d.i].clone();
    let blocker = a.blockers[d.j];
    if n < lethal(st, d, blocker, a.deathtouch) {
        d.short = true;
    }
    if n > 0 {
        d.assigned.push((a.attacker, TargetRef::Object(blocker), n));
    }
    d.remaining -= n;
    d.j += 1;
}
