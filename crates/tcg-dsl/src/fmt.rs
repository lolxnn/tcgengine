//! Canonical formatter: AST → source. Whole-line comments are preserved.

use crate::ast::*;

const IND: &str = "    ";

pub fn file(f: &File) -> String {
    let mut out = String::new();
    // A blank line separates paragraphs as in the source, and always follows a multi-line card.
    let mut force_blank = false;
    for item in &f.items {
        let blank = match item {
            TopItem::Comment { blank_before, .. } | TopItem::Selector { blank_before, .. } => *blank_before,
            TopItem::Card(c) => c.blank_before,
        };
        if !out.is_empty() && (blank || force_blank) {
            out.push('\n');
        }
        let before = out.len();
        match item {
            TopItem::Comment { text, .. } => {
                out.push_str(text);
                out.push('\n');
            }
            TopItem::Selector { name, expr, .. } => out.push_str(&format!("selector {name} = {}\n", sel(expr))),
            TopItem::Card(c) => card(c, &mut out),
        }
        force_blank = matches!(item, TopItem::Card(_)) && out[before..].lines().count() > 1;
    }
    out
}

fn syms(v: &[String]) -> String {
    v.iter().map(|s| format!("{{{s}}}")).collect()
}

fn signed(n: i64) -> String {
    if n >= 0 { format!("+{n}") } else { n.to_string() }
}

fn card(c: &Card, out: &mut String) {
    // Cards made only of one-line items (vanilla creatures, basic lands) stay on one line.
    let simple =
        c.items.iter().all(|i| matches!(i, Item::Cost(..) | Item::Type { .. } | Item::Pt(..) | Item::Keyword(_)));
    if simple {
        let mut parts = Vec::new();
        for item in &c.items {
            let mut s = String::new();
            item_line(item, &mut s);
            parts.push(s);
        }
        let line = format!("card \"{}\" {{ {} }}", c.name, parts.join("  "));
        if line.chars().count() <= 100 {
            out.push_str(&line);
            out.push('\n');
            return;
        }
    }
    out.push_str(&format!("card \"{}\" {{\n", c.name));
    for item in &c.items {
        out.push_str(IND);
        item_line(item, out);
        out.push('\n');
    }
    out.push_str("}\n");
}

fn item_line(item: &Item, out: &mut String) {
    {
        match item {
            Item::Comment(s) => out.push_str(s),
            Item::Cost(s, _) => out.push_str(&format!("cost {}", syms(s))),
            Item::Type { supertypes, types, subtypes, .. } => {
                let mut words: Vec<&str> = supertypes.iter().chain(types).map(String::as_str).collect();
                let mut line = format!("type {}", words.join(" "));
                if !subtypes.is_empty() {
                    words = subtypes.iter().map(String::as_str).collect();
                    line.push_str(&format!(" — {}", words.join(" ")));
                }
                out.push_str(&line);
            }
            Item::Pt(p, t, _) => out.push_str(&format!("pt {p}/{t}")),
            Item::Keyword(k) => {
                out.push_str(&k.name);
                if !k.cost.is_empty() {
                    out.push_str(&format!(" {}", syms(&k.cost)));
                }
            }
            Item::Spell(body, _) => {
                out.push_str("spell ");
                block(body, 1, out);
            }
            Item::Activated { cost, body, .. } => {
                out.push_str(&format!("activated {}: ", syms(cost)));
                body_or_block(body, out);
            }
            Item::Triggered { when, body, .. } => {
                let w = match when {
                    Trigger::ThisDies => "dies",
                    Trigger::ThisEnters => "enters",
                };
                out.push_str(&format!("triggered when this {w}: "));
                body_or_block(body, out);
            }
            Item::StaticPump { affected, power, toughness, .. } => {
                out.push_str(&format!("static {{ {} get {}/{} }}", sel(affected), signed(*power), signed(*toughness)))
            }
            Item::StaticPrevent { name, to, n, .. } => {
                out.push_str(&format!("static replace damage {name} to {} {{ prevent {n} of {name} }}", sel(to)))
            }
        }
    }
}

fn body_or_block(body: &[Stmt], out: &mut String) {
    let real: Vec<&Stmt> = body.iter().filter(|s| !matches!(s, Stmt::Comment(_))).collect();
    if real.len() == 1 && real.len() == body.len() {
        out.push_str(&stmt(real[0]));
    } else {
        block(body, 1, out);
    }
}

fn block(body: &[Stmt], depth: usize, out: &mut String) {
    out.push_str("{\n");
    for s in body {
        out.push_str(&IND.repeat(depth + 1));
        out.push_str(&stmt(s));
        out.push('\n');
    }
    out.push_str(&IND.repeat(depth));
    out.push('}');
}

fn stmt(s: &Stmt) -> String {
    let who = |w: &Option<String>, you: &str, other: &str| match w {
        None => you.to_string(),
        Some(w) => format!("{w} {other}"),
    };
    match s {
        Stmt::Comment(c) => c.clone(),
        Stmt::Target { name, sel: s, .. } => format!("target {name}: {}", sel(s)),
        Stmt::Deal { n, to, .. } => format!("deal {n} damage to {to}"),
        Stmt::Counter { what, .. } => format!("counter {what}"),
        Stmt::Destroy { what, .. } => format!("destroy {what}"),
        Stmt::Draw { who: w, n, .. } => format!("{} {n}", who(w, "draw", "draws")),
        Stmt::Gain { who: w, n, .. } => format!("{} {n} life", who(w, "gain", "gains")),
        Stmt::Lose { who: w, n, .. } => format!("{} {n} life", who(w, "lose", "loses")),
        Stmt::Add { mana, .. } => format!("add {}", syms(mana)),
        Stmt::Pump { what, power, toughness, .. } => {
            format!("{what} gets {}/{} until end of turn", signed(*power), signed(*toughness))
        }
    }
}

/// Precedence: 0 = or, 1 = and, 2 = atom.
fn sel_p(s: &Sel, min: u8) -> String {
    let (text, prec) = match s {
        Sel::Name(n, _) => (n.clone(), 2),
        Sel::Not(x) => (format!("!{}", sel_p(x, 2)), 2),
        Sel::YouControl(x) => (format!("{} you control", sel_p(x, 2)), 2),
        Sel::And(v) => (v.iter().map(|x| sel_p(x, 2)).collect::<Vec<_>>().join(" & "), 1),
        Sel::Or(v) => (v.iter().map(|x| sel_p(x, 1)).collect::<Vec<_>>().join(" | "), 0),
    };
    if prec < min { format!("({text})") } else { text }
}

pub fn sel(s: &Sel) -> String {
    sel_p(s, 0)
}
