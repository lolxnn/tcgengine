//! Combat declarations validated as a whole (v0.5 §5.8.4; 509.1b–c).
//!
//! The atomic protocol stays: the defending player declares (blocker, attacker) pairs one at a
//! time, then `Done`. Restrictions that only a whole declaration can break (menace: "can't be
//! blocked except by two or more creatures", 702.111b) and requirements ("must block … if able":
//! Lure) are checked over the whole declaration:
//! - a declaration is legal if it breaks no restriction and obeys as many requirements as any
//!   declaration that breaks none (509.1c);
//! - `legal()` offers only pairs that can still lead to a legal declaration, and `Done` only when
//!   the declaration so far is legal as it stands. So the player never reaches a dead end.
//!
//! Only blockers that could block a constrained attacker are enumerated: the others can't affect
//! legality. Recorded bound: a space beyond `SEARCH_LIMIT` assignments is not checked (the
//! per-pair rules still apply). Recorded bound: the search gives each relevant blocker one
//! choice; a blocker that can block additional creatures (509.1a) is checked per pair only.

use alloc::vec::Vec;

use tcg_ir::Mod;

use crate::chars::Subject;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};

const SEARCH_LIMIT: usize = 1 << 16;

/// One relevant blocker's choice: blocking a constrained attacker, or not (blocking another
/// attacker, or none).
type Choice = Option<ObjectId>;

impl Game {
    /// The block pairs that can still lead to a legal declaration, and whether the declaration so
    /// far is legal as it stands (509.1b–c).
    pub(crate) fn block_choices(
        &self,
        defender: PlayerId,
        declared: &[(ObjectId, ObjectId)],
    ) -> (Vec<(ObjectId, ObjectId)>, bool) {
        let open = self.block_options(defender, declared);
        let all = self.block_options(defender, &[]);
        let mut attackers: Vec<ObjectId> = all.iter().map(|p| p.1).collect();
        attackers.sort();
        attackers.dedup();
        // 509.1c: "blocks A if able" requirements on potential blockers: (blocker, attacker).
        let mut must_block: Vec<(ObjectId, ObjectId)> = Vec::new();
        let mut blockers_all: Vec<ObjectId> = all.iter().map(|p| p.0).collect();
        blockers_all.sort();
        blockers_all.dedup();
        for &b in &blockers_all {
            for (m, ctx, env) in self.legal_mods_env(Subject::Object(b)) {
                if let Mod::MustBlock(e) = m {
                    for a in self.eval(ctx, &env, &e).objects() {
                        if attackers.contains(&a) {
                            must_block.push((b, a));
                        }
                    }
                }
            }
        }
        // Constrained attackers: (attacker, minimum number of blockers, Lure).
        let must_be_blocked: Vec<ObjectId> = attackers
            .iter()
            .copied()
            .filter(|&a| self.legal_mods(Subject::Object(a)).iter().any(|(m, _)| *m == Mod::MustBeBlocked))
            .collect();
        let constrained: Vec<(ObjectId, u32, bool)> = attackers
            .iter()
            .filter_map(|&a| {
                let mods = self.legal_mods(Subject::Object(a));
                let min = mods
                    .iter()
                    .filter_map(|(m, _)| match m {
                        Mod::MinBlockers(n) => Some(*n),
                        _ => None,
                    })
                    .max()
                    .unwrap_or(1);
                let lure = mods.iter().any(|(m, _)| *m == Mod::MustBeBlockedByAll);
                let required = must_block.iter().any(|x| x.1 == a) || must_be_blocked.contains(&a);
                (min > 1 || lure || required).then_some((a, min, lure))
            })
            .collect();
        if constrained.is_empty() {
            return (open, true);
        }
        let is_constrained = |a: ObjectId| constrained.iter().any(|c| c.0 == a);
        // Relevant blockers and the constrained attackers each can block.
        let mut blockers: Vec<ObjectId> = Vec::new();
        let mut options: Vec<Vec<ObjectId>> = Vec::new();
        for &(b, a) in &all {
            if !is_constrained(a) {
                continue;
            }
            match blockers.iter().position(|&x| x == b) {
                Some(i) => options[i].push(a),
                None => {
                    blockers.push(b);
                    options.push(alloc::vec![a]);
                }
            }
        }
        let size: usize = options.iter().map(|o| o.len() + 1).product();
        if size > SEARCH_LIMIT {
            return (open, true);
        }
        // Every assignment that breaks no restriction, with the requirements it obeys.
        let mut legal: Vec<(Vec<Choice>, u32)> = Vec::new();
        let mut current: Vec<Choice> = Vec::with_capacity(blockers.len());
        enumerate(&options, &mut current, &mut |v| {
            let menace_ok = constrained.iter().all(|&(a, min, _)| {
                let n = v.iter().filter(|c| **c == Some(a)).count() as u32;
                n == 0 || n >= min
            });
            if menace_ok {
                let lure_obeyed: u32 = v
                    .iter()
                    .zip(&options)
                    .map(|(c, opts)| {
                        opts.iter().filter(|&&a| constrained.iter().any(|x| x.0 == a && x.2) && *c == Some(a)).count()
                            as u32
                    })
                    .sum();
                let must_obeyed = v
                    .iter()
                    .zip(&blockers)
                    .filter(|(c, b)| must_block.iter().any(|x| x.0 == **b && **c == Some(x.1)))
                    .count() as u32;
                // 509.1c: "must be blocked if able": obeyed when one or more creatures block it.
                let blocked_obeyed = must_be_blocked.iter().filter(|&&a| v.contains(&Some(a))).count() as u32;
                let obeyed = lure_obeyed + must_obeyed + blocked_obeyed;
                legal.push((v.to_vec(), obeyed));
            }
        });
        let best = legal.iter().map(|x| x.1).max().unwrap_or(0);
        let valid: Vec<Vec<Choice>> = legal.into_iter().filter(|x| x.1 == best).map(|x| x.0).collect();
        // What is fixed so far, per relevant blocker.
        let fixed: Vec<Option<Choice>> = blockers
            .iter()
            .map(|&b| declared.iter().find(|d| d.0 == b).map(|&(_, a)| is_constrained(a).then_some(a)))
            .collect();
        let consistent = |v: &[Choice]| v.iter().zip(&fixed).all(|(c, f)| f.is_none_or(|f| f == *c));
        let done = valid.iter().any(|v| v.iter().zip(&fixed).all(|(c, f)| *c == f.unwrap_or(None)));
        let pairs = open
            .into_iter()
            .filter(|&(b, a)| match blockers.iter().position(|&x| x == b) {
                None => true,
                Some(i) => {
                    let target = is_constrained(a).then_some(a);
                    valid.iter().any(|v| consistent(v) && v[i] == target)
                }
            })
            .collect();
        (pairs, done)
    }
}

fn enumerate(options: &[Vec<ObjectId>], current: &mut Vec<Choice>, visit: &mut dyn FnMut(&[Choice])) {
    let i = current.len();
    if i == options.len() {
        visit(current);
        return;
    }
    current.push(None);
    enumerate(options, current, visit);
    current.pop();
    for &a in &options[i] {
        current.push(Some(a));
        enumerate(options, current, visit);
        current.pop();
    }
}
