//! State-based actions (704): a registry of checks performed simultaneously as one batch (704.3),
//! examining only candidates marked by applied events (§5.4).

use alloc::vec::Vec;
use tcg_ir::CardType;

use crate::db::CardDb;
use crate::event::{LossReason, MoveCause, ZoneKind};
use crate::ids::{ObjectId, PlayerId};
use crate::state::{Dest, State};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Action {
    /// 704.5a / 704.5b
    Lose(PlayerId, LossReason),
    /// 704.5f: toughness 0 or less → put into owner's graveyard.
    ZeroToughness(ObjectId),
    /// 704.5g: lethal damage → destroy.
    LethalDamage(ObjectId),
    /// 704.5h: dealt damage by a deathtouch source → destroy.
    Deathtouch(ObjectId),
    /// 704.5d: a token in a zone other than the battlefield ceases to exist.
    TokenCeases(ObjectId),
}

fn check_player(st: &State, p: PlayerId, out: &mut Vec<Action>) {
    let s = &st.player(p).s;
    if s.lost.is_some() {
        return;
    }
    if s.life <= 0 {
        out.push(Action::Lose(p, LossReason::Life));
    } else if s.drew_from_empty {
        out.push(Action::Lose(p, LossReason::EmptyLibrary));
    }
}

fn check_object(st: &State, o: ObjectId, out: &mut Vec<Action>) {
    let Some(obj) = st.get(o) else { return };
    if obj.zone != ZoneKind::Battlefield {
        if obj.card.0 == u32::MAX && obj.ability == crate::state::NOT_ABILITY {
            out.push(Action::TokenCeases(o));
        }
        return;
    }
    let Some(c) = st.chars(o) else { return };
    if !c.is(CardType::Creature) {
        return;
    }
    // 702.12b: indestructible permanents ignore 704.5g and aren't destroyed by 704.5h.
    let indestructible = c.has(crate::chars::kw::INDESTRUCTIBLE);
    if c.toughness <= 0 {
        out.push(Action::ZeroToughness(o));
    } else if obj.damage as i64 >= c.toughness as i64 && !indestructible {
        out.push(Action::LethalDamage(o));
    } else if obj.status & crate::state::status::DEATHTOUCHED != 0 && !indestructible {
        out.push(Action::Deathtouch(o));
    }
}

/// Candidate-driven check: O(candidates).
fn from_candidates(st: &State) -> Vec<Action> {
    let c = st.sba_candidates();
    let mut out = Vec::new();
    for p in c.players.iter() {
        if p.0 < st.num_players() {
            check_player(st, p, &mut out);
        }
    }
    let mut objs = c.objects.clone();
    objs.sort_unstable();
    objs.dedup();
    for o in objs {
        check_object(st, o, &mut out);
    }
    out.sort();
    out
}

/// Full scan: the oracle (P11).
pub(crate) fn full_scan(st: &State) -> Vec<Action> {
    let mut out = Vec::new();
    for p in st.players() {
        check_player(st, p, &mut out);
    }
    let mut bf: Vec<ObjectId> = st.battlefield().to_vec();
    // Tokens can be in any zone (briefly), so the oracle scans every zone.
    for p in st.players() {
        let ps = st.player(p);
        bf.extend(ps.library.iter().chain(&ps.hand).chain(&ps.graveyard).copied());
    }
    bf.extend(st.stack().iter().chain(st.exile()).copied());
    bf.sort_unstable();
    for o in bf {
        check_object(st, o, &mut out);
    }
    out.sort();
    out
}

/// Would any state-based action be performed right now? (514.3a)
pub(crate) fn would_apply(st: &State) -> bool {
    !from_candidates(st).is_empty()
}

/// Perform one simultaneous batch. Returns true if anything happened.
pub(crate) fn check_once(st: &mut State, db: &CardDb) -> bool {
    let actions = from_candidates(st);
    #[cfg(feature = "checked")]
    {
        let oracle = full_scan(st);
        assert_eq!(actions, oracle, "SBA candidates missed or invented an action");
    }
    let checked = st.take_sba_candidates();
    for o in checked.objects {
        st.clear_deathtouched(o);
    }
    for p in st.players().collect::<Vec<_>>() {
        st.clear_drew_from_empty(p);
    }
    if actions.is_empty() {
        return false;
    }
    for a in &actions {
        match *a {
            Action::Lose(p, r) => st.ev_player_lost(p, r),
            Action::ZeroToughness(o) => {
                st.ev_move(db, o, Dest::Graveyard, MoveCause::StateBased);
            }
            Action::LethalDamage(o) | Action::Deathtouch(o) => {
                st.ev_destroy(db, o);
            }
            Action::TokenCeases(o) => st.ev_cease(db, o),
        }
    }
    true
}

/// 704.3: repeat until no state-based actions are performed.
pub(crate) fn fixpoint(st: &mut State, db: &CardDb) -> bool {
    let mut any = false;
    while check_once(st, db) {
        any = true;
    }
    any
}
