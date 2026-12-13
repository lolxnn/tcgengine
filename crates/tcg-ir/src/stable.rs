//! The hashes of the per-card verification record (master plan step 4;
//! `docs/reports/2026-12-02-step-4-record-proposal.md` §2, decided 2026-12-02).
//!
//! A hash is 64 bits: the first 8 bytes (little-endian) of SipHash-2-4-128 (`tcg_base`) over the stable
//! encoding (`derive(Canon)`: variants tagged by name, never by position or `Debug` text). It changes
//! when what is encoded changes in meaning, not when the IR's Rust representation is reordered.
//!
//! - **The card hash** ([`card_hash`]): the normal form ([`crate::normal`]) of every card a file
//!   defines (faces, halves, adventure, prototype, bestow, prepare, the tokens and emblems it
//!   creates are inside it), then each keyword it names, followed through the keywords those
//!   definitions name, with the normal form of its prelude definition (a keyword is identity in the IR,
//!   `prog/abilities.rs` `Ability::Keyword`). A keyword the kernel implements (no prelude definition) adds
//!   only its name: a change to its procedure is a kernel change, which the record's `kernel` column
//!   and `tcg verify stale` follow.
//! - **The corpus version** is `tcg_lang::Prelude::version` (the prelude's macros as parsed trees,
//!   the keywords' compiled abilities, the form signatures as parsed shapes): it lives where those
//!   are.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use tcg_base::{Canon, SipHasher128};

use crate::{Ability, CardDef, normal};

/// 64 bits of SipHash-2-4-128 over a value's stable encoding.
pub fn hash64<T: Canon + ?Sized>(x: &T) -> u64 {
    let mut h = SipHasher128::default();
    x.canon(&mut h);
    let b = h.finish().0;
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

/// The keywords the cards name, followed through the definitions in `keywords` (a definition whose
/// abilities name another keyword), sorted.
pub fn keywords_named(defs: &[CardDef], keywords: &[(String, Vec<Ability>)]) -> Vec<String> {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut todo: Vec<String> = defs.iter().flat_map(normal::keywords_named).collect();
    while let Some(k) = todo.pop() {
        if !seen.insert(k.clone()) {
            continue;
        }
        if let Some((_, abilities)) = keywords.iter().find(|(n, _)| *n == k) {
            // A keyword's own abilities, as a card holding them would name them.
            let holder = CardDef { abilities: abilities.clone(), ..empty() };
            todo.extend(normal::keywords_named(&holder));
        }
    }
    seen.into_iter().collect()
}

/// The card hash of the cards one file defines (see the module doc), with the prelude's compiled
/// keyword definitions (`tcg_lang::Prelude::keywords`).
pub fn card_hash(defs: &[CardDef], keywords: &[(String, Vec<Ability>)]) -> u64 {
    let cards: Vec<CardDef> = defs.iter().map(normal::card).collect();
    let named: Vec<(String, Option<Vec<Ability>>)> = keywords_named(defs, keywords)
        .into_iter()
        .map(|k| {
            let def = keywords.iter().find(|(n, _)| *n == k).map(|(_, a)| a.iter().map(normal::ability).collect());
            (k, def)
        })
        .collect();
    hash64(&(cards, named))
}

/// The hash as the record writes it: 16 lowercase hex digits.
pub fn hex(h: u64) -> String {
    alloc::format!("{h:016x}")
}

fn empty() -> CardDef {
    CardDef {
        name: String::new(),
        oracle_id: None,
        mana_cost: None,
        supertypes: Vec::new(),
        types: Vec::new(),
        subtypes: Vec::new(),
        power: None,
        toughness: None,
        colors: Vec::new(),
        loyalty: None,
        abilities: Vec::new(),
        back: None,
        adventure: None,
        prototype: None,
        bestow: None,
        prepare: None,
        modal: false,
        halves: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Expr, Program, Stmt, Verb};

    fn card(name: &str, abilities: Vec<Ability>) -> CardDef {
        CardDef { name: name.into(), abilities, ..empty() }
    }

    fn kw(name: &str) -> Ability {
        Ability::Keyword(name.into(), Vec::new())
    }

    /// Pinned: a change here moves every card hash on record (`cards/verify/`). Re-pin only with a
    /// reason, and regenerate the gate rows (`tcg verify gate --write`).
    #[test]
    fn pinned() {
        assert_eq!(hex(card_hash(&[card("A", Vec::new())], &[])), "8bb568ca67060b9c");
    }

    /// The keywords a card names are followed through their definitions; their definitions are part of
    /// the hash, and only theirs.
    #[test]
    fn keywords_followed() {
        let keywords = alloc::vec![
            ("outer".into(), alloc::vec![kw("inner")]),
            ("inner".into(), alloc::vec![Ability::Spell(Program::default())]),
            ("unused".into(), Vec::new()),
        ];
        let c = card("A", alloc::vec![kw("outer"), kw("flying")]);
        assert_eq!(keywords_named(core::slice::from_ref(&c), &keywords), ["flying", "inner", "outer"]);
        let h = card_hash(core::slice::from_ref(&c), &keywords);
        let mut changed = keywords.clone();
        changed[1].1 = Vec::new();
        assert_ne!(card_hash(core::slice::from_ref(&c), &changed), h, "a named definition changed");
        changed = keywords.clone();
        changed[2].1 = alloc::vec![kw("x")];
        assert_eq!(card_hash(core::slice::from_ref(&c), &changed), h, "an unnamed definition changed");
    }

    /// A keyword named only inside a token the card creates is the card's too.
    #[test]
    fn keywords_in_tokens() {
        let token = card("Germ", alloc::vec![kw("haste")]);
        let create = Stmt::Verb(Verb::CreateTokens {
            def: alloc::boxed::Box::new(token),
            count: Expr::Int(1),
            under: Expr::You,
            tapped: false,
            attacking: false,
            attacks: None,
            pt: None,
        });
        let c = card("A", alloc::vec![Ability::Spell(Program { body: alloc::vec![create], ..Program::default() })]);
        assert_eq!(keywords_named(&[c], &[]), ["haste"]);
    }

    /// Equal normal forms hash equal: `and` in another order, bindings numbered otherwise.
    #[test]
    fn normal_form_hashed() {
        let and = |a: Expr, b: Expr| Expr::And(alloc::vec![a, b]);
        let spell = |e: Expr| {
            card("A", alloc::vec![Ability::Spell(Program { body: alloc::vec![Stmt::Yield(e)], ..Program::default() })])
        };
        let a = spell(and(Expr::You, Expr::X));
        let b = spell(and(Expr::X, Expr::You));
        assert_eq!(card_hash(core::slice::from_ref(&a), &[]), card_hash(&[b], &[]));
        assert_ne!(card_hash(&[a], &[]), card_hash(&[spell(Expr::You)], &[]));
    }
}
