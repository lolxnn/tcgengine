//! The card language's formatter (toolchain step 5, `docs/archive/ROADMAP-to-2026-12-01.md`): one canonical layout for
//! `.card`, `.sx` and the prelude, so that diffs show changes of meaning only and a rewrite can be printed
//! instead of patched.
//!
//! The rules:
//! - A list stays on one line when it fits within [`WIDTH`] columns and holds no comment, unless it has
//!   a body of two statements or more (a trigger, a definition, an `if`: forms whose shape ends with
//!   `STMT…`, `RULE…` or `ABILITY…`), which is one per line.
//! - Otherwise its head line keeps the head, the atoms after it and the first list (a definition's
//!   parameters, a trigger's pattern, a target's set), while they fit, except in a titled form
//!   (`(card "Name" …)`: its fields one per line); every other argument starts a line
//!   of its own, two columns in. An option keeps its value with it, and a run of short options (an
//!   atom value, or none) shares a line.
//! - Comments keep their owner (`reader::attach`): above the form they lead, at its indentation, or
//!   before the `)` of the list they trail.
//! - Blank lines are kept, one at most: between forms, between comments, and between a comment and its
//!   form. The prelude's doc groups are the comment blocks they separate.
//! - Atoms and strings are printed as written. Nothing is reordered: some forms read their options by
//!   position, so a canonical option order is a separate change checked by the compiled IR.
//!
//! A gate test (`tests/format.rs`) formats every file and checks that it reads back to the same forms
//! with the same comments and blank lines, and that formatting twice changes nothing.

use crate::reader::{Comment, Owner, ReadError, Span, Sx, attach, read_with_comments};
use std::collections::HashMap;

/// The width a one-line list must fit in.
pub const WIDTH: usize = 100;

struct Printer<'a> {
    src: &'a str,
    /// Comments leading each form, by its span; comments trailing each list, by its span.
    leads: HashMap<(u32, u32), Vec<&'a Comment>>,
    trails: HashMap<(u32, u32), Vec<&'a Comment>>,
    out: String,
}

fn key(s: Span) -> (u32, u32) {
    (s.start, s.end)
}

fn is_option(x: &Sx) -> bool {
    x.atom().is_some_and(|a| a.starts_with(':') && a.len() > 1)
}

/// Whether the option at `items[j]` takes `items[j + 1]` as its value: not if that is another option,
/// nor when the form's shape says the option is a flag (`:sorcery`); otherwise it does.
fn has_value(items: &[Sx], j: usize) -> bool {
    let Some(v) = items.get(j + 1) else { return false };
    if is_option(v) {
        return false;
    }
    let (Some(head), Some(k)) = (items.first().and_then(Sx::atom), items[j].atom()) else { return true };
    crate::compile::option_takes_value(head, &k[1..]).unwrap_or(true)
}

