//! Combat declarations validated as a whole (arch: engine.turn.attack, engine.turn.blocks; 509.1b–c).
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
//! per-pair rules still apply).

use alloc::vec::Vec;

use tcg_ir::Mod;

use crate::chars::Subject;
use crate::game::Game;
use crate::ids::{ObjectId, PlayerId};

const SEARCH_LIMIT: usize = 1 << 16;

/// One relevant blocker's choice: the constrained attackers it blocks, as bits of its options; none
/// may mean it blocks other attackers. 509.1a: several, if it can block additional creatures.
type Choice = u32;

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
        // 509.1c: "blocks if able", whichever attacker: (blocker, how many such requirements).
        let mut must_any: Vec<(ObjectId, u32)> = Vec::new();
        let mut blockers_all: Vec<ObjectId> = all.iter().map(|p| p.0).collect();
        blockers_all.sort();
        blockers_all.dedup();
        for &b in &blockers_all {
            let mut any = 0;
            for (m, ctx, env) in self.legal_mods_env(Subject::Object(b)) {
                match m {
                    Mod::MustBlock(e) => {
                        for a in self.eval(ctx, &env, &e).objects() {
                            if attackers.contains(&a) {
                                must_block.push((b, a));
                            }
                        }
                    }
                    Mod::MustBlockAny => any += 1,
                    _ => {}
                }
            }
            if any > 0 {
                must_any.push((b, any));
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
        // A blocker that "blocks if able" and can block no constrained attacker is judged by itself: its
        // requirement can be obeyed whatever the others do (`blockers_all` are those able to block).
        let blocks_already = |b: ObjectId| declared.iter().any(|d| d.0 == b);
        if constrained.is_empty() {
            return (open, must_any.iter().all(|&(b, _)| blocks_already(b)));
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
        if options.iter().any(|o| o.len() > 31) {
            return (open, true);
        }
        let alone_done = must_any.iter().all(|&(b, _)| blockers.contains(&b) || blocks_already(b));
        // How many "blocks if able" requirements each relevant blocker has, and whether an unconstrained
        // attacker can satisfy them: then its choices have one more bit, past its options, for "blocks others".
        let any: Vec<u32> = blockers.iter().map(|&b| must_any.iter().find(|m| m.0 == b).map_or(0, |m| m.1)).collect();
        let others_bit: Vec<Choice> = blockers
            .iter()
            .zip(&options)
            .zip(&any)
            .map(|((&b, o), &n)| {
                let elsewhere = n > 0 && all.iter().any(|&(x, a)| x == b && !is_constrained(a));
                if elsewhere { 1 << o.len() } else { 0 }
            })
            .collect();
        let widths: Vec<usize> =
            options.iter().zip(&others_bit).map(|(o, &bit)| o.len() + usize::from(bit != 0)).collect();
        let room: Vec<u32> = blockers.iter().map(|&b| self.block_capacity(b)).collect();
        // 509.1a: the sets of attackers each may block, within its number.
        let mut size: usize = 1;
        for (&w, &n) in widths.iter().zip(&room) {
            size = size.saturating_mul(subsets(w, n));
        }
        if size > SEARCH_LIMIT {
            return (open, true);
        }
        let choices: Vec<Vec<Choice>> = widths
            .iter()
            .zip(&room)
            .map(|(&w, &n)| {
                let mut out = Vec::new();
                choose(w, n, 0, 0, &mut out);
                out
            })
            .collect();
        let blocks = |i: usize, c: Choice, a: ObjectId| {
            options[i].iter().position(|&x| x == a).is_some_and(|k| c & (1 << k) != 0)
        };
        // Every assignment that breaks no restriction, with the requirements it obeys.
        let mut legal: Vec<(Vec<Choice>, u32)> = Vec::new();
        let mut current: Vec<Choice> = Vec::with_capacity(blockers.len());
        enumerate(&choices, &mut current, &mut |v| {
            let on = |a: ObjectId| v.iter().enumerate().filter(|&(i, &c)| blocks(i, c, a)).count() as u32;
            if !constrained.iter().all(|&(a, min, _)| {
                let n = on(a);
                n == 0 || n >= min
            }) {
                return;
            }
            let lure_obeyed: u32 = constrained.iter().filter(|x| x.2).map(|x| on(x.0)).sum();
            let must_obeyed = must_block
                .iter()
                .filter(|(b, a)| blockers.iter().position(|x| x == b).is_some_and(|i| blocks(i, v[i], *a)))
                .count() as u32;
            // 509.1c: "must be blocked if able": obeyed when one or more creatures block it.
            let blocked_obeyed = must_be_blocked.iter().filter(|&&a| on(a) > 0).count() as u32;
            // 509.1c: "blocks if able": obeyed when it blocks anything.
            let any_obeyed: u32 = v.iter().zip(&any).filter(|x| *x.0 != 0).map(|x| x.1).sum();
            legal.push((v.to_vec(), lure_obeyed + must_obeyed + blocked_obeyed + any_obeyed));
        });
        let best = legal.iter().map(|x| x.1).max().unwrap_or(0);
        let valid: Vec<Vec<Choice>> = legal.into_iter().filter(|x| x.1 == best).map(|x| x.0).collect();
        // What is fixed so far, per relevant blocker: the constrained attackers it blocks, and the
        // number of others.
        let fixed: Vec<(Choice, u32)> = blockers
            .iter()
            .zip(&options)
            .map(|(&b, opts)| {
                let mine = declared.iter().filter(|d| d.0 == b);
                mine.fold((0, 0), |(set, others), d| match opts.iter().position(|&x| x == d.1) {
                    Some(k) => (set | 1 << k, others),
                    None => (set, others + 1),
                })
            })
            .collect();
        // Can the declaration so far still become this one, with `more` other blocks by blocker `i`?
        let reachable = |v: &[Choice], i: usize, more: u32| {
            v.iter().zip(&fixed).zip(&room).enumerate().all(|(k, ((&c, &(set, others)), &n))| {
                let bit = others_bit[k];
                let mut others = others + if k == i { more } else { 0 };
                if c & bit != 0 {
                    others = others.max(1);
                } else if bit != 0 && others > 0 {
                    return false;
                }
                c & set == set && (c & !bit).count_ones() + others <= n
            })
        };
        let is_now = |k: usize, c: Choice| {
            let (set, others) = fixed[k];
            c & !others_bit[k] == set && (others_bit[k] == 0 || (c & others_bit[k] != 0) == (others > 0))
        };
        let done = alone_done && valid.iter().any(|v| v.iter().enumerate().all(|(k, &c)| is_now(k, c)));
        let pairs = open
            .into_iter()
            .filter(|&(b, a)| match blockers.iter().position(|&x| x == b) {
                None => true,
                Some(i) if is_constrained(a) => valid.iter().any(|v| blocks(i, v[i], a) && reachable(v, i, 0)),
                Some(i) => valid.iter().any(|v| reachable(v, i, 1)),
            })
            .collect();
        (pairs, done)
    }
}

/// How many sets of at most `n` of `len` attackers there are.
fn subsets(len: usize, n: u32) -> usize {
    let (mut total, mut of_size) = (1usize, 1usize);
    for k in 1..=len.min(n as usize) {
        of_size = of_size.saturating_mul(len + 1 - k) / k;
        total = total.saturating_add(of_size);
    }
    total
}

/// Those sets, as bits.
fn choose(len: usize, n: u32, from: usize, set: Choice, out: &mut Vec<Choice>) {
    out.push(set);
    if n > 0 {
        for k in from..len {
            choose(len, n - 1, k + 1, set | 1 << k, out);
        }
    }
}

fn enumerate(choices: &[Vec<Choice>], current: &mut Vec<Choice>, visit: &mut dyn FnMut(&[Choice])) {
    let i = current.len();
    if i == choices.len() {
        visit(current);
        return;
    }
    for &c in &choices[i] {
        current.push(c);
        enumerate(choices, current, visit);
        current.pop();
    }
}
