//! Runtime values of program bindings (ir-v2 §6.2).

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
}

impl Value {
    /// The objects this value denotes (none for non-object values).
    pub fn objects(&self) -> Vec<ObjectId> {
        match self {
            Value::Object(o) => alloc::vec![*o],
            Value::Objects(v) => v.clone(),
            _ => Vec::new(),
        }
    }
    pub fn players(&self) -> Vec<PlayerId> {
        match self {
            Value::Player(p) => alloc::vec![*p],
            Value::Players(v) => v.clone(),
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
        }
    }
}