impl<'a> Printer<'a> {
    fn text(&self, x: &Sx) -> &'a str {
        let s = x.span();
        &self.src[s.start as usize..s.end as usize]
    }

    /// Whether the source has a blank line between bytes `from` and `to`.
    fn blank(&self, from: u32, to: u32) -> bool {
        from < to && self.src[from as usize..to as usize].matches('\n').count() > 1
    }

    fn led(&self, x: &Sx) -> bool {
        self.leads.contains_key(&key(x.span()))
    }

    /// Where a form starts, its leading comments included.
    fn start(&self, x: &Sx) -> u32 {
        self.leads.get(&key(x.span())).and_then(|c| c.first()).map_or(x.span().start, |c| c.span.start)
    }

    /// The form on one line, if it can be (no comment inside).
    fn flat(&self, x: &Sx) -> Option<String> {
        match x {
            Sx::List(items, _) => {
                if self.trails.contains_key(&key(x.span())) || items.iter().any(|i| self.led(i)) {
                    return None;
                }
                let parts = items.iter().map(|i| self.flat(i)).collect::<Option<Vec<_>>>()?;
                Some(format!("({})", parts.join(" ")))
            }
            _ => Some(self.text(x).to_string()),
        }
    }

    /// Comment lines at `indent`, each ending its line, with the blank lines the source has between them.
    fn comments(&mut self, cs: &[&Comment], indent: usize) {
        for (i, c) in cs.iter().enumerate() {
            if i > 0 && self.blank(cs[i - 1].span.end, c.span.start) {
                self.out.push('\n');
            }
            self.out.push_str(&" ".repeat(indent));
            self.out.push_str(&self.src[c.span.start as usize..c.span.end as usize]);
            self.out.push('\n');
        }
    }

    /// A form's leading comments, then a blank line if the source has one before the form itself.
    fn lead(&mut self, x: &Sx, indent: usize) {
        if let Some(cs) = self.leads.get(&key(x.span())).cloned() {
            self.comments(&cs, indent);
            if self.blank(cs.last().unwrap().span.end, x.span().start) {
                self.out.push('\n');
            }
        }
    }

    /// Print `x` at column `col` (the cursor is there already), its lines after the first at `indent`.
    fn form(&mut self, x: &Sx, col: usize, indent: usize) {
        // Where its body starts, if it has one: after that many positional arguments (a trigger's
        // pattern, an `if`'s condition, a definition's name and parameters), options aside.
        let body_after = x.head().and_then(crate::compile::body_after);
        let positional: Vec<usize> = match x.list() {
            Some(l) => {
                let mut out = Vec::new();
                let mut j = 1;
                while j < l.len() {
                    if is_option(&l[j]) {
                        j += if has_value(l, j) { 2 } else { 1 };
                        continue;
                    }
                    out.push(j);
                    j += 1;
                }
                out
            }
            None => Vec::new(),
        };
        // The body's items: one per line when there are two or more, even when they'd fit on one.
        let body_start = body_after.and_then(|k| positional.get(k).copied());
        let body = body_start.is_some_and(|s| positional.iter().filter(|&&j| j >= s).count() >= 2);
        // A top-level titled form (a card, a scenario's test) lists its fields one per line.
        let titled_top = indent == 0
            && col == 0
            && x.list().is_some_and(|l| {
                matches!(l.get(1), Some(Sx::Str(..))) && l.iter().filter(|i| i.list().is_some()).count() >= 2
            });
        if !body
            && !titled_top
            && let Some(f) = self.flat(x)
            && col + f.len() <= WIDTH
        {
            self.out.push_str(&f);
            return;
        }
        let Sx::List(items, span) = x else {
            self.out.push_str(self.text(x));
            return;
        };
        self.out.push('(');
        let mut col = col + 1;
        let inner = indent + 2;
        // The head line: the head, then atoms and the first list, while they fit and carry no comment.
        let mut i = 0;
        let mut list_seen = false;
        while i < items.len() {
            let it = &items[i];
            // Never a body item. After the first list, only a body form's options (before its body:
            // `(activated (cost (tap)) :sorcery`); another form's go below it, together.
            let options_of_body_form = body_start.is_some() && is_option(it);
            if i > 0 && (self.led(it) || (list_seen && !options_of_body_form) || body_start.is_some_and(|s| i >= s)) {
                break;
            }
            let list = it.list().is_some();
            // A titled form (`(card "Name" …)`, `(test "…" …)`) lists its fields one per line.
            let titled = i > 1 && items[1..i].iter().any(|x| matches!(x, Sx::Str(..)));
            if i > 0 && list && titled {
                break;
            }
            // An option goes on the head line only with its value.
            let (piece, n) = if i > 0 && is_option(it) && has_value(items, i) {
                let v = &items[i + 1];
                match (self.led(v), self.flat(v)) {
                    (false, Some(fv)) => (format!("{} {fv}", self.text(it)), 2),
                    _ => break,
                }
            } else {
                match self.flat(it) {
                    Some(f) => (f, 1),
                    // A first list right after the head that can't be flat still starts on the head line.
                    None if i == 1 && list => {
                        self.out.push(' ');
                        self.form(it, col + 1, inner);
                        i += 1;
                        break;
                    }
                    None => {
                        if i == 0 {
                            self.form(it, col, inner);
                            i = 1;
                        }
                        break;
                    }
                }
            };
            let sep = usize::from(i > 0);
            if i > 0 && col + sep + piece.len() > WIDTH {
                if list && i == 1 && self.flat(it).is_some() {
                    // The first argument, a list too long for the head line: it breaks there (a
                    // further one moves below, instead of breaking far to the right).
                    self.out.push(' ');
                    self.form(it, col + 1, inner);
                    i += 1;
                }
                break;
            }
            if i > 0 {
                self.out.push(' ');
            }
            self.out.push_str(&piece);
            col += sep + piece.len();
            list_seen |= list;
            i += n;
        }
        // The rest: each on a line of its own, an option with its value, runs of short options together.
        let mut prev_end = items[..i].last().map_or(span.start + 1, |x| x.span().end);
        while i < items.len() {
            let it = &items[i];
            self.out.push('\n');
            if self.blank(prev_end, self.start(it)) {
                self.out.push('\n');
            }
            self.lead(it, inner);
            self.out.push_str(&" ".repeat(inner));
            if is_option(it) {
                // A run of options with atom values (or none), while it fits.
                let mut line = inner;
                let mut first = true;
                while let Some(k) = items.get(i).filter(|k| is_option(k) && (first || !self.led(k))) {
                    let v = if has_value(items, i) { items.get(i + 1).filter(|v| !self.led(v)) } else { None };
                    let short = v.is_none_or(|v| v.list().is_none());
                    if !first && !short {
                        break;
                    }
                    let piece = match v {
                        Some(v) if short => format!("{} {}", self.text(k), self.text(v)),
                        _ => self.text(k).to_string(),
                    };
                    if !first && line + 1 + piece.len() > WIDTH {
                        break;
                    }
                    if !first {
                        self.out.push(' ');
                        line += 1;
                    }
                    match v {
                        Some(v) if !short => {
                            // An option with a list value: the value after it, broken if it must be.
                            let kt = self.text(k);
                            self.out.push_str(kt);
                            self.out.push(' ');
                            self.form(v, line + kt.len() + 1, inner);
                            prev_end = v.span().end;
                            i += 2;
                            break;
                        }
                        _ => {
                            self.out.push_str(&piece);
                            line += piece.len();
                            prev_end = v.map_or(k.span().end, |v| v.span().end);
                            i += if v.is_some() { 2 } else { 1 };
                        }
                    }
                    first = false;
                }
                continue;
            }
            self.form(it, inner, inner);
            prev_end = it.span().end;
            i += 1;
        }
        if let Some(cs) = self.trails.get(&key(*span)).cloned() {
            self.out.push('\n');
            if self.blank(prev_end, cs[0].span.start) {
                self.out.push('\n');
            }
            self.comments(&cs, inner);
            self.out.push_str(&" ".repeat(indent));
        }
        self.out.push(')');
    }
}

