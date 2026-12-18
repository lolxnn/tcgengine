//! Forms → IR v2 (arch: language.ir.card-file, language.ir.families), with prelude expansion and static checks (arch: language.compiler.checks):
//! types, binding scope, totality (no recursive prelude definitions).

use std::collections::{HashMap, HashSet};

use tcg_ir::*;

use crate::reader::{Span, Sx};

// One file per family of the card language (the families of `docs/language-reference.md`; card fields
// are compiled here).
mod abilities;
mod costs;
mod expressions;
mod modifications;
mod patterns;
mod predicates;
mod prelude;
mod rules;
mod signature;
#[rustfmt::skip]
mod signatures;
mod statements;
mod verbs;

use {
    abilities::*, costs::*, expressions::*, modifications::*, patterns::*, predicates::*, prelude::*, rules::*,
    statements::*, verbs::*,
};

/// For a form with a body of statements, rules or abilities (its shape has `HEADER…`, `STMT…`, `BODY…`,
/// `THEN…`, `RULE…` or `ABILITY…`; a prelude `defverb` or `defkeyword`), how many positional arguments come before the
/// body: a trigger's pattern, an `if`'s condition, a definition's name and parameters. The formatter
/// keeps those on the head line and puts the body below. `None`: no body.
pub(crate) fn body_after(head: &str) -> Option<usize> {
    static HEADS: std::sync::OnceLock<HashMap<&'static str, usize>> = std::sync::OnceLock::new();
    HEADS
        .get_or_init(|| {
            // (`effect`'s shape spells its durations as alternatives: its one argument is the duration.)
            // (`mode`, inside `choose-one`, has no shape of its own: its targets and statements are its body.)
            let mut m: HashMap<&'static str, usize> =
                HashMap::from([("defverb", 2), ("defkeyword", 2), ("effect", 1), ("mode", 0)]);
            for (_, h, s) in signatures::SIGNATURES {
                // The shape's words after the head, groups (`[…]`, `(…)`) as one word each.
                let mut words: Vec<String> = Vec::new();
                let mut depth = 0;
                let mut cur = String::new();
                for c in s.chars().skip(1).take(s.chars().count().saturating_sub(2)) {
                    match c {
                        '(' | '[' => {
                            depth += 1;
                            cur.push(c);
                        }
                        ')' | ']' => {
                            depth -= 1;
                            cur.push(c);
                        }
                        c if c.is_whitespace() && depth == 0 => {
                            if !cur.is_empty() {
                                words.push(core::mem::take(&mut cur));
                            }
                        }
                        c => cur.push(c),
                    }
                }
                if !cur.is_empty() {
                    words.push(cur);
                }
                let Some(body) = words
                    .iter()
                    .position(|w| ["HEADER…", "STMT…", "RULE…", "ABILITY…", "BODY…", "THEN…"].contains(&w.as_str()))
                else {
                    continue;
                };
                // Positional words before the body, past the head; an option's value isn't one.
                let mut k = 0;
                let mut i = 1;
                while i < body {
                    let w = &words[i];
                    if w.starts_with(':') {
                        i += 2;
                        continue;
                    }
                    if !w.starts_with('[') {
                        k += 1;
                    }
                    i += 1;
                }
                m.entry(h).or_insert(k);
            }
            m
        })
        .get(head)
        .copied()
}

/// Whether option `key` (without its colon) of the form `head` takes a value, by the form's shapes:
/// `Some(false)` for a flag (`:sorcery`), `None` when no shape of the form names it.
pub(crate) fn option_takes_value(head: &str, key: &str) -> Option<bool> {
    signatures::SIGNATURES.iter().filter(|(_, h, _)| *h == head).find_map(|(_, _, s)| {
        signature::parse(s).options.into_iter().find(|(n, _)| n == key).map(|(_, t)| t != signature::Takes::Nothing)
    })
}

/// The options a shape names (`(destroy OBJECTS [:no-regenerate])` → `no-regenerate`), as the
/// compiler reads them: for tools that complete or explain a form (the language server).
pub fn shape_options(shape: &str) -> Vec<String> {
    signature::parse(shape).options.into_iter().map(|(n, _)| n).collect()
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error {
    pub message: String,
    pub span: Span,
}

fn err<T>(at: &Sx, message: impl Into<String>) -> Result<T, Error> {
    Err(Error { message: message.into(), span: at.span() })
}

// ---------------------------------------------------------------------------------------------
// Prelude (arch: language.prelude)

#[derive(Clone, Debug)]
struct Macro {
    params: Vec<String>,
    body: Vec<Sx>,
}

/// Prelude definitions: `(defverb NAME (PARAM…) BODY…)` expands in statement position,
/// `(defselector NAME (PARAM…) EXPR)` in expression position.
#[derive(Clone, Debug, Default)]
pub struct Prelude {
    verbs: HashMap<String, Macro>,
    selectors: HashMap<String, Macro>,
    /// `(defkeyword NAME ((PARAM TYPE)…) ABILITY…)`: compiled by [`Prelude::keywords`].
    keyword_forms: Vec<KeywordForm>,
}

/// A `defkeyword`: name, typed parameters, ability forms.
type KeywordForm = (String, Vec<(String, Ty)>, Vec<Sx>);

// ---------------------------------------------------------------------------------------------
// Types and scope

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Int,
    Bool,
    Player,
    Players,
    Object,
    Objects,
    /// "Any target": an object or a player (115.4).
    Target,
    Targets,
    /// A mana cost (202.1).
    Mana,
    /// A predicate: a keyword's parameter only (`(p pred)`).
    Pred,
    /// A cost: a keyword's parameter only (`(c cost)`); a mana literal is one too.
    Cost,
    /// 701.38: the votes of a vote (`(as v (vote …))`), read by `votes` and `most-voted`.
    Votes,
}

impl Ty {
    /// Its name, as the prelude hash writes it.
    fn name(self) -> &'static str {
        match self {
            Ty::Int => "Int",
            Ty::Bool => "Bool",
            Ty::Player => "Player",
            Ty::Players => "Players",
            Ty::Object => "Object",
            Ty::Objects => "Objects",
            Ty::Target => "Target",
            Ty::Targets => "Targets",
            Ty::Mana => "Mana",
            Ty::Pred => "Pred",
            Ty::Cost => "Cost",
            Ty::Votes => "Votes",
        }
    }
}

