//! `tcg-assist`: host helpers built only on the public protocol (ADR-007). They choose among
//! `legal()` responses, so they can never break a rule: at worst they choose badly.

use tcg_engine::{Audience, DecisionKind, Game, ObjectId, Pip, PlayerId, Response, RulesError, Status};
use tcg_ir::{ManaCost, ManaType};

fn pending(g: &Game) -> Option<tcg_engine::Pending> {
    match g.status() {
        Status::Pending(p) => Some(p.clone()),
        _ => None,
    }
}

/// Kuhn's augmenting-path matching of colored pips to lands. `lands[i]` is a type mask.
/// Returns, for each land, the pip type it should pay, or `None`.
fn match_pips(remaining: &ManaCost, lands: &[u8]) -> Option<Vec<Option<ManaType>>> {
    let mut pips: Vec<ManaType> = Vec::new();
    for t in ManaType::ALL {
        for _ in 0..remaining.pips[t as usize] {
            pips.push(t);
        }
    }
    let mut owner: Vec<Option<usize>> = vec![None; lands.len()];
    fn augment(p: usize, pips: &[ManaType], lands: &[u8], owner: &mut [Option<usize>], seen: &mut [bool]) -> bool {
        for l in 0..lands.len() {
            if lands[l] & (1 << pips[p] as u8) == 0 || seen[l] {
                continue;
            }
            seen[l] = true;
            if owner[l].is_none_or(|q| augment(q, pips, lands, owner, seen)) {
                owner[l] = Some(p);
                return true;
            }
        }
        false
    }
    for p in 0..pips.len() {
        let mut seen = vec![false; lands.len()];
        if !augment(p, &pips, lands, &mut owner, &mut seen) {
            return None;
        }
    }
    Some(owner.into_iter().map(|o| o.map(|p| pips[p])).collect())
}

/// The next step of an optimal payment for the pending `PayCost` decision: spend floating mana
/// first, tap as few lands as possible, and use lands for colored pips according to a maximum
/// matching (so a dual land is never wasted on a pip a basic could pay). `None` if the cost
/// can't be paid from what's available.
pub fn next_payment_step(g: &Game) -> Option<Response> {
    let p = pending(g)?;
    let DecisionKind::PayCost { remaining, .. } = p.kind else { return None };
    let mut legal = Vec::new();
    g.legal(&mut legal);
    let spend = |pip: Pip| legal.iter().copied().find(|r| matches!(r, Response::Spend { pip: q, .. } if *q == pip));
    // Floating mana of a needed type is always the best payment for that pip.
    for t in ManaType::ALL {
        if remaining.pips[t as usize] > 0
            && let Some(r) = spend(Pip::Typed(t))
        {
            return Some(r);
        }
    }
    // Lands: (source, producible mask), in canonical order.
    let mut lands: Vec<(ObjectId, u8)> = Vec::new();
    for r in &legal {
        if let Response::ActivateMana { source, mana } = *r {
            match lands.iter_mut().find(|l| l.0 == source) {
                Some(l) => l.1 |= 1 << mana as u8,
                None => lands.push((source, 1 << mana as u8)),
            }
        }
    }
    let masks: Vec<u8> = lands.iter().map(|l| l.1).collect();
    let assignment = match_pips(&remaining, &masks)?;
    if let Some((i, t)) = assignment.iter().enumerate().find_map(|(i, a)| a.map(|t| (i, t))) {
        return Some(Response::ActivateMana { source: lands[i].0, mana: t });
    }
    // Only generic left: floating mana first, then any land (prefer single-type lands, keeping
    // flexible lands untapped).
    if remaining.generic > 0 {
        if let Some(r) = spend(Pip::Generic) {
            return Some(r);
        }
        let l = lands.iter().min_by_key(|l| l.1.count_ones())?;
        let t = ManaType::ALL.into_iter().find(|t| l.1 & (1 << *t as u8) != 0)?;
        return Some(Response::ActivateMana { source: l.0, mana: t });
    }
    None
}

/// Pay the pending cost completely. Returns the number of responses sent, or an error if the
/// cost can't be paid (the decision is left pending; the host may `Cancel`).
pub fn auto_pay(g: &mut Game) -> Result<u32, RulesError> {
    let mut n = 0;
    while let Some(p) = pending(g) {
        if !matches!(p.kind, DecisionKind::PayCost { .. }) {
            return Ok(n);
        }
        let r = next_payment_step(g).ok_or(RulesError::IllegalResponse)?;
        g.respond(p.id, r)?;
        n += 1;
    }
    Ok(n)
}

/// Pass policy: true if `player` holds priority and can do nothing but pass or float mana.
pub fn nothing_to_do(g: &Game, player: PlayerId) -> bool {
    let Some(p) = pending(g) else { return false };
    if p.player != player || p.kind != DecisionKind::Priority {
        return false;
    }
    let mut legal = Vec::new();
    g.legal(&mut legal);
    legal.iter().all(|r| matches!(r, Response::Pass | Response::ActivateMana { .. }))
}

/// Composite: declare exactly these attackers (each attacking `defender`), then finish.
pub fn declare_attackers(g: &mut Game, attackers: &[ObjectId], defender: PlayerId) -> Result<(), RulesError> {
    for &a in attackers {
        let p = pending(g).ok_or(RulesError::NoPendingDecision)?;
        g.respond(p.id, Response::Attack { attacker: a, defender })?;
    }
    if let Some(p) = pending(g)
        && p.kind == DecisionKind::DeclareAttacker
    {
        g.respond(p.id, Response::Done)?;
    }
    Ok(())
}

/// Composite: declare these (blocker, attacker) pairs, then finish.
pub fn declare_blockers(g: &mut Game, blocks: &[(ObjectId, ObjectId)]) -> Result<(), RulesError> {
    for &(b, a) in blocks {
        let p = pending(g).ok_or(RulesError::NoPendingDecision)?;
        g.respond(p.id, Response::Block { blocker: b, attacker: a })?;
    }
    if let Some(p) = pending(g)
        && p.kind == DecisionKind::DeclareBlocker
    {
        g.respond(p.id, Response::Done)?;
    }
    Ok(())
}

/// Floating mana of `player`, from the public view.
pub fn pool(g: &Game, player: PlayerId) -> Vec<ManaType> {
    g.view(Audience::Player(player)).players[player.index()].pool.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use tcg_ir::build::mana;

    #[test]
    fn matching_uses_duals_only_where_needed() {
        const W: u8 = 1;
        const U: u8 = 2;
        // {W}{U} from [W|U, U]: the dual must pay W.
        let a = match_pips(&mana("{W}{U}").unwrap(), &[W | U, U]).unwrap();
        assert_eq!(a, [Some(ManaType::W), Some(ManaType::U)]);
        assert!(match_pips(&mana("{W}{W}").unwrap(), &[W | U, U]).is_none());
        assert_eq!(match_pips(&mana("{3}").unwrap(), &[W]).unwrap(), [None]);
    }
}