/// The source in the canonical layout.
pub fn format(src: &str) -> Result<String, ReadError> {
    let (forms, comments) = read_with_comments(src)?;
    let owners = attach(src, &forms, &comments);
    let mut p = Printer { src, leads: HashMap::new(), trails: HashMap::new(), out: String::new() };
    let mut end_comments = Vec::new();
    for (c, o) in comments.iter().zip(&owners) {
        match o {
            Owner::Leads(s) => p.leads.entry(key(*s)).or_default().push(c),
            Owner::Trails(s) => p.trails.entry(key(*s)).or_default().push(c),
            Owner::End => end_comments.push(c),
        }
    }
    let mut prev_end = None;
    for f in &forms {
        if let Some(e) = prev_end {
            p.out.push('\n');
            if p.blank(e, p.start(f)) {
                p.out.push('\n');
            }
        }
        p.lead(f, 0);
        p.form(f, 0, 0);
        prev_end = Some(f.span().end);
    }
    if !end_comments.is_empty() {
        if let Some(e) = prev_end {
            p.out.push('\n');
            if p.blank(e, end_comments[0].span.start) {
                p.out.push('\n');
            }
        }
        p.comments(&end_comments, 0);
        return Ok(p.out);
    }
    if !p.out.is_empty() {
        p.out.push('\n');
    }
    Ok(p.out)
}