/// A keyword's argument of the type its parameter wants: a predicate is compiled as one
/// (`Expr::PredLit`), anything else as an expression of that type.
fn keyword_arg(a: &Sx, want: Ty, cx: &mut Cx) -> Result<Expr, Error> {
    if want == Ty::Pred {
        let q = pred(a, cx)?;
        // The predicate is read later, as the keyword's: numbers it reads here (a chosen color) are
        // fixed as the keyword is given, and `it`, the object given it, is then `this`. Anything else
        // named here would be another object or player there.
        let lost = |e: &Expr| match e {
            Expr::This | Expr::You => cx.it.is_some(),
            Expr::Var(v) => cx.names.iter().any(|(_, b, t)| b == v && !matches!(t, Ty::Int | Ty::Pred)),
            _ => false,
        };
        if tcg_ir::normal::pred_reads(&q, &lost) {
            return err(
                a,
                "a keyword's predicate can't name this object, you or a bound object or player: they'd be read as the keyword's own (`it` is the object given the keyword)",
            );
        }
        return Ok(Expr::PredLit(Box::new(q)));
    }
    // A cost: (cost …), or a mana literal alone (`ward {2}`).
    if want == Ty::Cost {
        if a.atom().is_some_and(|s| s.starts_with('{')) {
            return Ok(Expr::CostLit(Box::new(Cost { mana: Some(mana(a)?), parts: Vec::new() })));
        }
        return Ok(Expr::CostLit(Box::new(cost(a, cx)?)));
    }
    let (e, got) = expr(a, cx)?;
    expect(a, got, &[want], "the keyword's parameter type")?;
    Ok(e)
}

struct Cx<'p> {
    prelude: &'p Prelude,
    names: Vec<(String, Bind, Ty)>,
    kinds: Vec<BindKind>,
    fresh: u32,
    depth: u32,
    /// In an activated ability's cost (`one-of` is allowed).
    one_of: bool,
    /// In an alternative cost (118.9), whose parts are all paid from the caster's point of view: `given` may
    /// stand beside other parts.
    alt_cost: bool,
    /// 701.38: each vote's binding, its options in words (none: a vote for objects or players), and what a
    /// vote is for (`Ty::Int`, an option's number; `Ty::Object`; `Ty::Player`).
    votes: Vec<(Bind, Option<Vec<String>>, Ty)>,
    /// How deep inside other statements (`may`, `if`, `for-each`, …) compilation is.
    nest: u32,
    /// Inside `as-enters`: `enter-tapped` is allowed.
    as_enters: bool,
    /// Inside `affect`: the type `it` has.
    it: Option<Ty>,
    /// What the last `affect` compiled affects (`Ty::Object` or `Ty::Player`).
    affected: Option<Ty>,
    /// Inside the body of a `for-each` bound by `as` (or nested in one): `yield` has a set to add to.
    yields: bool,
    /// The statement `as` is compiling is a `for-each`: its body may yield.
    yield_into: bool,
    /// Inside a `together`: its verbs make one event, and nothing binds their results one by one.
    together: bool,
    /// Compiling a `target` slot's set: `players-or` may be read there.
    target_set: bool,
    /// The card's hidden abilities by name, for `grant-own`.
    hidden: HashMap<String, u16>,
    /// Multi-target slots with a division: (targets binding, shares binding).
    shares: Vec<(Bind, Bind)>,
    /// 700.2: a `choose-one` in the body: (number of modes, the mode's binding).
    modes: Option<(u32, Bind)>,
    /// 700.2d: the modes are "one or more" (a bitmask).
    modes_any: bool,
    /// `(choose-one :one-or-more-if COND …)`: the condition for more than one mode.
    modes_any_if: Option<Expr>,
    /// `(choose-one :all-if COND …)`: the condition for all the modes.
    modes_all_if: Option<Expr>,
    modes_count: Option<u8>,
    /// `(choose-one :up-to N …)` (700.2, 700.2b).
    modes_up_to: Option<u8>,
    /// `(choose-one :entwine …)` (702.42a).
    entwine: bool,
    /// The header's `mode_of`, `pawprints`, `pawprint_total`, `mode_costs` and `unchosen` (700.2d, 700.2h-i).
    mode_more: tcg_ir::Header,
    /// 700.2, 601.2c: target slots of particular modes, added to the header.
    mode_targets: Vec<Target>,
    /// Whether each binding (by `Bind`) has been read by name.
    reads: Vec<std::cell::Cell<bool>>,
    /// The names the source wrote where a form binds one, for `unread`.
    written: Vec<(Bind, Span, String)>,
    /// Bindings whose objects are in an order already chosen (`choose … :in-order`, `choose-random`):
    /// a `move` of them onto a library keeps it (401.4).
    ordered: Vec<Bind>,
}

/// Where a form binds a name: whether `_` may stand for it. `Allowed` where the form can't be written
/// without a name (a pattern's object, a cost's, `for-each`'s); `Refused` where the name is optional
/// (leave it out) or where a name nobody reads makes the form do nothing (`let`, `choose`, `target`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Blank {
    Allowed,
    Refused,
}

/// 122.1: a counter kind with rules of its own that the kernel doesn't implement is rejected:
/// put on a permanent, it would compile and do nothing. The kernel implements +1/+1 and -1/-1
/// (122.1a), shield (122.1c), stun (122.1d), loyalty (122.1e), poison (122.1f) and finality (122.1h); other kinds have no rules (charge, lore, …).
pub(super) fn counter_kind_supported(kind: &Sx) -> Result<(), Error> {
    let Some(k) = kind.atom() else { return Ok(()) };
    let n: String = k.chars().filter(|c| c.is_alphanumeric() || *c == '+' || *c == '-' || *c == '/').collect();
    // 122.1b: keyword counters (and their variants).
    const KEYWORD: [&str; 15] = [
        "flying",
        "first-strike",
        "double-strike",
        "deathtouch",
        "decayed",
        "exalted",
        "haste",
        "hexproof",
        "indestructible",
        "lifelink",
        "menace",
        "reach",
        "shadow",
        "trample",
        "vigilance",
    ];
    // 122.1b: keyword counters give their keyword (the kernel, layer 6).
    let rule = if KEYWORD.iter().any(|w| n == *w || n.replace('-', "") == w.replace('-', "")) {
        None
    } else {
        match n.as_str() {
            "defense" => Some("122.1g"),
            "hone" => Some("122.1j"),
            // 122.1a: every +X/+Y and -X/-Y kind is applied (the kernel's `pt_counter`); one that only
            // looks like it (`+1/1`, `+X/+0`) would silently change nothing, so it's refused.
            p if p.contains('/') && p.starts_with(['+', '-']) => {
                let signed =
                    |s: &str| s.len() > 1 && s.starts_with(['+', '-']) && s[1..].bytes().all(|b| b.is_ascii_digit());
                match p.split_once('/') {
                    Some((x, y)) if signed(x) && signed(y) => None,
                    _ => Some("122.1a: a +X/+Y counter needs a sign and a number on each side"),
                }
            }
            _ => None,
        }
    };
    match rule {
        Some(r) => Err(Error {
            message: format!("{k} counters have rules the engine doesn't implement yet (CR {r})"),
            span: kind.span(),
        }),
        None => Ok(()),
    }
}

