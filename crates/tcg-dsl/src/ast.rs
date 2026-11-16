//! Abstract syntax. Keeps source-level names (target names, prelude selector names) so the
//! formatter can print it back.

use crate::Span;

#[derive(Clone, Debug)]
pub struct File {
    pub items: Vec<TopItem>,
}

#[derive(Clone, Debug)]
pub enum TopItem {
    Comment {
        text: String,
        blank_before: bool,
    },
    /// `selector NAME = EXPR` (prelude)
    Selector {
        name: String,
        expr: Sel,
        span: Span,
        blank_before: bool,
    },
    Card(Card),
}

#[derive(Clone, Debug)]
pub struct Card {
    pub name: String,
    pub span: Span,
    pub blank_before: bool,
    pub items: Vec<Item>,
}

#[derive(Clone, Debug)]
pub enum Item {
    Comment(String),
    Cost(Vec<String>, Span),
    Type { supertypes: Vec<String>, types: Vec<String>, subtypes: Vec<String>, span: Span },
    Pt(i64, i64, Span),
    Keyword(Kw),
    Spell(Vec<Stmt>, Span),
    Activated { cost: Vec<String>, body: Vec<Stmt>, span: Span },
    Triggered { when: Trigger, body: Vec<Stmt>, span: Span },
    StaticPump { affected: Sel, power: i64, toughness: i64, span: Span },
    StaticPrevent { name: String, to: Sel, n: i64, span: Span },
}

#[derive(Clone, Debug)]
pub struct Kw {
    pub name: String,
    /// Cost argument, e.g. `ward {2}`.
    pub cost: Vec<String>,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    ThisEnters,
    ThisDies,
}

#[derive(Clone, Debug)]
pub enum Stmt {
    Comment(String),
    Target {
        name: String,
        sel: Sel,
        span: Span,
    },
    Deal {
        n: i64,
        to: String,
        span: Span,
    },
    Counter {
        what: String,
        span: Span,
    },
    Destroy {
        what: String,
        span: Span,
    },
    /// `[who] draw(s) N`
    Draw {
        who: Option<String>,
        n: i64,
        span: Span,
    },
    Gain {
        who: Option<String>,
        n: i64,
        span: Span,
    },
    Lose {
        who: Option<String>,
        n: i64,
        span: Span,
    },
    Add {
        mana: Vec<String>,
        span: Span,
    },
    /// `t gets +P/+T until end of turn`
    Pump {
        what: String,
        power: i64,
        toughness: i64,
        span: Span,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sel {
    Name(String, Span),
    /// `X you control`
    YouControl(Box<Sel>),
    Not(Box<Sel>),
    And(Vec<Sel>),
    Or(Vec<Sel>),
}
