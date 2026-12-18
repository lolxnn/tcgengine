//! Runtime values of program bindings (arch: language.ir.bindings).

use alloc::vec::Vec;

use tcg_base::{Canon, Sink};

use crate::ids::{ObjectId, PlayerId};

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Value {
    /// Unbound, or a target that became illegal (608.2b): actions on it do nothing.
    #[default]
    None,
    Int(i64),
    Bool(bool),
    Player(PlayerId),
    Players(Vec<PlayerId>),
    Object(ObjectId),
    Objects(Vec<ObjectId>),
    /// A multi-target slot's targets (objects and/or players, 601.2c).
    Targets(Vec<crate::protocol::TargetChoice>),
    /// 601.2d: a division among targets.
    Shares(Vec<(crate::protocol::TargetChoice, u32)>),
    /// A mana cost as a value (202.1: "its mana cost", a flashback cost).
    Mana(tcg_ir::ManaCost),
    /// A predicate: a keyword's predicate argument ("affinity for [text]").
    Pred(alloc::sync::Arc<tcg_ir::Pred>),
    /// A cost: a keyword's cost argument ("ward—pay 3 life").
    Cost(alloc::sync::Arc<tcg_ir::Cost>),
    /// 701.38a: the votes of a vote, in the order cast: each its voter and what it's for (an option's
    /// number, an object or a player).
    Votes(Vec<(PlayerId, Value)>),
}

impl Value {
    /// The objects this value denotes (none for non-object values).
    pub fn objects(&self) -> Vec<ObjectId> {
        match self {
            Value::Object(o) => alloc::vec![*o],
            Value::Objects(v) => v.clone(),
            Value::Targets(v) => v
                .iter()
                .filter_map(|t| match t {
                    crate::protocol::TargetChoice::Object(o) => Some(*o),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }
    pub fn players(&self) -> Vec<PlayerId> {
        match self {
            Value::Player(p) => alloc::vec![*p],
            Value::Players(v) => v.clone(),
            Value::Targets(v) => v
                .iter()
                .filter_map(|t| match t {
                    crate::protocol::TargetChoice::Player(p) => Some(*p),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }
    pub fn int(&self) -> i64 {
        match self {
            Value::Int(n) => *n,
            Value::Bool(b) => i64::from(*b),
            _ => 0,
        }
    }
    pub fn truthy(&self) -> bool {
        matches!(self, Value::Bool(true))
    }
}

impl Canon for Value {
    fn canon<S: Sink>(&self, s: &mut S) {
        match self {
            Value::None => s.u8(0),
            Value::Int(n) => {
                s.u8(1);
                s.i64(*n);
            }
            Value::Bool(b) => {
                s.u8(2);
                s.bool(*b);
            }
            Value::Player(p) => {
                s.u8(3);
                p.canon(s);
            }
            Value::Players(v) => {
                s.u8(4);
                v.canon(s);
            }
            Value::Object(o) => {
                s.u8(5);
                o.canon(s);
            }
            Value::Objects(v) => {
                s.u8(6);
                v.canon(s);
            }
            Value::Targets(v) => {
                s.u8(7);
                s.len(v.len());
                for t in v {
                    canon_target(t, s);
                }
            }
            Value::Shares(v) => {
                s.u8(8);
                s.len(v.len());
                for (t, n) in v {
                    canon_target(t, s);
                    s.u32(*n);
                }
            }
            Value::Mana(m) => {
                s.u8(9);
                s.u32(m.generic);
                for n in m.colored {
                    s.u32(n);
                }
                s.u32(m.x);
                if m.phyrexian != [0; 5] {
                    s.u8(0x50);
                    for n in m.phyrexian {
                        s.u32(n);
                    }
                }
                // 107.4e: written only when present (earlier encodings unchanged).
                if m.hybrid != [0; 10] || m.twobrid != [0; 5] {
                    s.u8(0x48);
                    for n in m.hybrid.iter().chain(m.twobrid.iter()) {
                        s.u8(*n);
                    }
                }
            }
            Value::Pred(p) => {
                s.u8(10);
                p.canon(s);
            }
            Value::Cost(c) => {
                s.u8(11);
                c.canon(s);
            }
            Value::Votes(v) => {
                s.u8(12);
                s.len(v.len());
                for (p, c) in v {
                    p.canon(s);
                    c.canon(s);
                }
            }
        }
    }
}

impl Canon for crate::protocol::TargetChoice {
    fn canon<S: Sink>(&self, s: &mut S) {
        canon_target(self, s);
    }
}

fn canon_target<S: Sink>(t: &crate::protocol::TargetChoice, s: &mut S) {
    match t {
        crate::protocol::TargetChoice::Object(o) => {
            s.u8(0);
            o.canon(s);
        }
        crate::protocol::TargetChoice::Player(p) => {
            s.u8(1);
            p.canon(s);
        }
    }
}