/// Prelude keywords whose arguments a kernel procedure reads from the keyword itself, not from the
/// keyword's abilities: their parameters needn't appear in the body (step 1c, `prelude::unmentioned`).
/// Kicker and multikicker costs: casting (`cast/casting.rs`, 702.33, 702.33c); morph, megamorph,
/// disguise and foretell costs: the alternative ways to cast (`cast/permissions.rs`, 702.37, 702.168,
/// 702.143); the deck limit of `deck-up-to` (`game.rs`, 100.2a).
pub(super) const KERNEL_READS_ARGS: [&str; 7] =
    ["kicker", "multikicker", "morph", "megamorph", "disguise", "foretell", "deck-up-to"];

/// Keywords a kernel procedure reads (arch: language.prelude.keywords).
const INTRINSIC: [&str; 10] = [
    "first-strike",
    "double-strike",
    "trample",
    "deathtouch",
    "lifelink",
    "haste",
    "infect",
    "wither",
    "vigilance",
    "flash",
];

impl<'p> Cx<'p> {
    fn new(prelude: &'p Prelude, hidden: HashMap<String, u16>) -> Self {
        Cx {
            prelude,
            names: Vec::new(),
            kinds: Vec::new(),
            fresh: 0,
            depth: 0,
            nest: 0,
            one_of: false,
            alt_cost: false,
            votes: Vec::new(),
            modes_any: false,
            as_enters: false,
            modes_any_if: None,
            modes_all_if: None,
            modes_count: None,
            modes_up_to: None,
            entwine: false,
            mode_more: tcg_ir::Header::default(),
            it: None,
            affected: None,
            yields: false,
            yield_into: false,
            together: false,
            target_set: false,
            hidden,
            shares: Vec::new(),
            modes: None,
            mode_targets: Vec::new(),
            reads: Vec::new(),
            written: Vec::new(),
            ordered: Vec::new(),
        }
    }
    /// A binding the compiler makes (a parameter, a mode, a share): not checked by `unread`.
    fn bind(&mut self, name: &str, ty: Ty, kind: BindKind) -> Bind {
        let b = Bind(self.kinds.len() as u16);
        self.kinds.push(kind);
        self.reads.push(std::cell::Cell::new(false));
        self.names.push((name.to_string(), b, ty));
        b
    }
    /// A name the source wrote where a form binds one. `_` binds nothing anyone can read, where `blank`
    /// allows it; any other name must be read before the end of its ability (`unread`).
    fn bind_name(&mut self, at: &Sx, ty: Ty, kind: BindKind, blank: Blank) -> Result<Bind, Error> {
        let n = atom(at, "name")?;
        if n == "_" {
            if blank == Blank::Refused {
                return err(
                    at,
                    "`_` can't stand for this name: leave an optional name out, and a form whose result nobody reads does nothing",
                );
            }
            let b = Bind(self.kinds.len() as u16);
            self.kinds.push(kind);
            self.reads.push(std::cell::Cell::new(true));
            return Ok(b);
        }
        let b = self.bind(n, ty, kind);
        self.written.push((b, at.span(), n.to_string()));
        Ok(b)
    }
    fn lookup(&self, name: &str) -> Option<(Bind, Ty)> {
        let found = self.names.iter().rev().find(|(n, ..)| n == name).map(|(_, b, t)| (*b, *t));
        if let Some((b, _)) = found {
            self.mark_read(b);
        }
        found
    }
    fn mark_read(&self, b: Bind) {
        if let Some(r) = self.reads.get(b.0 as usize) {
            r.set(true);
        }
    }
    fn was_read(&self, b: Bind) -> bool {
        self.reads.get(b.0 as usize).is_some_and(std::cell::Cell::get)
    }
    /// A name written and never read: the text it stands for does nothing, or the code reads something
    /// else in its place (MASTER_PLAN step 1b). Where a form needs a name nobody reads, it is `_`.
    fn unread(&self) -> Result<(), Error> {
        match self.written.iter().find(|(b, ..)| !self.was_read(*b)) {
            None => Ok(()),
            Some((_, span, n)) => {
                let message = match n.split_once('%') {
                    Some((n, _)) => format!(
                        "`{n}`, bound in a prelude definition, is never read: write `_` where its form needs a name, or leave it out"
                    ),
                    None => format!(
                        "`{n}` is bound and never read: write `_` where the form needs a name, or leave the name out"
                    ),
                };
                Err(Error { message, span: *span })
            }
        }
    }
    /// Run `f` in a nested scope: names bound inside aren't visible after it.
    fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T, Error>) -> Result<T, Error> {
        let mark = self.names.len();
        let r = f(self);
        self.names.truncate(mark);
        r
    }
    fn enter(&mut self, at: &Sx) -> Result<(), Error> {
        self.depth += 1;
        if self.depth > 64 { err(at, "expansion too deep") } else { Ok(()) }
    }
}

fn list<'a>(x: &'a Sx, what: &str) -> Result<&'a [Sx], Error> {
    x.list().ok_or_else(|| Error { message: format!("expected {what}"), span: x.span() })
}

fn atom<'a>(x: &'a Sx, what: &str) -> Result<&'a str, Error> {
    x.atom().ok_or_else(|| Error { message: format!("expected {what}"), span: x.span() })
}

/// `:key value` and `:flag` options of a form, recording which ones the form read: a statement
/// with an option it never reads is rejected (`finish`), since an unknown or misspelled option
/// would otherwise be silently ignored and the card would mean something else (P1).
struct Named<'a> {
    map: HashMap<&'a str, Option<&'a Sx>>,
    read: core::cell::RefCell<Vec<&'a str>>,
}

impl<'a> Named<'a> {
    fn get(&self, k: &str) -> Option<&Option<&'a Sx>> {
        self.mark(k);
        self.map.get(k)
    }
    fn contains_key(&self, k: &str) -> bool {
        self.mark(k);
        self.map.contains_key(k)
    }
    fn mark(&self, k: &str) {
        if let Some((key, _)) = self.map.get_key_value(k) {
            self.read.borrow_mut().push(key);
        }
    }
    /// For forms that parse their options by position themselves (and reject unknown ones).
    fn all_read(&self) {
        self.read.borrow_mut().extend(self.map.keys().copied());
    }
    /// Every option given was read by the form.
    fn finish(&self, at: &Sx) -> Result<(), Error> {
        let read = self.read.borrow();
        let mut unread: Vec<&str> = self.map.keys().filter(|k| !read.contains(k)).copied().collect();
        unread.sort();
        match unread.first() {
            None => Ok(()),
            Some(k) => err(at, format!("unknown option :{k} here")),
        }
    }
}

/// Split `items` into positional arguments and `:key value` / `:flag` arguments.
fn args<'a>(items: &'a [Sx], flags: &[&str]) -> (Vec<&'a Sx>, Named<'a>) {
    let mut pos = Vec::new();
    let mut named = HashMap::new();
    let mut i = 0;
    while i < items.len() {
        match items[i].atom() {
            Some(k) if k.starts_with(':') => {
                let key = &k[1..];
                if flags.contains(&key) {
                    named.insert(key, None);
                    i += 1;
                } else {
                    named.insert(key, items.get(i + 1));
                    i += 2;
                }
            }
            _ => {
                pos.push(&items[i]);
                i += 1;
            }
        }
    }
    (pos, Named { map: named, read: core::cell::RefCell::new(Vec::new()) })
}

// ---------------------------------------------------------------------------------------------
// Cards

thread_local! {
    /// Inline quoted abilities hoisted while a card compiles: (index of the first, the
    /// definitions), one entry per card being compiled (tokens and faces nest).
    static HOIST: std::cell::RefCell<Vec<(u16, Vec<Ability>)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// 715.2: `(chapter N… BODY…)` is a chapter ability for each numeral N (715.2c): "When one or
/// more lore counters are put onto this Saga, if their number was less than N and became at
/// least N, BODY" (715.2b), a triggered ability marked with its chapter number. 715.3a: a card
/// with chapter abilities and without read ahead (702.155) also has the intrinsic ability "This
/// Saga enters with a lore counter on it", a replacement effect (614.1c).
fn desugar_chapters(form: &Sx) -> Result<Option<Sx>, Error> {
    let Some(items) = form.list() else { return Ok(None) };
    if !items.iter().any(|f| f.head() == Some("chapter")) {
        return Ok(None);
    }
    let at = |s: &str, sp| Sx::Atom(s.to_string(), sp);
    let mut out = Vec::new();
    for f in items {
        if f.head() != Some("chapter") {
            out.push(f.clone());
            continue;
        }
        let fl = list(f, "(chapter N… BODY…)")?;
        let sp = f.span();
        let nums: Vec<&Sx> =
            fl[1..].iter().take_while(|x| x.atom().is_some_and(|a| a.parse::<u32>().is_ok())).collect();
        if nums.is_empty() || fl.len() == nums.len() + 1 {
            return err(f, "(chapter N… BODY…)");
        }
        for n in &nums {
            let mut t = vec![
                at("triggered", sp),
                Sx::List(
                    vec![
                        at("one-or-more", sp),
                        Sx::List(
                            vec![
                                at("counters-put", sp),
                                at("_", sp),
                                Sx::List(vec![at("is", sp), at("this", sp)], sp),
                                at(":kind", sp),
                                at("lore", sp),
                            ],
                            sp,
                        ),
                    ],
                    sp,
                ),
                at(":chapter", sp),
                (*n).clone(),
            ];
            t.extend(fl[1 + nums.len()..].iter().cloned());
            out.push(Sx::List(t, sp));
        }
    }
    let read_ahead = items.iter().any(|f| {
        f.head() == Some("keyword") && f.list().and_then(|l| l.get(1)).and_then(Sx::atom) == Some("read-ahead")
    });
    if !read_ahead {
        let sp = form.span();
        let src = "(static (replace (enters _ (is this)) (modify (with-counters lore 1))))";
        let mut x = crate::reader::read(src).map_err(|e| Error { message: e.message, span: sp })?;
        out.push(x.remove(0));
    }
    Ok(Some(Sx::List(out, form.span())))
}

/// 717.2a: `(class-level N (cost …) ABILITY…)` is "[Cost]: This Class's level becomes N. Activate only
/// if this Class is level N-1 and only as a sorcery" and "As long as this Class is level N or greater, it
/// has ABILITY…". The level is a designation (717.2b), 1 without one (717.2d). Becoming level N is the
/// action `class-level-N` of the Class, for "When this Class becomes level N":
/// `(triggered (performs c (is this) :action class-level-N) …)`.
fn desugar_levels(form: &Sx) -> Result<Option<Sx>, Error> {
    let Some(items) = form.list() else { return Ok(None) };
    if !items.iter().any(|f| f.head() == Some("class-level")) {
        return Ok(None);
    }
    let mut out = Vec::new();
    for f in items {
        if f.head() != Some("class-level") {
            out.push(f.clone());
            continue;
        }
        let sp = f.span();
        let read = |src: String| -> Result<Vec<Sx>, Error> {
            crate::reader::read(&src).map_err(|e| Error { message: e.message, span: sp })
        };
        let fl = list(f, "(class-level N (cost …) ABILITY…)")?;
        let n = fl.get(1).and_then(Sx::atom).and_then(|a| a.parse::<u32>().ok()).filter(|n| *n >= 2);
        let (Some(n), Some(cost)) = (n, fl.get(2).filter(|c| c.head() == Some("cost"))) else {
            return err(f, "(class-level N (cost …) ABILITY…), N at least 2");
        };
        if fl.len() < 4 {
            return err(f, "(class-level N (cost …) ABILITY…)");
        }
        let level = "(designation-value this level)";
        let at = if n == 2 { format!("(<= {level} 1)") } else { format!("(= {level} {})", n - 1) };
        let mut a = read(format!(
            "(activated COST :sorcery :if {at} (designate this level {n}) (keyword-action you class-level-{n} this))"
        ))?
        .remove(0);
        if let Sx::List(l, _) = &mut a {
            l[1] = cost.clone();
        }
        out.push(a);
        for (i, ability) in fl[3..].iter().enumerate() {
            let name = format!("class-level-{n}-{i}");
            let mut h = read(format!(
                "(hidden {name} ABILITY) (static :if (>= {level} {n}) (affect this (grant-own {name})))"
            ))?;
            if let Sx::List(l, _) = &mut h[0] {
                l[2] = ability.clone();
            }
            out.extend(h);
        }
    }
    Ok(Some(Sx::List(out, form.span())))
}

/// 702.165a: `(backup N ABILITY…)` is "When this creature enters, put N +1/+1 counters on target
/// creature. If that's another creature, it also gains the non-backup abilities of this creature
/// printed below this one until end of turn": ABILITY… are those abilities, which the card has too.
/// They're granted as the card's own (702.165c: printed ones only; 702.165d: whatever it has lost
/// since), each as a hidden copy.
fn desugar_backup(form: &Sx) -> Result<Option<Sx>, Error> {
    let Some(items) = form.list() else { return Ok(None) };
    if !items.iter().any(|f| f.head() == Some("backup")) {
        return Ok(None);
    }
    let mut out = Vec::new();
    for f in items {
        if f.head() != Some("backup") {
            out.push(f.clone());
            continue;
        }
        let sp = f.span();
        let read = |src: String| -> Result<Vec<Sx>, Error> {
            crate::reader::read(&src).map_err(|e| Error { message: e.message, span: sp })
        };
        let fl = list(f, "(backup N ABILITY…)")?;
        let Some(n) = fl.get(1).and_then(Sx::atom).and_then(|a| a.parse::<u32>().ok()).filter(|n| *n >= 1) else {
            return err(f, "(backup N ABILITY…), N at least 1");
        };
        if fl.len() < 3 {
            return err(f, "(backup N ABILITY…): the abilities printed below it");
        }
        let names: Vec<String> = (0..fl.len() - 2).map(|i| format!("backup-{i}")).collect();
        let grants: String = names.iter().map(|m| format!(" (grant-own {m})")).collect();
        out.extend(read(format!(
            "(triggered (enters _ (is this)) (target t (permanents creature)) (put-counters t +1/+1 {n}) \
             (if (holds t (not (is this))) (effect :end-of-turn (affect t{grants}))))"
        ))?);
        for (i, ability) in fl[2..].iter().enumerate() {
            out.push(ability.clone());
            let mut h = read(format!("(hidden {} ABILITY)", names[i]))?;
            if let Sx::List(l, _) = &mut h[0] {
                l[2] = ability.clone();
            }
            out.extend(h);
        }
    }
    Ok(Some(Sx::List(out, form.span())))
}

pub fn compile_card(form: &Sx, prelude: &Prelude) -> Result<CardDef, Error> {
    let leveled = desugar_levels(form)?;
    let form = leveled.as_ref().unwrap_or(form);
    let backed = desugar_backup(form)?;
    let form = backed.as_ref().unwrap_or(form);
    let sugared = desugar_chapters(form)?;
    let form = sugared.as_ref().unwrap_or(form);
    let items = list(form, "(card …)")?;
    // The card's own ability forms come first; hoisted definitions follow them.
    let own = items
        .iter()
        .skip(2)
        .filter(|f| {
            matches!(
                f.head(),
                Some(
                    "spell"
                        | "activated"
                        | "static"
                        | "keyword"
                        | "triggered"
                        | "enchant"
                        | "flashback"
                        | "loyalty-ability"
                        | "additional-cost"
                        | "hidden"
                        | "opening-hand"
                )
            )
        })
        .count() as u16;
    HOIST.with(|h| h.borrow_mut().push((own, Vec::new())));
    let r = compile_card_inner(form, prelude);
    let hoisted = HOIST.with(|h| h.borrow_mut().pop()).map(|x| x.1).unwrap_or_default();
    let mut card = r?;
    // Its cost's bindings would be numbered with the spell's own, over its targets (found by a
    // scenario: Sazacap's Brew's discard took its target player's place).
    if card.abilities.iter().any(|a| matches!(a, Ability::AdditionalCost(_)))
        && card.abilities.iter().any(|a| matches!(a, Ability::Spell(_)))
    {
        return err(form, "an instant or sorcery writes (additional-cost …) in its (spell …)");
    }
    if card.abilities.len() != own as usize {
        return err(form, "internal: ability count mismatch while hoisting");
    }
    // 719.5, 702.103b: the card's other characteristics as a prototyped or bestowed spell keep its
    // abilities in the same places (their enchant ability last).
    let hoisted: Vec<Ability> = hoisted.into_iter().map(|a| Ability::Hidden(Box::new(a))).collect();
    if let Some(p) = &mut card.prototype {
        p.abilities.extend(hoisted.iter().cloned());
    }
    if let Some((b, _)) = &mut card.bestow {
        let at = own as usize;
        b.abilities.splice(at..at, hoisted.iter().cloned());
    }
    card.abilities.extend(hoisted);
    // 709.4: a split card's own characteristics are its halves' combined: both names, the
    // combined mana cost, each card type and subtype, each non-spell ability (a spell is cast
    // only as one half, 709.3). Recorded bound (709.4a): the name is "A // B", one name.
    if !card.halves.is_empty() {
        if card.halves.len() != 2 {
            return err(form, "a split card has two halves");
        }
        let names: Vec<String> = card.halves.iter().map(|h| h.name.clone()).collect();
        card.name = names.join(" // ");
        let mut cost = ManaCost::default();
        for h in &card.halves {
            if let Some(m) = &h.mana_cost {
                cost.add(m);
            }
            card.types.extend(h.types.iter().copied());
            card.subtypes.extend(h.subtypes.iter().cloned());
            card.supertypes.extend(h.supertypes.iter().copied());
            card.abilities.extend(h.abilities.iter().filter(|a| !matches!(a, Ability::Spell(_))).cloned());
        }
        card.mana_cost = Some(cost);
        card.normalize();
    }
    // 702.114a Devoid: a characteristic-defining ability, "this object is colorless", that
    // functions everywhere. A CDA applies first in its layer (613.3), so it is the card's own
    // color: colorless instead of its mana cost's colors, other effects applying on top.
    // Recorded bound: an effect granting devoid later doesn't recolor the object.
    if card.colors.is_empty() && card.abilities.iter().any(|a| matches!(a, Ability::Keyword(k, _) if k == "devoid")) {
        card.colors = vec![modifications::COLORLESS];
    }
    x_is_set(&card, form)?;
    Ok(card)
}

/// Whether compiled IR mentions X, anywhere in it (the tokens it makes included): the expression
/// `Expr::X`, an {X} in a mana cost, or a cost whose number announces X (`ExileX`: "exile X cards",
/// 601.2b; `LoyaltyMinusX`: a −X loyalty cost). (A string may say "+X/+X": it isn't read.)
fn mentions_x<T: Visit + ?Sized>(t: &T) -> bool {
    struct Finds(bool);
    impl Visitor for Finds {
        fn card(&mut self, c: &CardDef) {
            visit_card(c, self);
        }
        fn expr(&mut self, e: &Expr) {
            self.0 |= matches!(e, Expr::X);
        }
        fn cost_part(&mut self, p: &CostPart) {
            self.0 |= matches!(p, CostPart::ExileX { .. } | CostPart::LoyaltyMinusX);
        }
        fn mana_cost(&mut self, m: &ManaCost) {
            self.0 |= m.x > 0;
        }
    }
    let mut finds = Finds(false);
    t.visit(&mut finds);
    finds.0
}

/// 107.3 (MASTER_PLAN step 1a): an X with nothing that sets it. The kernel reads such an X as 0, so the
/// card would compile and do nothing where its text says "X". X is set, for:
/// - a spell, by an {X} or X in its mana cost or its other costs (107.3a), the header's included; its text
///   for a named alternative cost (`spell :via NAME`), also by that cost's {X} (cleave {X}{R}{W});
/// - an alternative cost, by the {X} in its own mana (it is announced for that cost, 601.2b);
/// - an activated ability, by its own cost only (107.3k: a permanent's X is 0, 107.3m);
/// - a trigger on entering the battlefield, an enters replacement, and a trigger on being cast, by the
///   spell's X (107.3m; the kernel's `enters_trigger`), when the card has an X in a cost;
/// - a delayed trigger or an effect, by the spell or ability that created it (107.3n, 611.2d): they're
///   inside its program, so it is that program that must have X;
/// - a gained ability (hidden or granted), by itself only (107.3j).
///
/// Anything else that reads X is refused. A keyword's arguments are left to the keyword (its X, as
/// suspend's or kicker's, is a cost the kernel announces).
fn x_is_set(card: &CardDef, form: &Sx) -> Result<(), Error> {
    let card_x = card.mana_cost.as_ref().is_some_and(|m| m.x > 0)
        || card.abilities.iter().any(|a| match a {
            Ability::AdditionalCost(c) => mentions_x(c),
            Ability::Keyword(_, args) => mentions_x(args),
            _ => false,
        });
    // Its own entering (107.3m: "its" enters trigger), or its own casting, triggering from the stack
    // (the ability's source is then the spell, whose X it reads).
    let enters_or_cast = |p: &EventPattern, o: &TriggerOpts| {
        let itself = matches!(&p.object_pred, Some(Pred::Is(e)) if **e == Expr::This);
        itself
            && ((p.kind == EventKind::Move && p.to == Some(ZoneName::Battlefield))
                || (p.kind == EventKind::Cast && o.zone == Some(ZoneName::Stack)))
    };
    // The names of the card's own alternative costs with X (cleave {X}{R}{W}): its text for that cost
    // (`spell :via NAME`) reads the X announced for it (107.3a, 601.2b).
    let alt_x: Vec<&str> = card
        .abilities
        .iter()
        .filter_map(|a| match a {
            Ability::Static { rules, .. } => Some(rules),
            _ => None,
        })
        .flatten()
        .filter_map(|r| match r {
            Rule::Affect { mods, .. } => Some(mods),
            _ => None,
        })
        .flatten()
        .filter_map(|m| match m {
            Mod::AltCostNamed { cost, label, .. } if mentions_x(cost) => Some(label.as_str()),
            _ => None,
        })
        .collect();
    // An enters replacement (107.3m), or the card's own costs to cast it (an alternative or optional
    // cost: 107.3a, it is paid as the spell is cast).
    // (An alternative cost whose own mana has {X} sets that X itself, whatever the card's mana cost.)
    let enters_replacement = |r: &Rule| match r {
        Rule::Replace { pattern, .. } => {
            card_x && pattern.kind == EventKind::Move && pattern.to == Some(ZoneName::Battlefield)
        }
        Rule::Affect { mods, .. } => mods.iter().filter(|m| mentions_x(*m)).all(|m| match m {
            Mod::AltCost { cost, .. } | Mod::AltCostNamed { cost, .. } => {
                card_x || cost.mana.as_ref().is_some_and(|m| m.x > 0)
            }
            Mod::OptionalCost { .. } => card_x,
            _ => false,
        }),
        _ => false,
    };
    fn unset(
        a: &Ability,
        card_x: bool,
        alt_x: &[&str],
        enters_or_cast: &dyn Fn(&EventPattern, &TriggerOpts) -> bool,
        enters_replacement: &dyn Fn(&Rule) -> bool,
    ) -> Option<&'static str> {
        match a {
            Ability::Spell(p) => (mentions_x(p)
                && !card_x
                && !mentions_x(&p.header.additional_cost)
                && !p.header.via.as_deref().is_some_and(|v| alt_x.contains(&v)))
            .then_some("a spell with no X in its costs"),
            Ability::Activated { cost, program, .. } => (mentions_x(program) && !mentions_x(cost))
                .then_some("an activated ability with no X in its cost (107.3k)"),
            Ability::Triggered { pattern, program, opts } => (mentions_x(program) || mentions_x(pattern))
                .then_some(())
                .filter(|()| !(card_x && enters_or_cast(pattern, opts)))
                .map(|()| "a triggered ability other than the enters or cast trigger of a card with X (107.3m)"),
            Ability::Static { rules, .. } => rules
                .iter()
                .any(|r| mentions_x(r) && !enters_replacement(r))
                .then_some("a static ability: a permanent's X is 0 (107.3m)"),
            Ability::OpeningHand(p) => mentions_x(p).then_some("an opening-hand action"),
            Ability::Enchant(p) => mentions_x(p).then_some("what an Aura can enchant"),
            Ability::EnchantPlayer(e) => mentions_x(e).then_some("which players an Aura can enchant"),
            // 107.3j: a gained ability's X is its own.
            Ability::Hidden(a) => unset(a, false, &[], enters_or_cast, enters_replacement),
            Ability::AdditionalCost(_) | Ability::Keyword(..) => None,
        }
    }
    match card.abilities.iter().find_map(|a| unset(a, card_x, &alt_x, &enters_or_cast, &enters_replacement)) {
        None => Ok(()),
        Some(why) => err(
            form,
            format!(
                "X is set by nothing in {why}: it would read 0. Bind the value the text defines (`let`), or put the X in a cost (107.3)"
            ),
        ),
    }
}

fn compile_card_inner(form: &Sx, prelude: &Prelude) -> Result<CardDef, Error> {
    let items = list(form, "(card …)")?;
    if form.head() != Some("card") {
        return err(form, "expected (card \"Name\" …)");
    }
    let name = match items.get(1) {
        Some(Sx::Str(s, _)) => s.clone(),
        _ => return err(form, "card name string"),
    };
    let mut card = CardDef {
        name,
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
    };
    // Hidden abilities by name: their index among the card's abilities (for `grant-own`).
    let mut bestow: Option<&Sx> = None;
    let mut prototype: Option<(tcg_ir::ManaCost, i32, i32)> = None;
    let mut hidden: HashMap<String, u16> = HashMap::new();
    let mut n = 0u16;
    for f in &items[2..] {
        match f.head() {
            Some(
                "spell" | "activated" | "static" | "keyword" | "triggered" | "enchant" | "flashback"
                | "loyalty-ability" | "additional-cost" | "opening-hand",
            ) => n += 1,
            Some("hidden") => {
                let name = f.list().and_then(|l| l.get(1)).and_then(Sx::atom).unwrap_or("");
                hidden.insert(name.to_string(), n);
                n += 1;
            }
            _ => {}
        }
    }
    // A field the card has once: a second one would be read in its place or not at all.
    for (field, rule) in [("additional-cost", "601.2f"), ("opening-hand", "103.6"), ("enchant", "702.5a")] {
        if let Some(f) = items[2..].iter().filter(|f| f.head() == Some(field)).nth(1) {
            return err(f, format!("a second `{field}` field: write it as one ({rule})"));
        }
    }
    for f in &items[2..] {
        let fl = list(f, "a card field or ability")?;
        let rest = &fl[1..];
        // (An ability is checked where it is compiled, by the abilities family's shape.)
        if !f.head().is_some_and(|h| signature::has("abilities", h)) {
            signature::check("card", f)?;
        }
        match f.head().unwrap_or("") {
            //: (oracle-id "UUID")
            //: The card's Oracle identifier, a UUID string: it says which card this file converts and has no
            //: rules meaning.
            "oracle-id" => match rest.first() {
                Some(Sx::Str(s, _)) => card.oracle_id = Some(s.clone()),
                _ => return err(f, "(oracle-id \"uuid\")"),
            },
            //: (cost MANA)
            //: The mana cost, written in mana symbols: `{2}{W}{W}`, `{X}{R}`, `{0}` (202.1, 107.4). A card
            //: without this field has no mana cost, which isn't `{0}` (202.1b). The same symbols are
            //: every cost's mana, `{S}` among them: one mana of any type from a snow source, which
            //: reductions of generic mana don't touch (107.4h).
            "cost" => card.mana_cost = Some(mana(rest.first().unwrap_or(f))?),
            //: (supertypes SUPERTYPE…)
            //: Its supertypes: basic, legendary, ongoing, snow, world (205.4a).
            "supertypes" => {
                for t in rest {
                    card.supertypes.push(
                        Supertype::parse(atom(t, "supertype")?)
                            .ok_or_else(|| Error { message: "unknown supertype".into(), span: t.span() })?,
                    );
                }
            }
            //: (types TYPE…)
            //: Its card types: artifact, battle, creature, enchantment, instant, kindred, land, planeswalker,
            //: sorcery (205.2a).
            "types" => {
                for t in rest {
                    card.types.push(
                        CardType::parse(atom(t, "card type")?)
                            .ok_or_else(|| Error { message: "unknown card type".into(), span: t.span() })?,
                    );
                }
            }
            //: (subtypes SUBTYPE…)
            //: Its subtypes, in lowercase (205.3a). Any name is accepted: it isn't checked against the rules'
            //: lists.
            "subtypes" => {
                for t in rest {
                    card.subtypes.push(atom(t, "subtype")?.to_string());
                }
            }
            //: (colors COLOR…)
            //: Stated colors: a card's color indicator (202.2e, 204.2) or the colors an effect gives its token
            //: (111.3). COLOR is white, blue, black, red, green (or W U B R G), or `colorless`. Without this
            //: field the color comes from the mana cost (202.2).
            "colors" => card.colors = colors(rest)?,
            //: (loyalty N)
            //: A planeswalker's printed loyalty (306.5a): it enters with that many loyalty counters (306.5b).
            "loyalty" => {
                card.loyalty = rest.first().and_then(Sx::atom).and_then(|a| a.parse().ok());
                if card.loyalty.is_none() {
                    return err(f, "(loyalty N)");
                }
            }
            //: (back-face "NAME" FIELD… ABILITY…)
            //: The back face of a double-faced card, written like a card (712.1): what the permanent has while
            //: transformed (712.2), or, with `(layout modal-dfc)`, a face that can be cast or played itself
            //: (712.8b).
            "back-face" => {
                let mut items = fl.to_vec();
                items[0] = Sx::Atom("card".into(), f.span());
                card.back = Some(Box::new(compile_card(&Sx::List(items, f.span()), prelude)?));
            }
            //: (layout modal-dfc)
            //: The card is a modal double-faced card (712.3): its player chooses which face to cast or play
            //: (712.8b). Without it a card with a `back-face` is a nonmodal one, cast front face up.
            //: `modal-dfc` is the only layout.
            "layout" => match rest.first().and_then(Sx::atom) {
                Some("modal-dfc") => card.modal = true,
                _ => return err(f, "(layout modal-dfc)"),
            },
            //: (half "NAME" FIELD… ABILITY…)
            //: One half of a split card, written like a card (709.1); a split card has exactly two. It is cast
            //: as one half (709.3); everywhere else it has both halves' characteristics combined, its name "A
            //: // B" (709.4).
            "half" => {
                let mut items = fl.to_vec();
                items[0] = Sx::Atom("card".into(), f.span());
                card.halves.push(compile_card(&Sx::List(items, f.span()), prelude)?);
            }
            //: (prototype MANA POWER TOUGHNESS)
            //: A prototype card's second mana cost, power and toughness (719.1): cast prototyped, the spell and
            //: the permanent have those instead (702.160a, 719.3b), its color that of this mana cost; the rest
            //: is the card's own (719.5). The field is the whole ability: no `(keyword prototype)` is written.
            "prototype" => {
                let n = |x: Option<&Sx>| x.and_then(Sx::atom).and_then(|a| a.parse::<i32>().ok());
                match (rest.first(), n(rest.get(1)), n(rest.get(2))) {
                    (Some(m), Some(p), Some(t)) => prototype = Some((mana(m)?, p, t)),
                    _ => return err(f, "(prototype MANA POWER TOUGHNESS)"),
                }
            }
            //: (bestow (cost …))
            //: The bestow cost (702.103a): an alternative cost; cast for it, the spell and the permanent it
            //: becomes are an Aura with enchant creature and not a creature, until bestowed ends (702.103b,
            //: 702.103e-f). The field is the whole ability: no `(keyword bestow)` is written. A cost with X
            //: announces X.
            "bestow" => {
                let c = rest.first().ok_or_else(|| Error { message: "(bestow (cost …))".into(), span: f.span() })?;
                bestow = Some(c);
            }
            //: (prepare-spell "NAME" FIELD… ABILITY…)
            //: A preparation card's prepare spell, written like a card: the characteristics of the copies that
            //: may be cast (723.2, 723.3); the card itself is never cast with them.
            "prepare-spell" => {
                let mut items = fl.to_vec();
                items[0] = Sx::Atom("card".into(), f.span());
                card.prepare = Some(Box::new(compile_card(&Sx::List(items, f.span()), prelude)?));
            }
            //: (adventure "NAME" FIELD… ABILITY…)
            //: An adventurer card's Adventure, written like a card: the characteristics it has as a spell cast
            //: as an Adventure (716.2, 716.3).
            "adventure" => {
                let mut items = fl.to_vec();
                items[0] = Sx::Atom("card".into(), f.span());
                card.adventure = Some(Box::new(compile_card(&Sx::List(items, f.span()), prelude)?));
            }
            //: (pt POWER TOUGHNESS)
            //: Printed power and toughness, two integers (208.1). A `*` (208.2) is written as a static ability
            //: with `cda-pt`.
            "pt" => {
                let n = |x: Option<&Sx>| x.and_then(Sx::atom).and_then(|a| a.parse::<i32>().ok());
                match (n(rest.first()), n(rest.get(1))) {
                    (Some(p), Some(t)) => (card.power, card.toughness) = (Some(p), Some(t)),
                    _ => return err(f, "(pt POWER TOUGHNESS)"),
                }
            }
            //: (spell [:via NAME] HEADER… STMT…)
            //: What an instant or sorcery does as it resolves: its statements, followed in order (113.3a,
            //: 608.2c). HEADER is what is settled while casting: `(target NAME SET …)` slots (601.2c),
            //: `(additional-cost (cost …))` (118.8), `(x-color COLOR)` ("spend only COLOR mana on X") and
            //: `(extra-generic Q)`.
            //:
            //: `(spell :via NAME …)`, beside the card's own: its text instead when it was cast for the alternative
            //: cost named NAME (overload: "each" for "target", so no targets, 702.96a-b); the card must have that
            //: cost (an `alternative-cost … :as NAME`, its own or its keyword's: refused at load otherwise).
            "spell" => {
                let (via, rest) = match rest {
                    [k, n, rest @ ..] if k.atom() == Some(":via") => {
                        (Some(atom(n, "a cost's name")?.to_string()), rest)
                    }
                    _ => (None, rest),
                };
                let mut p = program(rest, None, prelude)?;
                p.header.via = via;
                card.abilities.push(Ability::Spell(p));
            }
            //: (opening-hand STMT…)
            //: An action the card allows from the opening hand (103.6): once the mulligans are done its owner
            //: is asked, and on yes the statements run: beginning the game with it on the battlefield (103.6a),
            //: or what revealing it does (103.6b), usually a `delayed` trigger. One per card.
            "opening-hand" => card.abilities.push(Ability::OpeningHand(program(rest, None, prelude)?)),
            //: (activated (cost …) [:sorcery] [:your-turn] [:once-each-turn] [:zone ZONE] [:if COND] [:special]
            //:   [:castable] [:power-up] [:exhaust] HEADER… STMT…)
            //: An activated ability, "[Cost]: [Effect]" (602.1); described under Abilities.
            //: (static [:zone ZONE|any] [:if COND] [:ignore (cost …)] RULE…)
            //: A static ability and the rules it makes (604.1); described under Abilities.
            //: (keyword KEYWORD ARG…)
            //: A keyword ability with its arguments (702.1); described under Abilities.
            //: (triggered PATTERN [:once-each-turn] [:do-once-each-turn] [:nth N] [:if COND] [:zone ZONE] [:chapter N] HEADER… STMT…)
            //: A triggered ability, "when/whenever/at …" (603.1); described under Abilities.
            //: (enchant PRED | player [PLAYERS])
            //: What an Aura can enchant (702.5a), or `(enchant player [PLAYERS])` (702.5d); described under
            //: Abilities.
            //: (loyalty-ability N HEADER… STMT…)
            //: A planeswalker's loyalty ability (606.2); described under Abilities.
            "activated" | "static" | "keyword" | "triggered" | "enchant" | "loyalty-ability" => {
                card.abilities.push(ability_with(f, prelude, &hidden)?.expect("an ability form"));
            }
            //: (flashback (cost MANA))
            //: Flashback with that mana cost, the same as `(keyword flashback MANA)` (702.34a). A flashback
            //: cost with parts other than mana isn't supported yet.
            //: (additional-cost (cost …))
            //: "As an additional cost to cast this spell, …" on a permanent card (118.8), paid with its other
            //: costs (601.2f). An instant or sorcery writes it in the header of its `spell`. One per card; it can't
            //: tap, exert or remove counters from this permanent, which is a spell then (107.5).
            "flashback" | "additional-cost" => {
                let mut cx = Cx::new(prelude, HashMap::new());
                let c = rest.first().ok_or_else(|| Error { message: "(… (cost …))".into(), span: f.span() })?;
                cx.one_of = f.head() == Some("additional-cost");
                let c = cost(c, &mut cx)?;
                cx.one_of = false;
                cx.unread()?;
                card.abilities.push(if f.head() == Some("flashback") {
                    // (flashback (cost M)) is the prelude keyword with its mana cost (702.34a).
                    if !c.parts.is_empty() {
                        return err(f, "a flashback cost other than mana (later)");
                    }
                    Ability::Keyword("flashback".into(), vec![Expr::Mana(c.mana.unwrap_or_default())])
                } else {
                    // 107.5: paid while casting, when this is a spell: not a permanent's tap or counters.
                    if c.parts.iter().any(|p| matches!(p, CostPart::Tap | CostPart::Exert | CostPart::RemoveCounters { .. })) {
                        return err(f, "a spell's cost can't tap, exert or remove counters from this permanent: it is a spell (107.5, 601.2f)");
                    }
                    Ability::AdditionalCost(c)
                });
            }
            //: (hidden ABILITY-NAME ABILITY)
            //: An ability the card doesn't have until one of its own effects gives it with `(grant-own ABILITY-NAME)`,
            //: such as a copy effect's exception (707.9b) or "it gains …". ABILITY is an activated, static,
            //: triggered, keyword or loyalty-ability form (an `enchant` is the card's own, never granted: 702.5a).
            "hidden" => {
                let a = rest.get(1).ok_or_else(|| Error { message: "(hidden NAME ABILITY)".into(), span: f.span() })?;
                let ab = ability_with(a, prelude, &hidden)?
                    .ok_or_else(|| Error { message: "an ability".into(), span: a.span() })?;
                // 702.5a, 303.4a: what an Aura can enchant is read from the card's own `enchant`.
                if matches!(ab, Ability::Enchant(_) | Ability::EnchantPlayer(_)) {
                    return err(a, "a hidden `enchant` is never read: an Aura's enchant ability is its own (702.5a)");
                }
                card.abilities.push(Ability::Hidden(Box::new(ab)));
            }
            other => {
                return err(
                    f,
                    format!("unknown card field or ability `{other}` (K2 has spell and activated abilities)"),
                );
            }
        }
    }
    // 702.103b: bestowed, it is an Aura enchantment with enchant creature (last, so the other
    // abilities keep their places) and no creature.
    if let Some(c) = bestow {
        let cost = costs::constant_cost(c, prelude)?;
        let mut aura = card.clone();
        aura.types.retain(|t| *t != CardType::Creature);
        aura.subtypes.retain(|s| !tcg_ir::CREATURE_TYPES.contains(&s.as_str()));
        aura.subtypes.push("aura".into());
        (aura.power, aura.toughness) = (None, None);
        aura.abilities.push(tcg_ir::Ability::Enchant(tcg_ir::Pred::Type(CardType::Creature)));
        card.bestow = Some((Box::new(aura), cost));
    }
    // 719.3b, 719.5: the prototype is the card with the other mana cost, power and toughness; no
    // color indicator, so its color is that mana cost's (105.2).
    if let Some((m, p, t)) = prototype {
        let mut proto = card.clone();
        proto.mana_cost = Some(m);
        (proto.power, proto.toughness) = (Some(p), Some(t));
        proto.colors = Vec::new();
        card.prototype = Some(Box::new(proto));
    }
    card.normalize();
    Ok(card)
}

// ---------------------------------------------------------------------------------------------
// Statements

// ---------------------------------------------------------------------------------------------
// Expressions
