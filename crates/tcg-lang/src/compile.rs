//! Forms → IR v2 (ir-v2 §4–§10, K2 subset), with prelude expansion and static checks (§13):
//! types, binding scope, totality (no recursive prelude definitions).

use std::collections::{HashMap, HashSet};

use tcg_ir::*;

use crate::reader::{Span, Sx};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Error {
    pub message: String,
    pub span: Span,
}

fn err<T>(at: &Sx, message: impl Into<String>) -> Result<T, Error> {
    Err(Error { message: message.into(), span: at.span() })
}

// ---------------------------------------------------------------------------------------------
// Prelude (ir-v2 §1, §12)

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

impl Prelude {
    pub fn parse(forms: &[Sx]) -> Result<Prelude, Error> {
        let mut p = Prelude::default();
        for f in forms {
            let items = f.list().ok_or_else(|| Error { message: "expected a definition".into(), span: f.span() })?;
            let kind = f.head().unwrap_or("");
            if kind == "defkeyword" && items.len() >= 3 {
                let name =
                    items[1].atom().ok_or_else(|| Error { message: "keyword name".into(), span: items[1].span() })?;
                // Parameters: ((NAME TYPE)…), the keyword's arguments (its first bindings).
                let mut params = Vec::new();
                for pdef in items[2].list().unwrap_or(&[]) {
                    let pl = pdef.list().filter(|l| l.len() == 2);
                    let (pn, pt) = match pl {
                        Some([n, t]) => (n.atom(), t.atom()),
                        _ => (None, None),
                    };
                    let ty = match pt {
                        Some("mana") => Ty::Mana,
                        Some("int") => Ty::Int,
                        Some("object") => Ty::Object,
                        Some("objects") => Ty::Objects,
                        Some("player") => Ty::Player,
                        _ => return err(pdef, "(PARAM TYPE), TYPE: mana int object objects player"),
                    };
                    params.push((pn.unwrap_or("").to_string(), ty));
                }
                p.keyword_forms.push((name.to_string(), params, items[3..].to_vec()));
                continue;
            }
            if !matches!(kind, "defverb" | "defselector") || items.len() < 4 {
                return err(f, "expected (defverb NAME (PARAMS) BODY…) or (defselector NAME (PARAMS) EXPR)");
            }
            let name =
                items[1].atom().ok_or_else(|| Error { message: "definition name".into(), span: items[1].span() })?;
            let params = items[2]
                .list()
                .ok_or_else(|| Error { message: "parameter list".into(), span: items[2].span() })?
                .iter()
                .map(|x| {
                    x.atom().map(String::from).ok_or_else(|| Error { message: "parameter".into(), span: x.span() })
                })
                .collect::<Result<Vec<_>, _>>()?;
            let m = Macro { params, body: items[3..].to_vec() };
            let table = if kind == "defverb" { &mut p.verbs } else { &mut p.selectors };
            if table.insert(name.to_string(), m).is_some() {
                return err(&items[1], format!("{name} defined twice"));
            }
        }
        p.check_acyclic()?;
        Ok(p)
    }

    /// Compile every `defkeyword` to its abilities (v0.5 §5.9: expanded when the projection
    /// instantiates an object's abilities, never in the card itself). Sorted by name.
    pub fn keywords(&self) -> Result<Vec<(String, Vec<Ability>)>, Error> {
        let mut out = Vec::new();
        for (name, params, body) in &self.keyword_forms {
            let mut abilities = Vec::new();
            for f in body {
                abilities.push(
                    ability_params(f, self, &HashMap::new(), params)?
                        .ok_or_else(|| Error { message: "keyword body: abilities only".into(), span: f.span() })?,
                );
            }
            out.push((name.clone(), abilities));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    pub fn is_keyword(&self, name: &str) -> bool {
        self.keyword_forms.iter().any(|(n, ..)| n == name) || INTRINSIC.contains(&name)
    }

    /// A keyword's parameter types (none for an intrinsic one).
    fn keyword_params(&self, name: &str) -> Vec<Ty> {
        self.keyword_forms
            .iter()
            .find(|(n, ..)| n == name)
            .map_or(Vec::new(), |(_, p, _)| p.iter().map(|x| x.1).collect())
    }

    /// R5: the prelude's call graph is acyclic.
    fn check_acyclic(&self) -> Result<(), Error> {
        /// Names a body may call: verbs only as list heads, selectors anywhere.
        fn uses(x: &Sx, heads: &mut HashSet<String>, atoms: &mut HashSet<String>) {
            match x {
                Sx::Atom(a, _) => {
                    atoms.insert(a.clone());
                }
                Sx::List(items, _) => {
                    if let Some(h) = items.first().and_then(Sx::atom) {
                        heads.insert(h.to_string());
                    }
                    items.iter().for_each(|i| uses(i, heads, atoms));
                }
                Sx::Str(..) => {}
            }
        }
        let all: HashMap<&String, &Macro> = self.verbs.iter().chain(self.selectors.iter()).collect();
        let verbs: HashSet<&String> = self.verbs.keys().collect();
        let mut done: HashSet<&String> = HashSet::new();
        fn visit<'a>(
            n: &'a String,
            all: &HashMap<&'a String, &'a Macro>,
            verbs: &HashSet<&'a String>,
            path: &mut Vec<&'a String>,
            done: &mut HashSet<&'a String>,
        ) -> Result<(), Error> {
            if done.contains(n) {
                return Ok(());
            }
            if path.contains(&n) {
                return Err(Error {
                    message: format!("prelude definitions are recursive through {n} (R5)"),
                    span: Span::default(),
                });
            }
            path.push(n);
            let (mut heads, mut atoms) = (HashSet::new(), HashSet::new());
            all[n].body.iter().for_each(|b| uses(b, &mut heads, &mut atoms));
            for other in all.keys() {
                let called = if verbs.contains(*other) { heads.contains(*other) } else { atoms.contains(*other) };
                if called {
                    visit(other, all, verbs, path, done)?;
                }
            }
            path.pop();
            done.insert(n);
            Ok(())
        }
        for n in all.keys() {
            visit(n, &all, &verbs, &mut Vec::new(), &mut done)?;
        }
        Ok(())
    }
}

/// Forms whose second element is a name they bind (object event patterns included, ir-v2 §9).
const BINDERS: [&str; 24] = [
    "dies",
    "untaps",
    "becomes-target",
    "becomes-tapped",
    "gains-control",
    "attacks",
    "blocks",
    "blocked-by",
    "sacrificed",
    "unattached",
    "loses-control",
    "becomes-blocked",
    "casts",
    "as",
    "let",
    "choose",
    "for-each",
    "search",
    "sacrifice-cost",
    "target",
    "moves",
    "enters",
    "discarded",
    "destroyed",
];

fn expand(m: &Macro, args: &[Sx], at: &Sx, fresh: &mut u32) -> Result<Vec<Sx>, Error> {
    // A last parameter `&rest` takes the remaining arguments and is spliced where it appears.
    let variadic = m.params.last().is_some_and(|p| p.starts_with('&'));
    let fixed = m.params.len() - usize::from(variadic);
    if args.len() < fixed || (!variadic && args.len() != fixed) {
        return err(
            at,
            format!("expected {}{} arguments, found {}", fixed, if variadic { "+" } else { "" }, args.len()),
        );
    }
    // Rename names the template binds, so they can't capture the caller's names.
    let mut renames: HashMap<String, String> = HashMap::new();
    fn binders(x: &Sx, params: &[String], out: &mut HashMap<String, String>, fresh: &mut u32) {
        if let Sx::List(items, _) = x {
            if let (Some(h), Some(Sx::Atom(n, _))) = (items.first().and_then(Sx::atom), items.get(1))
                && BINDERS.contains(&h)
                && !params.contains(n)
                && !out.contains_key(n)
            {
                *fresh += 1;
                out.insert(n.clone(), format!("{n}%{fresh}"));
            }
            items.iter().for_each(|i| binders(i, params, out, fresh));
        }
    }
    m.body.iter().for_each(|b| binders(b, &m.params, &mut renames, fresh));
    fn subst(x: &Sx, m: &Macro, args: &[Sx], fixed: usize, renames: &HashMap<String, String>) -> Vec<Sx> {
        match x {
            Sx::Atom(a, s) => {
                if a.starts_with('&') && m.params.last() == Some(a) {
                    args[fixed..].to_vec()
                } else if let Some(i) = m.params.iter().position(|p| p == a) {
                    vec![args[i].clone()]
                } else if let Some(r) = renames.get(a) {
                    vec![Sx::Atom(r.clone(), *s)]
                } else {
                    vec![x.clone()]
                }
            }
            Sx::List(items, s) => {
                vec![Sx::List(items.iter().flat_map(|i| subst(i, m, args, fixed, renames)).collect(), *s)]
            }
            Sx::Str(..) => vec![x.clone()],
        }
    }
    Ok(m.body.iter().flat_map(|b| subst(b, m, args, fixed, &renames)).collect())
}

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
}

struct Cx<'p> {
    prelude: &'p Prelude,
    names: Vec<(String, Bind, Ty)>,
    kinds: Vec<BindKind>,
    fresh: u32,
    depth: u32,
    /// How deep inside other statements (`may`, `if`, `for-each`, …) compilation is.
    nest: u32,
    /// Inside `affect`: the type `it` has.
    it: Option<Ty>,
    /// The card's hidden abilities by name, for `grant-own`.
    hidden: HashMap<String, u16>,
    /// Multi-target slots with a division: (targets binding, shares binding).
    shares: Vec<(Bind, Bind)>,
    /// 700.2: a `choose-one` in the body: (number of modes, the mode's binding).
    modes: Option<(u32, Bind)>,
    /// 700.2d: the modes are "one or more" (a bitmask).
    modes_any: bool,
    /// 700.2, 601.2c: target slots of particular modes, added to the header.
    mode_targets: Vec<Target>,
}

/// Keywords a kernel procedure reads (ir-v2 §11; v0.5 §5.9, D1).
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

impl Cx<'_> {
    fn bind(&mut self, name: &str, ty: Ty, kind: BindKind) -> Bind {
        let b = Bind(self.kinds.len() as u16);
        self.kinds.push(kind);
        self.names.push((name.to_string(), b, ty));
        b
    }
    fn lookup(&self, name: &str) -> Option<(Bind, Ty)> {
        self.names.iter().rev().find(|(n, ..)| n == name).map(|(_, b, t)| (*b, *t))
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

pub fn compile_card(form: &Sx, prelude: &Prelude) -> Result<CardDef, Error> {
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
    if card.abilities.len() != own as usize {
        return err(form, "internal: ability count mismatch while hoisting");
    }
    card.abilities.extend(hoisted.into_iter().map(|a| Ability::Hidden(Box::new(a))));
    Ok(card)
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
    };
    // Hidden abilities by name: their index among the card's abilities (for `grant-own`).
    let mut hidden: HashMap<String, u16> = HashMap::new();
    let mut n = 0u16;
    for f in &items[2..] {
        match f.head() {
            Some(
                "spell" | "activated" | "static" | "keyword" | "triggered" | "enchant" | "flashback"
                | "loyalty-ability" | "additional-cost",
            ) => n += 1,
            Some("hidden") => {
                let name = f.list().and_then(|l| l.get(1)).and_then(Sx::atom).unwrap_or("");
                hidden.insert(name.to_string(), n);
                n += 1;
            }
            _ => {}
        }
    }
    for f in &items[2..] {
        let fl = list(f, "a card field or ability")?;
        let rest = &fl[1..];
        match f.head().unwrap_or("") {
            "oracle-id" => match rest.first() {
                Some(Sx::Str(s, _)) => card.oracle_id = Some(s.clone()),
                _ => return err(f, "(oracle-id \"uuid\")"),
            },
            "cost" => card.mana_cost = Some(mana(rest.first().unwrap_or(f))?),
            "supertypes" => {
                for t in rest {
                    card.supertypes.push(
                        Supertype::parse(atom(t, "supertype")?)
                            .ok_or_else(|| Error { message: "unknown supertype".into(), span: t.span() })?,
                    );
                }
            }
            "types" => {
                for t in rest {
                    card.types.push(
                        CardType::parse(atom(t, "card type")?)
                            .ok_or_else(|| Error { message: "unknown card type".into(), span: t.span() })?,
                    );
                }
            }
            "subtypes" => {
                for t in rest {
                    card.subtypes.push(atom(t, "subtype")?.to_string());
                }
            }
            // 202.2e, 111.4: stated colors (color indicator, tokens).
            "colors" => card.colors = colors(rest)?,
            // 306.5b: printed loyalty.
            "loyalty" => {
                card.loyalty = rest.first().and_then(Sx::atom).and_then(|a| a.parse().ok());
                if card.loyalty.is_none() {
                    return err(f, "(loyalty N)");
                }
            }
            // 712: (back-face "Name" FIELD… ABILITY…), compiled like a card.
            "back-face" => {
                let mut items = fl.to_vec();
                items[0] = Sx::Atom("card".into(), f.span());
                card.back = Some(Box::new(compile_card(&Sx::List(items, f.span()), prelude)?));
            }
            "pt" => {
                let n = |x: Option<&Sx>| x.and_then(Sx::atom).and_then(|a| a.parse::<i32>().ok());
                match (n(rest.first()), n(rest.get(1))) {
                    (Some(p), Some(t)) => (card.power, card.toughness) = (Some(p), Some(t)),
                    _ => return err(f, "(pt POWER TOUGHNESS)"),
                }
            }
            "spell" => card.abilities.push(Ability::Spell(program(rest, None, prelude)?)),
            // 103.6b: (opening-hand BODY…)
            "opening-hand" => card.abilities.push(Ability::OpeningHand(program(rest, None, prelude)?)),
            "activated" | "static" | "keyword" | "triggered" | "enchant" | "loyalty-ability" => {
                card.abilities.push(ability_with(f, prelude, &hidden)?.expect("an ability form"));
            }
            // 702.34a: (flashback (cost …)); 118.8: (additional-cost (cost …)) on a permanent card.
            "flashback" | "additional-cost" => {
                let mut cx = Cx {
                    prelude,
                    names: Vec::new(),
                    kinds: Vec::new(),
                    fresh: 0,
                    depth: 0,
                    nest: 0,
                    modes_any: false,
                    it: None,
                    hidden: HashMap::new(),
                    shares: Vec::new(),
                    modes: None,
                    mode_targets: Vec::new(),
                };
                let c = rest.first().ok_or_else(|| Error { message: "(… (cost …))".into(), span: f.span() })?;
                let c = cost(c, &mut cx)?;
                card.abilities.push(if f.head() == Some("flashback") {
                    // (flashback (cost M)) is the prelude keyword with its mana cost (702.34a).
                    if !c.parts.is_empty() {
                        return err(f, "a flashback cost other than mana (later)");
                    }
                    Ability::Keyword("flashback".into(), vec![Expr::Mana(c.mana.unwrap_or_default())])
                } else {
                    Ability::AdditionalCost(c)
                });
            }
            // (hidden NAME ABILITY): only a `grant-own` effect of the card gives it (707.9b).
            "hidden" => {
                let a = rest.get(1).ok_or_else(|| Error { message: "(hidden NAME ABILITY)".into(), span: f.span() })?;
                let ab = ability_with(a, prelude, &hidden)?
                    .ok_or_else(|| Error { message: "an ability".into(), span: a.span() })?;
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
    card.normalize();
    Ok(card)
}

fn ability_with(f: &Sx, prelude: &Prelude, hidden: &HashMap<String, u16>) -> Result<Option<Ability>, Error> {
    ability_params(f, prelude, hidden, &[])
}

/// An ability whose first bindings are parameters (a keyword's, or the values an inline
/// quoted ability captured).
fn ability_params(
    f: &Sx,
    prelude: &Prelude,
    hidden: &HashMap<String, u16>,
    params: &[(String, Ty)],
) -> Result<Option<Ability>, Error> {
    let fl = list(f, "an ability")?;
    let rest = &fl[1..];
    let mut cx = Cx {
        prelude,
        names: Vec::new(),
        kinds: Vec::new(),
        fresh: 0,
        depth: 0,
        nest: 0,
        modes_any: false,
        it: None,
        hidden: hidden.clone(),
        shares: Vec::new(),
        modes: None,
        mode_targets: Vec::new(),
    };
    for (n, t) in params {
        cx.bind(n, *t, BindKind::Result);
    }
    Ok(Some(match f.head().unwrap_or("") {
        "activated" => {
            let cost_form =
                rest.first().ok_or_else(|| Error { message: "(activated (cost …) …)".into(), span: f.span() })?;
            let cost = cost(cost_form, &mut cx)?;
            let mut opts = ActivationOpts::default();
            let mut i = 1;
            while let Some(a) = rest.get(i).and_then(Sx::atom) {
                match a {
                    ":sorcery" => opts.sorcery = true,
                    ":your-turn" => opts.your_turn = true,
                    ":once-each-turn" => opts.once_each_turn = true,
                    ":zone" => {
                        opts.zone = Some(zone(
                            rest.get(i + 1).ok_or_else(|| Error { message: ":zone ZONE".into(), span: f.span() })?,
                        )?);
                        i += 1;
                    }
                    // 602.5b: "Activate only if COND".
                    ":if" => {
                        let v = rest.get(i + 1).ok_or_else(|| Error { message: ":if COND".into(), span: f.span() })?;
                        let (e, t) = expr(v, &mut cx)?;
                        expect(v, t, &[Ty::Bool], "a condition")?;
                        opts.cond = Some(e);
                        i += 1;
                    }
                    _ => break,
                }
                i += 1;
            }
            let program = program_in(&rest[i..], &mut cx)?;
            Ability::Activated { cost, opts, program }
        }
        "static" => {
            let mut opts = StaticOpts::default();
            let mut i = 0;
            while let Some(k) = rest.get(i).and_then(Sx::atom) {
                let v = rest.get(i + 1).ok_or_else(|| Error { message: format!("{k} VALUE"), span: f.span() })?;
                match k {
                    // 113.6b: `:zone any`: it functions wherever the object is.
                    ":zone" if v.atom() == Some("any") => opts.anywhere = true,
                    ":zone" => opts.zone = Some(zone(v)?),
                    // 611.3: (static :if COND RULE…)
                    ":if" => {
                        let (e, t) = expr(v, &mut cx)?;
                        expect(v, t, &[Ty::Bool], "a condition")?;
                        opts.cond = Some(e);
                    }
                    // 116.2d: (static :ignore (cost …) RULE…)
                    ":ignore" => opts.ignore = Some(cost(v, &mut cx)?),
                    _ => return err(&rest[i], "expected :zone, :if or :ignore"),
                }
                i += 2;
            }
            let rules = rest[i..].iter().map(|r| rule(r, &mut cx)).collect::<Result<Vec<_>, _>>()?;
            Ability::Static { opts, rules }
        }
        // 606: (loyalty-ability ±N HEADER… BODY…): sorcery timing, once per turn per permanent.
        "loyalty-ability" => {
            let n: i32 = rest
                .first()
                .and_then(Sx::atom)
                .and_then(|a| a.trim_start_matches('+').replace('\u{2212}', "-").parse().ok())
                .ok_or_else(|| Error { message: "(loyalty-ability ±N …)".into(), span: f.span() })?;
            let program = program_in(&rest[1..], &mut cx)?;
            Ability::Activated {
                cost: Cost { mana: None, parts: vec![CostPart::Loyalty(n)] },
                opts: ActivationOpts { sorcery: true, loyalty: true, ..ActivationOpts::default() },
                program,
            }
        }
        // 702.5: (enchant PRED)
        // (enchant player [PLAYERS]): 702.5d, an Aura that enchants a player.
        "enchant" if rest.first().and_then(Sx::atom) == Some("player") => Ability::EnchantPlayer(match rest.get(1) {
            Some(ps) => {
                let (e, t) = expr(ps, &mut cx)?;
                expect(ps, t, &[Ty::Players], "players")?;
                e
            }
            None => Expr::Players,
        }),
        "enchant" => Ability::Enchant(pred(
            rest.first().ok_or_else(|| Error { message: "(enchant PRED)".into(), span: f.span() })?,
            &mut cx,
        )?),
        // 603: (triggered PATTERN [:once-each-turn] HEADER… BODY…); (one-or-more PATTERN) triggers
        // once per batch (v0.5 §5.6).
        "triggered" => {
            let pat =
                rest.first().ok_or_else(|| Error { message: "(triggered PATTERN …)".into(), span: f.span() })?;
            let mut opts = TriggerOpts::default();
            let inner = if pat.head() == Some("one-or-more") {
                opts.per_batch = true;
                list(pat, "(one-or-more PATTERN)")?
                    .get(1)
                    .ok_or_else(|| Error { message: "(one-or-more PATTERN)".into(), span: pat.span() })?
            } else {
                pat
            };
            let pattern = pattern(inner, &mut cx)?;
            let mut i = 1;
            while let Some(a) = rest.get(i).and_then(Sx::atom) {
                match a {
                    ":once-each-turn" => opts.once_each_turn = true,
                    // 603.4: an intervening "if".
                    ":if" => {
                        let c = rest.get(i + 1).ok_or_else(|| Error { message: ":if COND".into(), span: f.span() })?;
                        let (e, t) = expr(c, &mut cx)?;
                        expect(c, t, &[Ty::Bool], "a condition")?;
                        opts.cond = Some(e);
                        i += 1;
                    }
                    ":zone" => {
                        opts.zone = Some(zone(
                            rest.get(i + 1).ok_or_else(|| Error { message: ":zone ZONE".into(), span: f.span() })?,
                        )?);
                        i += 1;
                    }
                    _ => return err(&rest[i], "unknown trigger option"),
                }
                i += 1;
            }
            let program = program_in(&rest[i..], &mut cx)?;
            Ability::Triggered { pattern: Box::new(pattern), opts, program }
        }
        "keyword" => {
            let k = atom(
                rest.first().ok_or_else(|| Error { message: "(keyword NAME)".into(), span: f.span() })?,
                "keyword",
            )?;
            if !prelude.is_keyword(k) {
                return err(f, format!("unknown keyword `{k}`"));
            }
            let want = prelude.keyword_params(k);
            if want.len() != rest.len() - 1 {
                return err(f, format!("keyword `{k}` takes {} argument(s)", want.len()));
            }
            let mut args = Vec::new();
            for (a, t) in rest[1..].iter().zip(want) {
                let (e, got) = expr(a, &mut cx)?;
                expect(a, got, &[t], "the keyword's parameter type")?;
                args.push(e);
            }
            Ability::Keyword(k.to_string(), args)
        }
        _ => return Ok(None),
    }))
}

/// A rule template (ir-v2 §8).
fn rule(x: &Sx, cx: &mut Cx) -> Result<Rule, Error> {
    let l = list(x, "a rule")?;
    match x.head().unwrap_or("") {
        "affect" => {
            let set_sx = l.get(1).ok_or_else(|| Error { message: "(affect SET MOD…)".into(), span: x.span() })?;
            let (set, ty) = expr(set_sx, cx)?;
            let it = match ty {
                Ty::Object | Ty::Objects => Ty::Object,
                Ty::Player | Ty::Players => Ty::Player,
                _ => return err(set_sx, "affect takes objects or players"),
            };
            let saved = cx.it.replace(it);
            let mods = l[2..].iter().map(|m| modification(m, cx)).collect::<Result<Vec<_>, _>>();
            cx.it = saved;
            Ok(Rule::Affect { set, mods: mods? })
        }
        // 601.2f: (cost-increase PRED N), (cost-reduction PRED N): the generic part changes by N.
        "cost-increase" | "cost-reduction" => {
            let head = x.head().unwrap_or("");
            let p = pred(l.get(1).ok_or_else(|| Error { message: format!("({head} PRED N)"), span: x.span() })?, cx)?;
            // N: a number or an expression ("{1} less for each creature on the battlefield").
            let a = l.get(2).ok_or_else(|| Error { message: format!("({head} PRED N)"), span: x.span() })?;
            let (n, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Int], "a number")?;
            let generic = if head == "cost-reduction" { Expr::Sub(Box::new(Expr::Int(0)), Box::new(n)) } else { n };
            Ok(Rule::CostChange { spells: p, generic })
        }
        "forbid" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(forbid PATTERN)".into(), span: x.span() })?;
            cx.scoped(|cx| Ok(Rule::Forbid(pattern(pat, cx)?)))
        }
        // 614: (replace PATTERN [:if COND] [:may P] ACTION); 615: (prevent PATTERN [:amount Q]).
        "replace" | "prevent" => cx.scoped(|cx| {
            let pat = l.get(1).ok_or_else(|| Error { message: "(replace PATTERN …)".into(), span: x.span() })?;
            let pattern = pattern(pat, cx)?;
            if head_is(x, "prevent") {
                if pattern.kind != EventKind::Damage {
                    return err(pat, "prevention applies to damage (615)");
                }
                let mut i = 2;
                let amount = match l.get(2).and_then(Sx::atom) {
                    Some(":amount") => {
                        let a = l.get(3).ok_or_else(|| Error { message: ":amount Q".into(), span: x.span() })?;
                        let (e, t) = expr(a, cx)?;
                        expect(a, t, &[Ty::Int], "a number")?;
                        i = 4;
                        Some(e)
                    }
                    _ => None,
                };
                // 615.5: (prevent PATTERN [:amount Q] :then STMT…): an additional effect.
                let action = match l.get(i).and_then(Sx::atom) {
                    Some(":then") => {
                        let program = program_in(&l[i + 1..], cx)?;
                        ReplaceAction::PreventThen(amount, std::sync::Arc::new(program))
                    }
                    Some(other) => return err(&l[i], format!("unexpected {other}")),
                    None => ReplaceAction::Prevent(amount),
                };
                let binds = cx.kinds.len() as u16;
                return Ok(Rule::Replace { pattern, cond: None, optional: None, action, binds });
            }
            let (mut cond, mut optional) = (None, None);
            let mut i = 2;
            while let Some(k) = l.get(i).and_then(Sx::atom) {
                let v = l.get(i + 1).ok_or_else(|| Error { message: format!("{k} VALUE"), span: x.span() })?;
                match k {
                    ":if" => {
                        let (e, t) = expr(v, cx)?;
                        expect(v, t, &[Ty::Bool], "a condition")?;
                        cond = Some(e);
                    }
                    ":may" => {
                        let (e, t) = expr(v, cx)?;
                        expect(v, t, &[Ty::Player], "a player")?;
                        optional = Some(e);
                    }
                    _ => return err(&l[i], "expected :if or :may"),
                }
                i += 2;
            }
            let act = l.get(i).ok_or_else(|| Error { message: "a replacement action".into(), span: x.span() })?;
            let al = list(act, "(modify …) or (instead …)")?;
            let action = match act.head().unwrap_or("") {
                "modify" => {
                    let mut changes = Vec::new();
                    for c in &al[1..] {
                        changes.push(match (c.atom(), c.head()) {
                            (Some("tapped"), _) => Change::Tapped,
                            (_, Some("to")) => {
                                let cl = list(c, "(to ZONE [:bottom])")?;
                                let z = zone(
                                    cl.get(1).ok_or_else(|| Error { message: "(to ZONE)".into(), span: c.span() })?,
                                )?;
                                let place = if cl.get(2).and_then(Sx::atom) == Some(":bottom") {
                                    Place::Bottom
                                } else {
                                    Place::Top
                                };
                                Change::To(z, place)
                            }
                            (_, Some("amount")) => {
                                let a = list(c, "(amount Q)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(amount Q)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Int], "a number")?;
                                Change::Amount(e)
                            }
                            (_, Some("to-player")) => {
                                let a = list(c, "(to-player P)")?
                                    .get(1)
                                    .ok_or_else(|| Error { message: "(to-player P)".into(), span: c.span() })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Player], "a player")?;
                                Change::DamageToPlayer(e)
                            }
                            (_, Some("with-counters")) => {
                                let cl = list(c, "(with-counters KIND Q)")?;
                                let k = atom(
                                    cl.get(1).ok_or_else(|| Error {
                                        message: "(with-counters KIND Q)".into(),
                                        span: c.span(),
                                    })?,
                                    "counter kind",
                                )?;
                                let a = cl.get(2).ok_or_else(|| Error {
                                    message: "(with-counters KIND Q)".into(),
                                    span: c.span(),
                                })?;
                                let (e, t) = expr(a, cx)?;
                                expect(a, t, &[Ty::Int], "a number")?;
                                Change::WithCounters(k.to_string(), e)
                            }
                            _ => return err(c, "a change: tapped, (to ZONE), (amount Q), (with-counters KIND Q)"),
                        });
                    }
                    ReplaceAction::Modify(changes)
                }
                "as-enters" => {
                    let body = nested(&al[1..], cx)?;
                    ReplaceAction::AsEnters(std::sync::Arc::new(Program {
                        header: Header::default(),
                        body,
                        binds: cx.kinds.clone(),
                    }))
                }
                "instead" => {
                    let body = nested(&al[1..], cx)?;
                    ReplaceAction::Instead(std::sync::Arc::new(Program {
                        header: Header::default(),
                        body,
                        binds: cx.kinds.clone(),
                    }))
                }
                other => return err(act, format!("unknown replacement action `{other}`")),
            };
            let binds = cx.kinds.len() as u16;
            Ok(Rule::Replace { pattern, cond, optional, action, binds })
        }),
        // 603.2d: (trigger-mod PATTERN [:of OBJECTS] (suppress)|(additional N)).
        "trigger-mod" => cx.scoped(|cx| {
            let pat = l.get(1).ok_or_else(|| Error { message: "(trigger-mod PATTERN …)".into(), span: x.span() })?;
            let pattern = pattern(pat, cx)?;
            let mut i = 2;
            let mut sources = None;
            if l.get(i).and_then(Sx::atom) == Some(":of") {
                let s = l.get(i + 1).ok_or_else(|| Error { message: ":of OBJECTS".into(), span: x.span() })?;
                let (e, t) = expr(s, cx)?;
                expect(s, t, &[Ty::Objects], "objects")?;
                sources = Some(e);
                i += 2;
            }
            let a = l.get(i).ok_or_else(|| Error { message: "(suppress) or (additional N)".into(), span: x.span() })?;
            let action = match a.head() {
                Some("suppress") => TriggerAction::Suppress,
                Some("additional") => TriggerAction::Additional(
                    list(a, "(additional N)")?
                        .get(1)
                        .and_then(Sx::atom)
                        .and_then(|n| n.parse().ok())
                        .ok_or_else(|| Error { message: "(additional N)".into(), span: a.span() })?,
                ),
                _ => return err(a, "(suppress) or (additional N)"),
            };
            Ok(Rule::TriggerMod { pattern, sources, action })
        }),
        other => err(x, format!("unknown rule `{other}`")),
    }
}

fn head_is(x: &Sx, h: &str) -> bool {
    x.head() == Some(h)
}

/// An event pattern (ir-v2 §9). Names it binds are visible to the rest of the rule. Positional
/// arguments: `(draws [NAME] PLAYERS)`, `(moves NAME [PRED] :from Z :to Z)`,
/// `(dealt-damage [:source (NAME PRED)] [:to-player (NAME PLAYERS)] [:to-object (NAME PRED)] [:amount NAME])`.
fn pattern(x: &Sx, cx: &mut Cx) -> Result<EventPattern, Error> {
    let l = list(x, "an event pattern")?;
    let head = x.head().unwrap_or("");
    let (pos, named) = args(&l[1..], &["untap-step", "for-mana", "tapped-for-mana", "combat"]);
    let players_kind = |k: EventKind, cx: &mut Cx, amount: bool| -> Result<EventPattern, Error> {
        let mut p = EventPattern::new(k);
        let (name, set) = match pos[..] {
            [n, s] => (Some(atom(n, "name")?), Some(s)),
            [s] => (None, Some(s)),
            [] => (None, None),
            _ => return err(x, format!("({head} [NAME] PLAYERS)")),
        };
        if let Some(s) = set {
            let (e, t) = expr(s, cx)?;
            expect(s, t, &[Ty::Player, Ty::Players], "players")?;
            p.players = Some(e);
        }
        if let Some(n) = name {
            p.player = Some(cx.bind(n, Ty::Player, BindKind::Result));
        }
        if amount && let Some(a) = named.get("amount").copied().flatten() {
            p.amount = Some(cx.bind(atom(a, "name")?, Ty::Int, BindKind::Result));
        }
        Ok(p)
    };
    let object_kind = |mut p: EventPattern, cx: &mut Cx| -> Result<EventPattern, Error> {
        let name = pos.first().ok_or_else(|| Error { message: format!("({head} NAME [PRED] …)"), span: x.span() })?;
        p.object_pred = match pos.get(1) {
            Some(q) => Some(pred(q, cx)?),
            None => None,
        };
        p.object = Some(cx.bind(atom(name, "name")?, Ty::Object, BindKind::Live));
        // Zones are read for zone changes, and :from for a cast (the zone it was cast from);
        // anywhere else they'd be silently ignored, so they're rejected.
        if let Some(z) = named.get("from").copied().flatten() {
            if !matches!(p.kind, EventKind::Move | EventKind::Cast) {
                return err(z, ":from applies to zone changes and casts");
            }
            p.from = Some(zone(z)?);
        }
        if let Some(z) = named.get("to").copied().flatten() {
            if p.kind != EventKind::Move {
                return err(z, ":to applies to zone changes");
            }
            p.to = Some(zone(z)?);
        }
        Ok(p)
    };
    let named_pair = |key: &str, cx: &mut Cx| -> Result<Option<(String, &Sx)>, Error> {
        match named.get(key).copied().flatten() {
            None => Ok(None),
            Some(v) => {
                let vl = list(v, "(NAME FILTER)")?;
                match vl {
                    [n, f] => Ok(Some((atom(n, "name")?.to_string(), f))),
                    _ => {
                        let _ = cx;
                        err(v, "(NAME FILTER)")
                    }
                }
            }
        }
    };
    Ok(match head {
        "draws" => players_kind(EventKind::Draw, cx, false)?,
        "gains-life" => players_kind(EventKind::LifeGain, cx, true)?,
        "loses-life" => players_kind(EventKind::LifeLoss, cx, true)?,
        "loses-game" => players_kind(EventKind::LoseGame, cx, false)?,
        "wins-game" => players_kind(EventKind::WinGame, cx, false)?,
        "moves" => object_kind(EventPattern::new(EventKind::Move), cx)?,
        "enters" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            p.to = Some(ZoneName::Battlefield);
            p
        }
        // 701.21a: (sacrificed NAME [PRED]): a permanent was sacrificed; "you sacrifice" is
        // (controlled-by you) on it as it last existed.
        "sacrificed" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to, p.cause) =
                (Some(ZoneName::Battlefield), Some(ZoneName::Graveyard), Some(PatCause::Sacrifice));
            p
        }
        // 701.9a: discarded by an effect (a cost's discard has cause Cost).
        "discarded" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to, p.cause) = (Some(ZoneName::Hand), Some(ZoneName::Graveyard), Some(PatCause::Discard));
            p
        }
        // 700.4: "dies" is put into a graveyard from the battlefield, as a creature.
        "dies" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to) = (Some(ZoneName::Battlefield), Some(ZoneName::Graveyard));
            p.object_pred = Some(match p.object_pred.take() {
                Some(q) => Pred::And(vec![Pred::Type(CardType::Creature), q]),
                None => Pred::Type(CardType::Creature),
            });
            p
        }
        // (step-begins STEP [:of PLAYERS]): the active player is among PLAYERS (503.1a, 504.1).
        // (state COND): 603.8, triggers when the game state matches COND.
        "state" => {
            let c = pos.first().ok_or_else(|| Error { message: "(state COND)".into(), span: x.span() })?;
            let (e, t) = expr(c, cx)?;
            expect(c, t, &[Ty::Bool], "a condition")?;
            let mut p = EventPattern::new(EventKind::State);
            p.state = Some(e);
            p
        }
        "step-begins" => {
            let mut p = EventPattern::new(EventKind::StepBegan);
            let st =
                pos.first().ok_or_else(|| Error { message: "(step-begins STEP [:of P])".into(), span: x.span() })?;
            p.step = Some(step_named(st)?);
            if let Some(of) = named.get("of").copied().flatten() {
                let (e, t) = expr(of, cx)?;
                expect(of, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            p
        }
        // (becomes-tapped NAME [PRED] [:for-mana])
        // (attacks NAME [PRED]) (508.1, 508.3a)
        "attacks" => object_kind(EventPattern::new(EventKind::AttackerDeclared), cx)?,
        // (gains-control NAME [PRED]): a permanent's controller changed (to the ability's controller
        // when it's this permanent's own ability).
        "gains-control" => object_kind(EventPattern::new(EventKind::ControlChanged), cx)?,
        // (loses-control NAME [PRED] :by PLAYERS): those players stopped controlling it.
        "loses-control" => {
            let mut p = object_kind(EventPattern::new(EventKind::ControlLost), cx)?;
            if let Some(by) = named.get("by").copied().flatten() {
                let (e, t) = expr(by, cx)?;
                expect(by, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            p
        }
        // (counters-put NAME [PRED] [:kind K] [:amount N])
        "counters-put" => {
            let mut p = object_kind(EventPattern::new(EventKind::PutCounters), cx)?;
            p.counter = named.get("kind").copied().flatten().and_then(Sx::atom).map(str::to_string);
            if let Some(a) = named.get("amount").copied().flatten() {
                p.amount = Some(cx.bind(atom(a, "name")?, Ty::Int, BindKind::Result));
            }
            p
        }
        // (tokens-created [NAME] PLAYERS [:amount N]): the player the tokens are created under.
        "tokens-created" => players_kind(EventKind::CreateTokens, cx, true)?,
        "becomes-tapped" => {
            let mut p = object_kind(EventPattern::new(EventKind::Tap), cx)?;
            if l.iter().any(|a| a.atom() == Some(":for-mana")) {
                p.cause = Some(PatCause::TapForMana);
            }
            p
        }
        // (adds-mana [NAME] PLAYERS [:amount NAME] [:tapped-for-mana])
        "adds-mana" => {
            let mut p = players_kind(EventKind::AddMana, cx, true)?;
            if l.iter().any(|a| a.atom() == Some(":tapped-for-mana")) {
                p.cause = Some(PatCause::TapForMana);
            }
            p
        }
        // (untaps NAME [PRED] [:untap-step])
        "untaps" => {
            let mut p = object_kind(EventPattern::new(EventKind::Untap), cx)?;
            if l.iter().any(|a| a.atom() == Some(":untap-step")) {
                p.cause = Some(PatCause::UntapStep);
            }
            p
        }
        // (becomes-target NAME [PRED] [:by (NAME PRED)]): the spell or ability is the source.
        "becomes-target" => {
            let mut p = object_kind(EventPattern::new(EventKind::BecomesTarget), cx)?;
            if let Some((n, f)) = named_pair("by", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }
            p
        }
        // 701.8, 701.19c: destroyed (and regenerable).
        "destroyed" => {
            let mut p = object_kind(EventPattern::new(EventKind::Move), cx)?;
            (p.from, p.to, p.cause) = (Some(ZoneName::Battlefield), Some(ZoneName::Graveyard), Some(PatCause::Destroy));
            p
        }
        // (blocks NAME [PRED] [:attacker (A PRED)]) (509.1, 509.3d): once per blocked attacker.
        // (blocked-by NAME [PRED] [:blocker (B PRED)]): the attacker, once per blocker (509.3d).
        // The other creature binds as the pattern's source.
        // (blocks B [PRED]): 509.3a, once each combat; (blocks B [PRED] :attacker (A PRED)):
        // 509.3b, once for each attacker it blocks.
        "blocks" | "blocked-by" => {
            let kind = match (head, named.contains_key("attacker")) {
                ("blocks", false) => EventKind::Blocks,
                ("blocks", true) => EventKind::BlockerDeclared,
                _ => EventKind::BlockedBy,
            };
            let mut p = object_kind(EventPattern::new(kind), cx)?;
            let other = if head == "blocks" { "attacker" } else { "blocker" };
            if let Some((n, f)) = named_pair(other, cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }
            p
        }
        // (unattached NAME [PRED] [:host (H PRED)]) (701.3): it became unattached from H.
        "unattached" => {
            let mut p = object_kind(EventPattern::new(EventKind::Unattached), cx)?;
            if let Some((n, f)) = named_pair("host", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }
            p
        }
        // (becomes-blocked NAME [PRED]) (509.3c): once per attacker, however many block it.
        "becomes-blocked" => object_kind(EventPattern::new(EventKind::AttackerBlocked), cx)?,
        // (casts NAME [PRED] [:by PLAYERS]) (601.2i)
        "casts" => {
            let mut p = object_kind(EventPattern::new(EventKind::Cast), cx)?;
            if let Some(by) = named.get("by").copied().flatten() {
                let (e, t) = expr(by, cx)?;
                expect(by, t, &[Ty::Player, Ty::Players], "players")?;
                p.players = Some(e);
            }
            p
        }
        "dealt-damage" => {
            let mut p = EventPattern::new(EventKind::Damage);
            if let Some((n, f)) = named_pair("source", cx)? {
                p.source_pred = Some(pred(f, cx)?);
                p.source = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }
            if let Some((n, f)) = named_pair("to-player", cx)? {
                let (e, t) = expr(f, cx)?;
                // A target ("any target") matches when it's a player.
                expect(f, t, &[Ty::Player, Ty::Players, Ty::Target], "players")?;
                p.players = Some(e);
                p.player = Some(cx.bind(&n, Ty::Player, BindKind::Result));
            }
            if let Some((n, f)) = named_pair("to-object", cx)? {
                p.object_pred = Some(pred(f, cx)?);
                p.object = Some(cx.bind(&n, Ty::Object, BindKind::Live));
            }

            p.combat = named.contains_key("combat");
            if let Some(a) = named.get("amount").copied().flatten() {
                p.amount = Some(cx.bind(atom(a, "name")?, Ty::Int, BindKind::Result));
            }
            p
        }
        other => return err(x, format!("unknown event pattern `{other}`")),
    })
}

fn colors(items: &[Sx]) -> Result<Vec<ColorIndex>, Error> {
    items
        .iter()
        .map(|c| match atom(c, "color")? {
            "white" | "W" => Ok(0),
            "blue" | "U" => Ok(1),
            "black" | "B" => Ok(2),
            "red" | "R" => Ok(3),
            "green" | "G" => Ok(4),
            _ => err(c, "a color: white blue black red green"),
        })
        .collect()
}

/// ir-v2 §8.2, §8.4
fn modification(x: &Sx, cx: &mut Cx) -> Result<Mod, Error> {
    let l = list(x, "a modification")?;
    let head = x.head().unwrap_or("");
    let num = |i: usize, cx: &mut Cx| -> Result<Expr, Error> {
        let a = l.get(i).ok_or_else(|| Error { message: format!("({head} P T)"), span: x.span() })?;
        let (e, t) = expr(a, cx)?;
        expect(a, t, &[Ty::Int], "a number")?;
        Ok(e)
    };
    let types = |items: &[Sx]| -> Result<Vec<CardType>, Error> {
        items
            .iter()
            .map(|t| {
                CardType::parse(atom(t, "card type")?)
                    .ok_or_else(|| Error { message: "unknown card type".into(), span: t.span() })
            })
            .collect()
    };
    let words = |items: &[Sx]| -> Result<Vec<String>, Error> {
        items.iter().map(|t| atom(t, "subtype").map(str::to_lowercase)).collect()
    };
    Ok(match head {
        "copy-of" => {
            let a = l
                .get(1)
                .ok_or_else(|| Error { message: "(copy-of OBJECT [:except MOD…])".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Object], "an object")?;
            let except = match l.get(2).and_then(Sx::atom) {
                Some(":except") => l[3..].iter().map(|m| modification(m, cx)).collect::<Result<Vec<_>, _>>()?,
                _ => Vec::new(),
            };
            Mod::CopyOf(e, except)
        }
        "grant-own" => {
            let n =
                atom(l.get(1).ok_or_else(|| Error { message: "(grant-own NAME)".into(), span: x.span() })?, "name")?;
            Mod::GrantOwn(
                *cx.hidden
                    .get(n)
                    .ok_or_else(|| Error { message: format!("no hidden ability `{n}`"), span: x.span() })?,
            )
        }
        "control" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(control PLAYER)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player], "a player")?;
            Mod::Control(e)
        }
        "set-types" => Mod::SetTypes(types(&l[1..])?),
        "add-types" => Mod::AddTypes(types(&l[1..])?),
        "set-subtypes" => Mod::SetSubtypes(words(&l[1..])?),
        "add-subtypes" => Mod::AddSubtypes(words(&l[1..])?),
        "set-colors" => Mod::SetColors(colors(&l[1..])?),
        "add-colors" => Mod::AddColors(colors(&l[1..])?),
        "add-ability" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(add-ability ABILITY)".into(), span: x.span() })?;
            if a.head() == Some("keyword") {
                // A keyword with its arguments, evaluated in this scope.
                let k = list(a, "(keyword NAME ARG…)")?;
                let name = atom(k.get(1).unwrap_or(a), "keyword")?;
                if !cx.prelude.is_keyword(name) {
                    return err(a, format!("unknown keyword `{name}`"));
                }
                let want = cx.prelude.keyword_params(name);
                if want.len() != k.len() - 2 {
                    return err(a, format!("keyword `{name}` takes {} argument(s)", want.len()));
                }
                let mut args = Vec::new();
                for (e, t) in k[2..].iter().zip(want) {
                    let (v, got) = expr(e, cx)?;
                    expect(e, got, &[t], "the keyword's parameter type")?;
                    args.push(v);
                }
                Mod::AddAbility(Box::new(Ability::Keyword(name.to_string(), args)))
            } else {
                // An inline quoted ability: hoisted into a definition of this card, closed
                // over `granter` (this effect's source) and every binding in scope, which
                // become its parameters (docs/opinions/granting-abilities.md).
                let mut params: Vec<(String, Ty)> = vec![("granter".to_string(), Ty::Object)];
                let mut args: Vec<Expr> = vec![Expr::This];
                let mut seen: Vec<&str> = Vec::new();
                for (n, bnd, t) in cx.names.iter().rev() {
                    if n == "granter" || seen.contains(&n.as_str()) {
                        continue;
                    }
                    seen.push(n);
                    params.push((n.clone(), *t));
                    args.push(Expr::Var(*bnd));
                }
                let def = ability_params(a, cx.prelude, &cx.hidden, &params)?
                    .ok_or_else(|| Error { message: "an ability".into(), span: a.span() })?;
                let index = HOIST.with(|h| {
                    let mut h = h.borrow_mut();
                    let top = h.last_mut()?;
                    top.1.push(def);
                    Some(top.0 + top.1.len() as u16 - 1)
                });
                let index = index
                    .ok_or_else(|| Error { message: "an inline ability outside a card".into(), span: a.span() })?;
                Mod::Grant { index, args }
            }
        }
        "lose-ability" => Mod::LoseAbility(
            atom(
                l.get(1).ok_or_else(|| Error { message: "(lose-ability KEYWORD)".into(), span: x.span() })?,
                "keyword",
            )?
            .into(),
        ),
        "lose-all-abilities" => Mod::LoseAllAbilities,
        "set-base-pt" => Mod::SetBasePt(num(1, cx)?, num(2, cx)?),
        "modify-pt" => Mod::ModifyPt(num(1, cx)?, num(2, cx)?),
        "switch-pt" => Mod::SwitchPt,
        "set-base-toughness" => Mod::SetBaseToughness(num(1, cx)?),
        // `(cant-attack :defender)`: the restriction defender imposes (702.3b).
        "cant-attack" => match l.get(1).and_then(Sx::atom) {
            None => Mod::CantAttack,
            Some(":defender") => Mod::CantAttackDefender,
            Some(_) => return err(&l[1], "(cant-attack [:defender])"),
        },
        "attacks-despite-defender" => Mod::AttacksDespiteDefender,
        // (cant-have-counters [KIND])
        "cant-have-counters" => {
            Mod::CantHaveCounters(l.get(1).map(|k| atom(k, "a counter kind").map(str::to_string)).transpose()?)
        }
        "flash-for" => Mod::FlashFor(pred(
            l.get(1).ok_or_else(|| Error { message: "(flash-for PRED)".into(), span: x.span() })?,
            cx,
        )?),
        "cant-block" => Mod::CantBlock,
        "block-additional" => Mod::BlockAdditional(match l.get(1) {
            None => Expr::Int(1),
            Some(n) => {
                let (e, t) = expr(n, cx)?;
                expect(n, t, &[Ty::Int], "a number")?;
                e
            }
        }),
        "block-restriction" => Mod::BlockRestriction(pred(
            l.get(1).ok_or_else(|| Error { message: "(block-restriction PRED)".into(), span: x.span() })?,
            cx,
        )?),
        "cant-cast" => Mod::CantCast(pred_opt(l.get(1), cx)?),
        "cant-activate" => Mod::CantActivate { non_mana: l.get(1).and_then(Sx::atom) == Some(":non-mana") },
        "no-max-hand-size" => Mod::NoMaxHandSize,
        "cant-search" => Mod::CantSearch,
        "hexproof" => Mod::Hexproof,
        "indestructible" => Mod::Indestructible,
        "unblockable" => Mod::Unblockable,
        "cant-be-regenerated" => Mod::CantBeRegenerated,
        "cant-be-countered" => Mod::CantBeCountered,
        "cant-be-countered-by" | "cant-be-targeted-by" => {
            let p = pred(l.get(1).ok_or_else(|| Error { message: format!("({head} PRED)"), span: x.span() })?, cx)?;
            if head == "cant-be-countered-by" { Mod::CantBeCounteredBy(p) } else { Mod::CantBeTargetedBy(p) }
        }
        "landwalk" => Mod::Landwalk(
            atom(l.get(1).ok_or_else(|| Error { message: "(landwalk SUBTYPE)".into(), span: x.span() })?, "subtype")?
                .to_lowercase(),
        ),
        "can-block-only" => Mod::CanBlockOnly(pred(
            l.get(1).ok_or_else(|| Error { message: "(can-block-only PRED)".into(), span: x.span() })?,
            cx,
        )?),
        "protection" => Mod::Protection(pred(
            l.get(1).ok_or_else(|| Error { message: "(protection PRED)".into(), span: x.span() })?,
            cx,
        )?),
        "extra-land-drops" => Mod::ExtraLandDrops(
            l.get(1)
                .and_then(Sx::atom)
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| Error { message: "(extra-land-drops N)".into(), span: x.span() })?,
        ),
        "lure" => Mod::MustBeBlockedByAll,
        "cda-pt" => Mod::CdaPt(num(1, cx)?, num(2, cx)?),
        "add-subtype-value" => Mod::AddSubtypeValue(num(1, cx)?),
        // (must-attack [OBJECT|PLAYER]): without an argument, any player or planeswalker.
        "must-attack" => match l.get(1) {
            None => Mod::MustAttack(None),
            Some(a) => {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Object, Ty::Player], "an object or a player")?;
                Mod::MustAttack(Some(e))
            }
        },
        // (activated-abilities-of OBJECTS) (613.1f): Necrotic Ooze.
        // (abilities-of OBJECTS [:kind activated|triggered|static|all]): a grant by query;
        // (activated-abilities-of OBJECTS) is :kind activated.
        "abilities-of" | "activated-abilities-of" => {
            let a = l.get(1).ok_or_else(|| Error { message: format!("({head} OBJECTS)"), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Object, Ty::Objects], "objects")?;
            let (_, named) = args(&l[2..], &[]);
            let kind = match (head, named.get("kind").copied().flatten().and_then(Sx::atom)) {
                ("activated-abilities-of", _) | (_, Some("activated")) => AbilityKind::Activated,
                (_, Some("triggered")) => AbilityKind::Triggered,
                (_, Some("static")) => AbilityKind::Static,
                (_, Some("all") | None) => AbilityKind::All,
                (_, Some(_)) => return err(x, ":kind activated|triggered|static|all"),
            };
            Mod::AbilitiesOf { from: e, kind }
        }
        // (must-block ATTACKER) (509.1c)
        "must-block" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(must-block ATTACKER)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Object, Ty::Objects], "an attacker")?;
            Mod::MustBlock(e)
        }
        "play-from-top" => Mod::PlayFromTop(pred_opt(l.get(1), cx)?),
        // (may-cast :from ZONE [:cost (cost …)] [:exile]): 601.3, a casting permission.
        "may-cast" => {
            let (_, named) = args(&l[1..], &["exile"]);
            let from = zone(
                named
                    .get("from")
                    .copied()
                    .flatten()
                    .ok_or_else(|| Error { message: ":from ZONE".into(), span: x.span() })?,
            )?;
            let cost = match named.get("cost").copied().flatten() {
                Some(c) => Some(cost(c, cx)?),
                None => None,
            };
            Mod::MayCast { from, cost, exile: named.contains_key("exile") }
        }
        // (alternative-cost SPELLS (cost …)): 118.9.
        "alternative-cost" => {
            let p = l
                .get(1)
                .ok_or_else(|| Error { message: "(alternative-cost PRED (cost …))".into(), span: x.span() })?;
            let c = l
                .get(2)
                .ok_or_else(|| Error { message: "(alternative-cost PRED (cost …))".into(), span: x.span() })?;
            Mod::AltCost { spells: pred(p, cx)?, cost: cost(c, cx)? }
        }
        "min-blockers" => Mod::MinBlockers(
            l.get(1)
                .and_then(Sx::atom)
                .and_then(|n| n.parse().ok())
                .ok_or_else(|| Error { message: "(min-blockers N)".into(), span: x.span() })?,
        ),
        "life-cant-change" => Mod::LifeCantChange,
        "protection-from-everything" => Mod::ProtectionFromEverything,
        other => return err(x, format!("unknown modification `{other}`")),
    })
}

fn mana(x: &Sx) -> Result<ManaCost, Error> {
    let a = atom(x, "mana cost like {1}{R}")?;
    ManaCost::parse(a).ok_or_else(|| Error { message: format!("unsupported mana cost {a}"), span: x.span() })
}

fn program(items: &[Sx], _extra: Option<()>, prelude: &Prelude) -> Result<Program, Error> {
    let mut cx = Cx {
        prelude,
        names: Vec::new(),
        kinds: Vec::new(),
        fresh: 0,
        depth: 0,
        nest: 0,
        modes_any: false,
        it: None,
        hidden: HashMap::new(),
        shares: Vec::new(),
        modes: None,
        mode_targets: Vec::new(),
    };
    program_in(items, &mut cx)
}

/// (target NAME SET [:up-to N | :count N | :any-number] [:min N] [:divide Q | :divide-evenly Q]
/// [:other-than EARLIER]): one target slot (601.2c).
fn target_form(f: &Sx, cx: &mut Cx, earlier: &[Bind]) -> Result<Target, Error> {
    let l = list(f, "(target NAME SET …)")?;
    let (name, set) = match l {
        [_, n, s, ..] => (atom(n, "target name")?, s),
        _ => return err(f, "(target NAME SET …)"),
    };
    let (pos_, named) = args(&l[3..], &["any-number"]);
    if !pos_.is_empty() {
        return err(f, "(target NAME SET [:up-to N | :count N | :any-number] [:min N] [:divide Q])");
    }
    let num = |k: &str| named.get(k).copied().flatten().and_then(Sx::atom).and_then(|a| a.parse::<u32>().ok());
    let (mut min, max) = if let Some(n) = num("up-to") {
        (0, n)
    } else if let Some(n) = num("count") {
        (n, n)
    } else if named.contains_key("any-number") {
        (0, 255)
    } else {
        (1, 1)
    };
    if let Some(m) = num("min") {
        min = m;
    }
    let (from, ty) = expr(set, cx)?;
    let (one, many) = match ty {
        Ty::Objects => (Ty::Object, Ty::Objects),
        Ty::Targets => (Ty::Target, Ty::Targets),
        Ty::Players => (Ty::Player, Ty::Players),
        _ => return err(set, "a target comes from a set of objects or players"),
    };
    let (divide, evenly) = match (named.get("divide").copied().flatten(), named.get("divide-evenly").copied().flatten())
    {
        (Some(q), None) | (None, Some(q)) => {
            let (e, t) = expr(q, cx)?;
            expect(q, t, &[Ty::Int], "a number")?;
            (Some(e), named.contains_key("divide-evenly"))
        }
        (None, None) => (None, false),
        _ => return err(f, ":divide and :divide-evenly are exclusive"),
    };
    // "another target" (115.3): excludes what an earlier target slot chose.
    let other_than = match named.get("other-than").copied().flatten() {
        Some(o) => {
            let n = atom(o, "an earlier target's name")?;

            match cx.lookup(n) {
                Some((b, _)) if earlier.contains(&b) => vec![b],
                _ => return err(o, ":other-than names an earlier target of this ability"),
            }
        }
        None => Vec::new(),
    };
    let bind = cx.bind(name, if max == 1 && min == 1 { one } else { many }, BindKind::Live);
    let shares = divide.as_ref().map(|_| {
        let s = cx.bind(&format!("{name}%shares"), Ty::Int, BindKind::Result);
        cx.shares.push((bind, s));
        s
    });
    Ok(Target { bind, from, min, max, divide, evenly, shares, other_than, mode: None })
}

/// Header forms first (targets, additional costs), then the body.
fn program_in(items: &[Sx], cx: &mut Cx) -> Result<Program, Error> {
    let mut header = Header::default();
    let mut i = 0;
    while let Some(f) = items.get(i) {
        match f.head() {
            // (target NAME SET [:up-to N | :count N | :any-number] [:min N] [:divide Q | :divide-evenly Q])
            Some("target") => {
                let earlier: Vec<Bind> = header.targets.iter().map(|t| t.bind).collect();
                header.targets.push(target_form(f, cx, &earlier)?);
            }
            // "Spend only [color] mana on X".
            Some("x-color") => {
                let l = list(f, "(x-color COLOR)")?;
                header.x_color = Some(colors(&l[1..2])?[0]);
            }
            Some("extra-generic") => {
                let l = list(f, "(extra-generic Q)")?;
                let q = l.get(1).ok_or_else(|| Error { message: "(extra-generic Q)".into(), span: f.span() })?;
                let (e, t) = expr(q, cx)?;
                expect(q, t, &[Ty::Int], "a number")?;
                header.extra_generic = Some(e);
            }
            Some("additional-cost") => {
                let l = list(f, "(additional-cost (cost …))")?;
                header.additional_cost = Some(cost(l.get(1).unwrap_or(f), cx)?);
            }
            _ => break,
        }
        i += 1;
    }
    let body = block(&items[i..], cx)?;
    header.targets.append(&mut cx.mode_targets);
    if let Some((n, b)) = cx.modes.take() {
        header.modes = n;
        header.mode = Some(b);
        header.modes_any = std::mem::take(&mut cx.modes_any);
    }
    Ok(Program { header, body, binds: std::mem::take(&mut cx.kinds) })
}

fn cost(x: &Sx, cx: &mut Cx) -> Result<Cost, Error> {
    if x.head() != Some("cost") {
        return err(x, "(cost …)");
    }
    let mut c = Cost::default();
    for part in &list(x, "cost")?[1..] {
        if part.atom().is_some_and(|a| a.starts_with('{')) {
            c.mana = Some(mana(part)?);
            continue;
        }
        let l = list(part, "a cost component")?;
        let (pos, named) = args(&l[1..], &[]);
        let count = |cx: &Cx| -> Result<u32, Error> {
            let _ = cx;
            match named.get("count").copied().flatten() {
                None => Ok(1),
                Some(n) => n
                    .atom()
                    .and_then(|a| a.parse().ok())
                    .ok_or_else(|| Error { message: ":count N".into(), span: n.span() }),
            }
        };
        match part.head().unwrap_or("") {
            "tap" => c.parts.push(CostPart::Tap),
            // (mana EXPR): a mana cost given by an expression (a keyword's cost parameter).
            "mana" => {
                let a = pos.first().ok_or_else(|| Error { message: "(mana EXPR)".into(), span: part.span() })?;
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Mana], "a mana cost")?;
                c.parts.push(CostPart::Mana(e));
            }
            "pay-life" => {
                let n = pos.first().and_then(|a| a.atom()).and_then(|a| a.parse().ok());
                c.parts.push(CostPart::PayLife(
                    n.ok_or_else(|| Error { message: "(pay-life N)".into(), span: part.span() })?,
                ));
            }
            // (mill N) (701.17a)
            "mill" => c.parts.push(CostPart::Mill(
                pos.first()
                    .and_then(|a| a.atom())
                    .and_then(|a| a.parse().ok())
                    .ok_or_else(|| Error { message: "(mill N)".into(), span: part.span() })?,
            )),
            "remove-counters" => {
                let k = pos
                    .first()
                    .and_then(|a| a.atom())
                    .ok_or_else(|| Error { message: "(remove-counters KIND N)".into(), span: part.span() })?;
                let n = pos
                    .get(1)
                    .and_then(|a| a.atom())
                    .and_then(|a| a.parse().ok())
                    .ok_or_else(|| Error { message: "(remove-counters KIND N)".into(), span: part.span() })?;
                c.parts.push(CostPart::RemoveCounters { kind: k.to_string(), n });
            }
            "mana-x" => {
                let q = pos.first().ok_or_else(|| Error { message: "(mana-x Q)".into(), span: part.span() })?;
                let (e, t) = expr(q, cx)?;
                expect(q, t, &[Ty::Int], "a number")?;
                c.parts.push(CostPart::GenericMana(e));
            }
            k @ ("sacrifice" | "discard" | "exile-from" | "tap-untapped") => {
                let [name, set] = pos[..] else { return err(part, format!("({k} NAME SET [:count N])")) };
                let (from, ty) = expr(set, cx)?;
                if ty != Ty::Objects {
                    return err(set, "expected a set of objects");
                }
                // (exile-from NAME SET :count x): X announced as the spell is cast (601.2b).
                if k == "exile-from" && named.get("count").copied().flatten().and_then(Sx::atom) == Some("x") {
                    let bind = cx.bind(atom(name, "name")?, Ty::Objects, BindKind::Live);
                    c.parts.push(CostPart::ExileX { bind, from });
                    continue;
                }
                let n = count(cx)?;
                // 608.2h: what was paid is read through last known information (Fling).
                let bind = cx.bind(atom(name, "name")?, if n == 1 { Ty::Object } else { Ty::Objects }, BindKind::Live);
                c.parts.push(match k {
                    "sacrifice" => CostPart::Sacrifice { bind, from, count: n },
                    "discard" => CostPart::Discard { bind, from, count: n },
                    "tap-untapped" => CostPart::TapUntapped { bind, from, count: n },
                    _ => CostPart::ExileFrom { bind, from, count: n },
                });
            }
            other => return err(part, format!("unknown cost component `{other}`")),
        }
    }
    Ok(c)
}

// ---------------------------------------------------------------------------------------------
// Statements

fn block(items: &[Sx], cx: &mut Cx) -> Result<Vec<Stmt>, Error> {
    let mut out = Vec::new();
    for x in items {
        stmt(x, cx, &mut out)?;
    }
    Ok(out)
}

fn nested(items: &[Sx], cx: &mut Cx) -> Result<Vec<Stmt>, Error> {
    cx.nest += 1;
    let r = cx.scoped(|cx| block(items, cx));
    cx.nest -= 1;
    r
}

fn expect(x: &Sx, ty: Ty, want: &[Ty], what: &str) -> Result<(), Error> {
    if want.contains(&ty) { Ok(()) } else { err(x, format!("expected {what}, found {ty:?}")) }
}

/// Compile one statement; prelude verbs may expand to several.
fn stmt(x: &Sx, cx: &mut Cx, out: &mut Vec<Stmt>) -> Result<(), Error> {
    let l = list(x, "a statement")?;
    let head = x.head().ok_or_else(|| Error { message: "statement".into(), span: x.span() })?;
    if let Some(m) = cx.prelude.verbs.get(head).cloned() {
        cx.enter(x)?;
        let expanded = expand(&m, &l[1..], x, &mut cx.fresh)?;
        for e in &expanded {
            stmt(e, cx, out)?;
        }
        cx.depth -= 1;
        return Ok(());
    }
    let (pos, named) = args(&l[1..], &["hidden", "optional", "tapped", "no-regenerate", "unpreventable", "face-down"]);
    // These parse their options by position and reject unknown ones themselves.
    if matches!(head, "effect" | "delayed" | "if" | "choose-one") {
        named.all_read();
    }
    let s = match head {
        "as" => {
            let [name, inner] = pos[..] else { return err(x, "(as NAME STATEMENT)") };
            let mut inner_out = Vec::new();
            stmt(inner, cx, &mut inner_out)?;
            let [s] = <[Stmt; 1]>::try_from(inner_out)
                .map_err(|_| Error { message: "`as` binds one statement".into(), span: inner.span() })?;
            let (ty, kind) = match &s {
                Stmt::Verb(Verb::Damage { .. } | Verb::GainLife { .. } | Verb::LoseLife { .. }) => {
                    (Ty::Int, BindKind::Result)
                }
                Stmt::Verb(Verb::CopySpell { .. }) => (Ty::Object, BindKind::Moved),
                Stmt::Verb(Verb::FlipCoin(_)) => (Ty::Bool, BindKind::Result),
                Stmt::Verb(_) | Stmt::Together(_) => (Ty::Objects, BindKind::Moved),
                Stmt::ForEach { .. } => (Ty::Objects, BindKind::Live),
                Stmt::May { .. } | Stmt::Pay { .. } => (Ty::Bool, BindKind::Result),
                _ => return err(inner, "`as` binds a verb, may, pay, together or for-each"),
            };
            let bind = cx.bind(atom(name, "name")?, ty, kind);
            Stmt::As { bind, stmt: Box::new(s) }
        }
        "let" => {
            let [name, e] = pos[..] else { return err(x, "(let NAME EXPR)") };
            let (expr, ty) = expr(e, cx)?;
            let kind = if matches!(ty, Ty::Object | Ty::Objects) { BindKind::Live } else { BindKind::Result };
            let bind = cx.bind(atom(name, "name")?, ty, kind);
            Stmt::Let { bind, expr }
        }
        "choose" => {
            let [name, set] = pos[..] else { return err(x, "(choose NAME SET :by P [:count N | :up-to N] [:hidden])") };
            let (from, ty) = expr(set, cx)?;
            expect(set, ty, &[Ty::Objects], "a set of objects")?;
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let (count, one) = match (named.get("count").copied().flatten(), named.get("up-to").copied().flatten()) {
                (Some(n), None) => {
                    let (e, t) = expr(n, cx)?;
                    expect(n, t, &[Ty::Int], "a number")?;
                    let one = e == Expr::Int(1);
                    (Count::Exactly(e), one)
                }
                (None, Some(n)) => {
                    let (e, t) = expr(n, cx)?;
                    expect(n, t, &[Ty::Int], "a number")?;
                    (Count::UpTo(e), false)
                }
                (None, None) => (Count::Exactly(Expr::Int(1)), true),
                _ => return err(x, ":count and :up-to are exclusive"),
            };
            let bind = cx.bind(atom(name, "name")?, if one { Ty::Object } else { Ty::Objects }, BindKind::Live);
            Stmt::Choose {
                bind,
                from,
                by,
                count,
                hidden: named.contains_key("hidden"),
                ordered: named.contains_key("in-order"),
            }
        }
        "may" => {
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let body_items: Vec<Sx> = pos.iter().map(|s| (*s).clone()).collect();
            Stmt::May { by, body: nested(&body_items, cx)? }
        }
        "if" => {
            let cond_sx = pos.first().ok_or_else(|| Error { message: "(if COND …)".into(), span: x.span() })?;
            let (cond, t) = expr(cond_sx, cx)?;
            expect(cond_sx, t, &[Ty::Bool], "a condition")?;
            let else_at = l.iter().position(|i| i.atom() == Some(":else")).unwrap_or(l.len());
            let then_items: Vec<Sx> = l[2..else_at].to_vec();
            let else_items: Vec<Sx> = l.get(else_at + 1..).map(<[Sx]>::to_vec).unwrap_or_default();
            Stmt::If { cond, then: nested(&then_items, cx)?, otherwise: nested(&else_items, cx)? }
        }
        "for-each" => {
            let (name, set) = match l {
                [_, n, s, ..] => (atom(n, "name")?, s),
                _ => return err(x, "(for-each NAME SET BODY…)"),
            };
            let (over, ty) = expr(set, cx)?;
            let elem = match ty {
                Ty::Players => Ty::Player,
                Ty::Objects => Ty::Object,
                Ty::Targets => Ty::Target,
                _ => return err(set, "for-each ranges over players or objects"),
            };
            let body_items: Vec<Sx> = l[3..].to_vec();
            cx.scoped(|cx| {
                let bind = cx.bind(name, elem, if elem == Ty::Object { BindKind::Live } else { BindKind::Result });
                Ok(Stmt::ForEach { bind, over, body: block(&body_items, cx)? })
            })?
        }
        "yield" => {
            let [e] = pos[..] else { return err(x, "(yield EXPR)") };
            let (v, t) = expr(e, cx)?;
            expect(e, t, &[Ty::Object, Ty::Objects], "objects")?;
            Stmt::Yield(v)
        }
        "together" => Stmt::Together(nested(&l[1..], cx)?),
        // 614.12a: (choose-color NAME :by P), (choose-card-name NAME :by P)
        "choose-color" | "choose-card-name" | "choose-creature-type" | "choose-permanent-type" => {
            let [name] = pos[..] else { return err(x, format!("({head} NAME :by P)")) };
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let domain = match head {
                "choose-color" => ValueDomain::Color,
                "choose-card-name" => ValueDomain::CardName,
                "choose-permanent-type" => ValueDomain::PermanentType,
                _ => ValueDomain::CreatureType,
            };
            // (choose-card-name NAME :by P [:of PRED]): PRED on card types ("a nonland card name").
            let of = match named.get("of").copied().flatten() {
                Some(p) if head == "choose-card-name" => Some(pred(p, cx)?),
                Some(p) => return err(p, ":of is for choose-card-name"),
                None => None,
            };
            let bind = cx.bind(atom(name, "name")?, Ty::Int, BindKind::Result);
            Stmt::ChooseValue { bind, domain, by, of }
        }
        // 700.2: (choose-one (mode BODY…) …): the mode is chosen as it's cast or activated.
        "choose-one" => {
            // 700.2: modes are chosen as the spell or ability is put on the stack, so they're the
            // whole body's; a choice made on resolution is a `may` or an `if`, not modes.
            if cx.nest > 0 {
                return err(
                    x,
                    "(choose-one …) must be the whole body: modes are chosen as it's put on the stack (700.2)",
                );
            }
            // `:one-or-more` (700.2d): any number of the modes, at least one; each chosen mode runs,
            // in order.
            let any = l.get(1).and_then(Sx::atom) == Some(":one-or-more");
            let modes = &l[if any { 2 } else { 1 }..];
            let n = modes.len() as u32;
            let bind = cx.bind("%mode", Ty::Int, BindKind::Result);
            cx.modes = Some((n, bind));
            cx.modes_any = any;
            if any {
                // Bit i of the chosen set: (m / 2^i) − 2·(m / 2^(i+1)) = 1.
                let mut out = Vec::new();
                for (i, m) in modes.iter().enumerate() {
                    if m.head() != Some("mode") {
                        return err(m, "(mode BODY…)");
                    }
                    let items = &list(m, "(mode BODY…)")?[1..];
                    let k = items.iter().take_while(|x| x.head() == Some("target")).count();
                    for t in &items[..k] {
                        let earlier: Vec<Bind> = cx.mode_targets.iter().map(|t| t.bind).collect();
                        let mut slot = target_form(t, cx, &earlier)?;
                        slot.mode = Some(i as u32 + 1);
                        cx.mode_targets.push(slot);
                    }
                    let then = nested(&items[k..], cx)?;
                    let var = || Box::new(Expr::Var(bind));
                    let low = Expr::Div(var(), Box::new(Expr::Int(1 << i)));
                    let high = Expr::Mul(
                        Box::new(Expr::Int(2)),
                        Box::new(Expr::Div(var(), Box::new(Expr::Int(1 << (i + 1))))),
                    );
                    let bit = Expr::Sub(Box::new(low), Box::new(high));
                    let cond = Expr::Compare(Cmp::Eq, Box::new(bit), Box::new(Expr::Int(1)));
                    out.push(Stmt::If { cond, then, otherwise: Vec::new() });
                }
                // In order, as one statement.
                Stmt::If { cond: Expr::Bool(true), then: out, otherwise: Vec::new() }
            } else {
                let mut otherwise: Vec<Stmt> = Vec::new();
                for (i, m) in modes.iter().enumerate().rev() {
                    if m.head() != Some("mode") {
                        return err(m, "(mode BODY…)");
                    }
                    // 700.2, 601.2c: targets at the start of a mode are that mode's.
                    let items = &list(m, "(mode BODY…)")?[1..];
                    let k = items.iter().take_while(|x| x.head() == Some("target")).count();
                    for t in &items[..k] {
                        let earlier: Vec<Bind> = cx.mode_targets.iter().map(|t| t.bind).collect();
                        let mut slot = target_form(t, cx, &earlier)?;
                        slot.mode = Some(i as u32 + 1);
                        cx.mode_targets.push(slot);
                    }
                    let then = nested(&items[k..], cx)?;
                    let cond = Expr::Compare(Cmp::Eq, Box::new(Expr::Var(bind)), Box::new(Expr::Int(i as i64 + 1)));
                    otherwise = vec![Stmt::If { cond, then, otherwise }];
                }
                otherwise.pop().expect("a mode")
            }
        }
        // 603.7: (delayed PATTERN [:once] [:this-turn] BODY…)
        "delayed" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(delayed PATTERN …)".into(), span: x.span() })?;
            cx.scoped(|cx| {
                let pattern = pattern(pat, cx)?;
                let mut i = 2;
                let (mut once, mut this_turn) = (false, false);
                while let Some(a) = l.get(i).and_then(Sx::atom) {
                    match a {
                        ":once" => once = true,
                        ":this-turn" => this_turn = true,
                        _ => return err(&l[i], ":once or :this-turn"),
                    }
                    i += 1;
                }
                let body = block(&l[i..], cx)?;
                let program = std::sync::Arc::new(Program { header: Header::default(), body, binds: cx.kinds.clone() });
                Ok(Stmt::Delayed { pattern, once, this_turn, program })
            })?
        }
        // (choose-number NAME :by P :max Q)
        "choose-number" => {
            let [name] = pos[..] else { return err(x, "(choose-number NAME :by P :max Q)") };
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let max = named_expr(&named, "max", x, cx, &[Ty::Int])?;
            let bind = cx.bind(atom(name, "name")?, Ty::Int, BindKind::Result);
            Stmt::ChooseNumber { bind, by, max }
        }
        // (choose-random NAME OBJECTS [:count N]): objects chosen at random (701.9b).
        "choose-random" => {
            let [name, set] = pos[..] else { return err(x, "(choose-random NAME OBJECTS [:count N])") };
            let (from, t) = expr(set, cx)?;
            expect(set, t, &[Ty::Objects], "objects")?;
            let count = match named.get("count").copied().flatten() {
                Some(n) => {
                    let (e, t) = expr(n, cx)?;
                    expect(n, t, &[Ty::Int], "a number")?;
                    e
                }
                None => Expr::Int(1),
            };
            let bind = cx.bind(atom(name, "name")?, Ty::Objects, BindKind::Moved);
            Stmt::ChooseRandom { bind, from, count }
        }
        "choose-random-player" => {
            let [name, set] = pos[..] else { return err(x, "(choose-random-player NAME PLAYERS)") };
            let (from, t) = expr(set, cx)?;
            expect(set, t, &[Ty::Players], "players")?;
            let bind = cx.bind(atom(name, "name")?, Ty::Player, BindKind::Result);
            Stmt::ChooseRandomPlayer { bind, from }
        }
        "choose-player" => {
            let [name, set] = pos[..] else { return err(x, "(choose-player NAME PLAYERS :by P)") };
            let (from, t) = expr(set, cx)?;
            expect(set, t, &[Ty::Players], "players")?;
            let by = named_expr(&named, "by", x, cx, &[Ty::Player])?;
            let bind = cx.bind(atom(name, "name")?, Ty::Player, BindKind::Result);
            Stmt::ChoosePlayer { bind, from, by }
        }
        "choose-new-targets" => {
            let [v] = pos[..] else { return err(x, "(choose-new-targets SPELL)") };
            let (e, t) = expr(v, cx)?;
            expect(v, t, &[Ty::Object], "a spell")?;
            Stmt::ChooseNewTargets(e)
        }
        "remember" => {
            let [v] = pos[..] else { return err(x, "(remember VALUE)") };
            let (e, t) = expr(v, cx)?;
            expect(v, t, &[Ty::Int], "a value")?;
            Stmt::Remember(e)
        }
        "effect" => {
            let d = l.get(1).ok_or_else(|| Error { message: "(effect DURATION RULE…)".into(), span: x.span() })?;
            let duration = match (d.atom(), d.head()) {
                (Some(":end-of-turn"), _) => Duration::EndOfTurn,
                (Some(":forever"), _) => Duration::Forever,
                (Some(":until-your-next-turn"), _) => Duration::UntilYourNextTurn,
                (_, Some(":during-next-turn-of")) => {
                    let p = list(d, "(:during-next-turn-of P)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(:during-next-turn-of P)".into(), span: d.span() })?;
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Duration::DuringNextTurnOf(e)
                }
                (_, Some(":through-next-untap-of")) => {
                    let p = list(d, "(:through-next-untap-of P)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(:through-next-untap-of P)".into(), span: d.span() })?;
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Duration::ThroughNextUntapOf(e)
                }
                (_, Some(":next-time")) => Duration::NextTime {
                    this_turn: list(d, "(:next-time)")?[1..].iter().any(|a| a.atom() == Some(":this-turn")),
                },
                (_, Some(":while")) => {
                    let c = list(d, "(:while COND)")?
                        .get(1)
                        .ok_or_else(|| Error { message: "(:while COND)".into(), span: d.span() })?;
                    let (e, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Bool], "a condition")?;
                    Duration::While(e)
                }
                _ => return err(x, "(effect :end-of-turn|:forever|(:next-time [:this-turn])|(:while COND) RULE…)"),
            };
            let rules = l[2..].iter().map(|r| rule(r, cx)).collect::<Result<Vec<_>, _>>()?;
            Stmt::Effect { duration, rules }
        }
        "pay" => {
            let [c] = pos[..] else { return err(x, "(pay (cost …) :by P [:optional])") };
            let cost = cost(c, cx)?;
            Stmt::Pay {
                cost,
                by: named_expr(&named, "by", x, cx, &[Ty::Player])?,
                optional: named.contains_key("optional"),
            }
        }
        _ => Stmt::Verb(verb(head, x, &pos, &named, cx)?),
    };
    named.finish(x)?;
    out.push(s);
    Ok(())
}

fn named_expr(named: &Named, key: &str, at: &Sx, cx: &mut Cx, want: &[Ty]) -> Result<Expr, Error> {
    let v = named
        .get(key)
        .copied()
        .flatten()
        .ok_or_else(|| Error { message: format!(":{key} is required"), span: at.span() })?;
    let (e, t) = expr(v, cx)?;
    expect(v, t, want, &format!("{want:?}"))?;
    Ok(e)
}

fn zone(x: &Sx) -> Result<ZoneName, Error> {
    Ok(match atom(x, "zone")? {
        "library" => ZoneName::Library,
        "hand" => ZoneName::Hand,
        "battlefield" => ZoneName::Battlefield,
        "graveyard" => ZoneName::Graveyard,
        "stack" => ZoneName::Stack,
        "exile" => ZoneName::Exile,
        z => return err(x, format!("unknown zone {z}")),
    })
}

fn verb(head: &str, x: &Sx, pos: &[&Sx], named: &Named, cx: &mut Cx) -> Result<Verb, Error> {
    let objs = |i: usize, cx: &mut Cx| -> Result<Expr, Error> {
        let a = pos.get(i).ok_or_else(|| Error { message: format!("({head} OBJECTS)"), span: x.span() })?;
        let (e, t) = expr(a, cx)?;
        expect(a, t, &[Ty::Object, Ty::Objects], "objects")?;
        Ok(e)
    };
    let typed = |i: usize, want: &[Ty], cx: &mut Cx| -> Result<Expr, Error> {
        let a = pos
            .get(i)
            .ok_or_else(|| Error { message: format!("missing argument {} of {head}", i + 1), span: x.span() })?;
        let (e, t) = expr(a, cx)?;
        expect(a, t, want, &format!("{want:?}"))?;
        Ok(e)
    };
    Ok(match head {
        "move" => {
            let to = zone(
                named
                    .get("to")
                    .copied()
                    .flatten()
                    .ok_or_else(|| Error { message: "(move OBJECTS :to ZONE …)".into(), span: x.span() })?,
            )?;
            // An unknown position is an error, not "top" (a macro binding named like the value
            // once turned `:position bottom` into top silently).
            let place = match named.get("position").copied().flatten() {
                None => Place::Top,
                Some(v) => match v.atom() {
                    Some("top") => Place::Top,
                    Some("bottom") => Place::Bottom,
                    _ => return err(v, ":position top or :position bottom"),
                },
            };
            let under = match named.get("under").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None => None,
            };
            let cause = match named.get("cause").copied().flatten().and_then(Sx::atom) {
                Some("exile") => MoveCause::Exile,
                Some("mill") => MoveCause::Mill,
                _ => MoveCause::Effect,
            };
            Verb::Move { objs: objs(0, cx)?, to, place, tapped: named.contains_key("tapped"), under, cause }
        }
        "destroy" => Verb::Destroy { objs: objs(0, cx)?, regenerate: !named.contains_key("no-regenerate") },
        "remove-damage" => Verb::RemoveDamage(objs(0, cx)?),
        "remove-from-combat" => Verb::RemoveFromCombat(objs(0, cx)?),
        "exile-until" => Verb::ExileUntil(objs(0, cx)?),
        "phase-out" => Verb::PhaseOut(objs(0, cx)?),
        "skip-next-combat" => Verb::SkipNextCombat(typed(0, &[Ty::Player], cx)?),
        "reveal" => Verb::Reveal(objs(0, cx)?),
        "look-at" => Verb::LookAt { who: typed(0, &[Ty::Player], cx)?, objs: objs(1, cx)? },
        "play-free" => Verb::PlayFree(typed(0, &[Ty::Object], cx)?),
        "copy-spell" => Verb::CopySpell {
            spell: typed(0, &[Ty::Object], cx)?,
            by: match named.get("by").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    Some(e)
                }
                None => None,
            },
        },
        "retarget" => Verb::Retarget { spell: typed(0, &[Ty::Object], cx)?, to: typed(1, &[Ty::Object], cx)? },
        "end-turn" => Verb::EndTurn,
        "control-next-turn" => Verb::ControlNextTurn(typed(0, &[Ty::Player], cx)?),
        "flip-coin" => Verb::FlipCoin(typed(0, &[Ty::Player], cx)?),
        // (create-tokens N (token "Name" FIELD…) [:under P])
        "create-tokens" => {
            let def =
                pos.get(1).ok_or_else(|| Error { message: "(create-tokens N (token …))".into(), span: x.span() })?;
            let dl = list(def, "(token \"Name\" …)")?;
            if def.head() != Some("token") {
                return err(def, "(token \"Name\" …)");
            }
            let mut items = dl.to_vec();
            items[0] = Sx::Atom("card".into(), def.span());
            let card = compile_card(&Sx::List(items, def.span()), cx.prelude)?;
            let under = match named.get("under").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    e
                }
                None => Expr::You,
            };
            // :pt (P T): power and toughness given by the effect (111.3), evaluated as it creates.
            let pt = match named.get("pt").copied().flatten() {
                Some(v) => {
                    let l = list(v, ":pt (POWER TOUGHNESS)")?;
                    if l.len() != 2 {
                        return err(v, ":pt (POWER TOUGHNESS)");
                    }
                    let (p, tp) = expr(&l[0], cx)?;
                    expect(&l[0], tp, &[Ty::Int], "a number")?;
                    let (t, tt) = expr(&l[1], cx)?;
                    expect(&l[1], tt, &[Ty::Int], "a number")?;
                    Some((p, t))
                }
                None => None,
            };
            Verb::CreateTokens {
                def: Box::new(card),
                count: typed(0, &[Ty::Int], cx)?,
                under,
                tapped: named.contains_key("tapped"),
                attacking: named.contains_key("attacking"),
                pt,
            }
        }
        // (create-emblem (emblem "Name" ABILITY…) [:under P]) (114.1)
        "create-emblem" => {
            let def =
                pos.first().ok_or_else(|| Error { message: "(create-emblem (emblem …))".into(), span: x.span() })?;
            if def.head() != Some("emblem") {
                return err(def, "(emblem \"Name\" ABILITY…)");
            }
            let mut items = list(def, "(emblem …)")?.to_vec();
            items[0] = Sx::Atom("card".into(), def.span());
            let card = compile_card(&Sx::List(items, def.span()), cx.prelude)?;
            let under = match named.get("under").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    e
                }
                None => Expr::You,
            };
            Verb::CreateEmblem { def: Box::new(card), under }
        }
        // (create-token-copy OBJ [:count N] [:under P]) (707.2, 111.10)
        "create-token-copy" => {
            let under = match named.get("under").copied().flatten() {
                Some(p) => {
                    let (e, t) = expr(p, cx)?;
                    expect(p, t, &[Ty::Player], "a player")?;
                    e
                }
                None => Expr::You,
            };
            let count = match named.get("count").copied().flatten() {
                Some(c) => {
                    let (e, t) = expr(c, cx)?;
                    expect(c, t, &[Ty::Int], "a number")?;
                    e
                }
                None => Expr::Int(1),
            };
            Verb::CreateTokenCopy { of: objs(0, cx)?, count, under }
        }
        // 122.1: on permanents and/or players (poison counters, 122.1f).
        "put-counters" => Verb::PutCounters {
            objs: typed(0, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], cx)?,
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(put-counters OBJS KIND N)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
            n: typed(2, &[Ty::Int], cx)?,
        },
        "double-counters" => Verb::DoubleCounters {
            objs: objs(0, cx)?,
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(double-counters OBJS KIND)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
        },
        "sacrifice" => Verb::Sacrifice(objs(0, cx)?),
        "add-counter-of-each-kind" => {
            Verb::AddCounterOfEachKind(typed(0, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], cx)?)
        }
        "discard" => Verb::Discard(objs(0, cx)?),
        // (counter SPELL [:to exile]) (701.6a)
        "counter" => Verb::Counter(
            typed(0, &[Ty::Object], cx)?,
            match named.get("to").copied().flatten() {
                Some(z) => Some(zone(z)?),
                None => None,
            },
        ),
        // (win-game P) (104.2b)
        "win-game" => Verb::WinGame(typed(0, &[Ty::Player], cx)?),
        // (remove-counters OBJECTS KIND N) (122.8)
        "remove-counters" => Verb::RemoveCounters {
            objs: objs(0, cx)?,
            kind: atom(
                pos.get(1).ok_or_else(|| Error { message: "(remove-counters OBJ KIND N)".into(), span: x.span() })?,
                "counter kind",
            )?
            .to_string(),
            n: typed(2, &[Ty::Int], cx)?,
        },
        "draw" => Verb::Draw { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        "damage" => Verb::Damage {
            source: typed(0, &[Ty::Object], cx)?,
            amount: typed(1, &[Ty::Int], cx)?,
            to: typed(2, &[Ty::Object, Ty::Player, Ty::Target], cx)?,
            unpreventable: named.contains_key("unpreventable"),
        },
        "unattach" => Verb::Unattach(objs(0, cx)?),
        "transform" => Verb::Transform(objs(0, cx)?),
        "turn-face-down" => Verb::TurnFace { objs: objs(0, cx)?, down: true },
        "turn-face-up" => Verb::TurnFace { objs: objs(0, cx)?, down: false },
        // (attach AURA OBJECT-OR-PLAYER)
        "attach" => Verb::Attach { what: typed(0, &[Ty::Object], cx)?, to: typed(1, &[Ty::Object, Ty::Player], cx)? },
        "exile-linked" => Verb::ExileLinked { objs: objs(0, cx)?, face_down: named.contains_key("face-down") },
        "gain-life" => Verb::GainLife { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        "lose-life" => Verb::LoseLife { who: typed(0, &[Ty::Player], cx)?, n: typed(1, &[Ty::Int], cx)? },
        "shuffle" => Verb::Shuffle(typed(0, &[Ty::Player], cx)?),
        "tap" => Verb::Tap(objs(0, cx)?),
        "untap" => Verb::Untap(objs(0, cx)?),
        "add-mana" => {
            let who = typed(0, &[Ty::Player], cx)?;
            let m = pos.get(1).ok_or_else(|| Error { message: "(add-mana P MANA)".into(), span: x.span() })?;
            let mana = match m.head() {
                Some("one-of") => {
                    let mut colors = Vec::new();
                    for c in &list(m, "one-of")?[1..] {
                        colors.push(match atom(c, "color")? {
                            "W" => 0,
                            "U" => 1,
                            "B" => 2,
                            "R" => 3,
                            "G" => 4,
                            _ => return err(c, "W U B R or G"),
                        });
                    }
                    ManaSpec::OneOf(colors)
                }
                // 106.1b: {C} is colorless mana; produced, it's the generic part of the spec.
                Some(_) | None if m.atom().is_some_and(|a| a.contains("{C}")) => {
                    let text = m.atom().unwrap_or("");
                    let c = text.matches("{C}").count() as u32;
                    let rest = text.replace("{C}", "");
                    let mut cost = if rest.is_empty() {
                        tcg_ir::ManaCost::default()
                    } else {
                        tcg_ir::ManaCost::parse(&rest)
                            .ok_or_else(|| Error { message: format!("unsupported mana {text}"), span: m.span() })?
                    };
                    cost.generic += c;
                    ManaSpec::Exactly(cost)
                }
                _ => ManaSpec::Exactly(mana(m)?),
            };
            let times = match named.get("times").copied().flatten() {
                Some(q) => {
                    let (e, t) = expr(q, cx)?;
                    expect(q, t, &[Ty::Int], "a number")?;
                    Some(e)
                }
                None => None,
            };
            let only = match named.get("only").copied().flatten() {
                Some(q) => Some(pred(q, cx)?),
                None => None,
            };
            Verb::AddMana { who, mana, times, only }
        }
        other => return err(x, format!("unknown statement `{other}`")),
    })
}

// ---------------------------------------------------------------------------------------------
// Expressions

fn expr(x: &Sx, cx: &mut Cx) -> Result<(Expr, Ty), Error> {
    if let Some(a) = x.atom() {
        if let Ok(n) = a.parse::<i64>() {
            return Ok((Expr::Int(n), Ty::Int));
        }
        // A mana cost literal ({2}{U}).
        if a.starts_with('{') {
            return Ok((Expr::Mana(mana(x)?), Ty::Mana));
        }
        return match a {
            "this" => Ok((Expr::This, Ty::Object)),
            // 107.3: X, unless a binding named `x` is in scope.
            "x" if cx.lookup("x").is_none() => Ok((Expr::X, Ty::Int)),
            "it" if cx.it.is_some() => Ok((Expr::It, cx.it.expect("it"))),
            "you" => Ok((Expr::You, Ty::Player)),
            "true" => Ok((Expr::Bool(true), Ty::Bool)),
            "false" => Ok((Expr::Bool(false), Ty::Bool)),
            _ => {
                if let Some((b, t)) = cx.lookup(a) {
                    Ok((Expr::Var(b), t))
                } else if let Some(m) = cx.prelude.selectors.get(a).cloned() {
                    selector_call(&m, &[], x, cx)
                } else {
                    err(x, format!("`{a}` is not bound"))
                }
            }
        };
    }
    let l = list(x, "an expression")?;
    let head = x.head().ok_or_else(|| Error { message: "expression".into(), span: x.span() })?;
    if let Some(m) = cx.prelude.selectors.get(head).cloned() {
        return selector_call(&m, &l[1..], x, cx);
    }
    let one = |cx: &mut Cx, want: &[Ty]| -> Result<Expr, Error> {
        let a = l.get(1).ok_or_else(|| Error { message: format!("({head} …)"), span: x.span() })?;
        let (e, t) = expr(a, cx)?;
        expect(a, t, want, &format!("{want:?}"))?;
        Ok(e)
    };
    let b = Box::new;
    Ok(match head {
        "players" => (Expr::Players, Ty::Players),
        "opponents" => {
            let of = if l.len() > 1 { one(cx, &[Ty::Player])? } else { Expr::You };
            (Expr::Opponents(b(of)), Ty::Players)
        }
        // A target that may be a player ("target player or planeswalker"): a player is their own
        // ("creatures controlled by that player or by that planeswalker's controller").
        "controller-of" => (Expr::ControllerOf(b(one(cx, &[Ty::Object, Ty::Target])?)), Ty::Player),
        "owner-of" => (Expr::OwnerOf(b(one(cx, &[Ty::Object])?)), Ty::Player),
        "permanents" => (
            Expr::Objects { zones: vec![ZoneName::Battlefield], owner: None, pred: pred_opt(l.get(1), cx)? },
            Ty::Objects,
        ),
        "spells" => {
            (Expr::Objects { zones: vec![ZoneName::Stack], owner: None, pred: pred_opt(l.get(1), cx)? }, Ty::Objects)
        }
        "cards-in" => {
            let (p, pt) = expr(
                l.get(1).ok_or_else(|| Error { message: "(cards-in P ZONE [PRED])".into(), span: x.span() })?,
                cx,
            )?;
            expect(&l[1], pt, &[Ty::Player, Ty::Players], "players")?;
            let z =
                zone(l.get(2).ok_or_else(|| Error { message: "(cards-in P ZONE [PRED])".into(), span: x.span() })?)?;
            (Expr::Objects { zones: vec![z], owner: Some(b(p)), pred: pred_opt(l.get(3), cx)? }, Ty::Objects)
        }
        // Objects in a zone, every player's (ir-v2 §7.3 `objects`).
        "objects" => {
            let zs = l.get(1).ok_or_else(|| Error { message: "(objects ZONE|any [PRED])".into(), span: x.span() })?;
            // `any`: every zone (a rule that applies "in every zone", e.g. Pithing Needle).
            let zones = if zs.atom() == Some("any") {
                vec![
                    ZoneName::Battlefield,
                    ZoneName::Stack,
                    ZoneName::Hand,
                    ZoneName::Graveyard,
                    ZoneName::Exile,
                    ZoneName::Library,
                ]
            } else {
                vec![zone(zs)?]
            };
            (Expr::Objects { zones, owner: None, pred: pred_opt(l.get(2), cx)? }, Ty::Objects)
        }
        "chosen" => (Expr::Chosen, Ty::Int),
        "linked" => (Expr::Linked, Ty::Objects),
        // (some-player NAME PLAYERS COND), (max-over NAME PLAYERS EXPR)
        // (some-player NAME PLAYERS COND), (max-over NAME SET EXPR), (sum-over NAME SET EXPR)
        "some-player" | "max-over" | "sum-over" => {
            let [_, n, set, body] = l else { return err(x, format!("({head} NAME SET EXPR)")) };
            let (over, t) = expr(set, cx)?;
            let elem = match (head, t) {
                (_, Ty::Players) => Ty::Player,
                ("max-over" | "sum-over", Ty::Objects) => Ty::Object,
                _ => return err(set, "players (or objects for max-over / sum-over)"),
            };
            let kind = if elem == Ty::Object { BindKind::Live } else { BindKind::Result };
            cx.scoped(|cx| {
                let bind = cx.bind(atom(n, "name")?, elem, kind);
                let (e, t) = expr(body, cx)?;
                match head {
                    "some-player" => {
                        expect(body, t, &[Ty::Bool], "a condition")?;
                        Ok((Expr::SomePlayer { bind, over: b(over), cond: b(e) }, Ty::Bool))
                    }
                    "max-over" => {
                        expect(body, t, &[Ty::Int], "a number")?;
                        Ok((Expr::MaxOver { bind, over: b(over), value: b(e) }, Ty::Int))
                    }
                    _ => {
                        expect(body, t, &[Ty::Int], "a number")?;
                        Ok((Expr::SumOver { bind, over: b(over), value: b(e) }, Ty::Int))
                    }
                }
            })?
        }
        "active-player" => (Expr::ActivePlayer, Ty::Player),
        "your-turn" => (Expr::YourTurn, Ty::Bool),
        // 202.1: (mana-cost-of OBJECT)
        "mana-cost-of" => (Expr::ManaCostOf(b(one(cx, &[Ty::Object])?)), Ty::Mana),
        // (can-search P): the players among P who can search libraries (701.23).
        "can-search" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(can-search P)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Player, Ty::Players], "players")?;
            (Expr::CanSearch(b(e)), Ty::Players)
        }
        // (defending-player [ATTACKER]): of this creature, or of the given attacker.
        "defending-player" if l.len() > 1 => (Expr::DefendingPlayerOf(b(one(cx, &[Ty::Object])?)), Ty::Player),
        "defending-player" => (Expr::DefendingPlayer, Ty::Player),
        // (library-until P PRED): from the top of P's library down to the first card matching PRED.
        "library-until" => {
            let p = one(cx, &[Ty::Player])?;
            let q =
                pred(l.get(2).ok_or_else(|| Error { message: "(library-until P PRED)".into(), span: x.span() })?, cx)?;
            (Expr::LibraryUntil(b(p), q), Ty::Objects)
        }
        // (this-turn PATTERN): the number of this turn's events matching a trigger pattern; its
        // names are local to it.
        "this-turn" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(this-turn PATTERN)".into(), span: x.span() })?;
            let p = cx.scoped(|cx| pattern(pat, cx))?;
            (Expr::ThisTurn(Box::new(p)), Ty::Int)
        }
        "last-turn" => {
            let pat = l.get(1).ok_or_else(|| Error { message: "(last-turn PATTERN)".into(), span: x.span() })?;
            let p = cx.scoped(|cx| pattern(pat, cx))?;
            (Expr::LastTurn(Box::new(p)), Ty::Int)
        }
        "attack-target" => (Expr::AttackTarget(b(one(cx, &[Ty::Object])?)), Ty::Target),
        "mana-potential" => (Expr::ManaPotential(b(one(cx, &[Ty::Player])?)), Ty::Int),
        // (during STEP): the current step is STEP.
        "during" => {
            let st = l.get(1).ok_or_else(|| Error { message: "(during STEP)".into(), span: x.span() })?;
            (Expr::During(step_named(st)?), Ty::Bool)
        }
        "dealt-damage-this-turn" => (Expr::DealtDamageThisTurn(b(one(cx, &[Ty::Player, Ty::Players])?)), Ty::Bool),
        "players-or" => {
            let a = l.get(1).ok_or_else(|| Error { message: "(players-or OBJECTS)".into(), span: x.span() })?;
            let (e, t) = expr(a, cx)?;
            expect(a, t, &[Ty::Objects], "objects")?;
            (Expr::PlayersOrObjects { players: true, objects: b(e) }, Ty::Targets)
        }
        "top-of-library" => {
            let (p, pt) = expr(&l[1], cx)?;
            expect(&l[1], pt, &[Ty::Player], "a player")?;
            let (n, nt) =
                expr(l.get(2).ok_or_else(|| Error { message: "(top-of-library P N)".into(), span: x.span() })?, cx)?;
            expect(&l[2], nt, &[Ty::Int], "a number")?;
            (Expr::TopOfLibrary(b(p), b(n)), Ty::Objects)
        }
        // (life-can-change P) (119.8; 701.12a: an exchange with a life total needs it)
        "life-can-change" => (Expr::LifeCanChange(b(one(cx, &[Ty::Player])?)), Ty::Bool),
        // (bottom-of-library P N) (401.2)
        "bottom-of-library" => {
            let (p, pt) = expr(&l[1], cx)?;
            expect(&l[1], pt, &[Ty::Player], "a player")?;
            let (n, nt) =
                expr(l.get(2).ok_or_else(|| Error { message: "(bottom-of-library P N)".into(), span: x.span() })?, cx)?;
            expect(&l[2], nt, &[Ty::Int], "a number")?;
            (Expr::BottomOfLibrary(b(p), b(n)), Ty::Objects)
        }
        "count" => (Expr::Count(b(one(cx, &[Ty::Objects, Ty::Players, Ty::Targets])?)), Ty::Int),
        "power" => (Expr::Power(b(one(cx, &[Ty::Object])?)), Ty::Int),
        "toughness" => (Expr::Toughness(b(one(cx, &[Ty::Object])?)), Ty::Int),
        "mana-value" => (Expr::ManaValue(b(one(cx, &[Ty::Object])?)), Ty::Int),
        "life" => (Expr::Life(b(one(cx, &[Ty::Player])?)), Ty::Int),
        // (exists X): a nonempty set, or a player or object that's there (a target still legal).
        "exists" => {
            (Expr::Exists(b(one(cx, &[Ty::Objects, Ty::Players, Ty::Targets, Ty::Player, Ty::Object])?)), Ty::Bool)
        }
        "enchanted" => (Expr::Enchanted, Ty::Object),
        "enchanted-player" => (Expr::EnchantedPlayer, Ty::Player),
        // The counters of KIND on an object or a player; KIND `any` counts every kind.
        "counters" => {
            let o = one(cx, &[Ty::Object, Ty::Player])?;
            let k = atom(
                l.get(2).ok_or_else(|| Error { message: "(counters OBJ KIND)".into(), span: x.span() })?,
                "counter kind",
            )?;
            (Expr::Counters(b(o), k.to_string()), Ty::Int)
        }
        "new-object" => (Expr::NewObject(b(one(cx, &[Ty::Object])?)), Ty::Object),
        "holds" => {
            let o = one(cx, &[Ty::Object])?;
            let p = pred(l.get(2).ok_or_else(|| Error { message: "(holds OBJECT PRED)".into(), span: x.span() })?, cx)?;
            (Expr::Holds(b(o), p), Ty::Bool)
        }
        "not" => (Expr::Not(b(one(cx, &[Ty::Bool])?)), Ty::Bool),
        // 601.2d: (share TARGETS T)
        "share" => {
            let [_, ts, t] = l else { return err(x, "(share TARGETS T)") };
            let (te, _) = expr(ts, cx)?;
            let Expr::Var(b0) = te else { return err(ts, "a divided target binding") };
            let shares = cx
                .shares
                .iter()
                .find(|p| p.0 == b0)
                .map(|p| p.1)
                .ok_or_else(|| Error { message: "that target slot has no division".into(), span: ts.span() })?;
            let (target, _) = expr(t, cx)?;
            (Expr::Share { shares, target: b(target) }, Ty::Int)
        }
        "+" | "-" | "*" | "/" | "<" | "<=" | "=" | ">=" | ">" => {
            let [_, a, c] = l else { return err(x, format!("({head} A B)")) };
            let (ea, ta) = expr(a, cx)?;
            let (ec, tc) = expr(c, cx)?;
            expect(a, ta, &[Ty::Int], "a number")?;
            expect(c, tc, &[Ty::Int], "a number")?;
            match head {
                "+" => (Expr::Add(b(ea), b(ec)), Ty::Int),
                "-" => (Expr::Sub(b(ea), b(ec)), Ty::Int),
                "*" => (Expr::Mul(b(ea), b(ec)), Ty::Int),
                "/" => (Expr::Div(b(ea), b(ec)), Ty::Int),
                op => (Expr::Compare(cmp(op), b(ea), b(ec)), Ty::Bool),
            }
        }
        "union" => {
            let mut parts = Vec::new();
            for a in &l[1..] {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Objects], "objects")?;
                parts.push(e);
            }
            (Expr::Union(parts), Ty::Objects)
        }
        "and" | "or" => {
            let mut parts = Vec::new();
            for a in &l[1..] {
                let (e, t) = expr(a, cx)?;
                expect(a, t, &[Ty::Bool], "a condition")?;
                parts.push(e);
            }
            (if head == "and" { Expr::And(parts) } else { Expr::Or(parts) }, Ty::Bool)
        }
        other => return err(x, format!("unknown expression `{other}`")),
    })
}

fn selector_call(m: &Macro, args_: &[Sx], at: &Sx, cx: &mut Cx) -> Result<(Expr, Ty), Error> {
    cx.enter(at)?;
    let body = expand(m, args_, at, &mut cx.fresh)?;
    let [e] = &body[..] else { return err(at, "a selector expands to one expression") };
    let r = expr(e, cx);
    cx.depth -= 1;
    r
}

fn cmp(op: &str) -> Cmp {
    match op {
        "<" => Cmp::Lt,
        "<=" => Cmp::Le,
        "=" => Cmp::Eq,
        ">=" => Cmp::Ge,
        _ => Cmp::Gt,
    }
}

fn pred_opt(x: Option<&Sx>, cx: &mut Cx) -> Result<Pred, Error> {
    match x {
        None => Ok(Pred::Any),
        Some(p) => pred(p, cx),
    }
}

/// ir-v2 §7.4
fn pred(x: &Sx, cx: &mut Cx) -> Result<Pred, Error> {
    if let Some(a) = x.atom() {
        return Ok(match a {
            "any" => Pred::Any,
            "tapped" => Pred::Tapped,
            "token" => Pred::Token,
            "transformed" => Pred::Transformed,
            "untapped" => Pred::Untapped,
            "drawn-this-turn" => Pred::DrawnThisTurn,
            "other" => Pred::Other,
            "enchanted" => Pred::Enchanted,
            "spell" => Pred::Spell,
            "attacking" => Pred::Attacking,
            "blocking" => Pred::Blocking,
            "creature" | "land" | "artifact" | "enchantment" | "instant" | "sorcery" | "planeswalker" | "battle" => {
                Pred::Type(CardType::parse(a).expect("known type"))
            }
            _ => return err(x, format!("unknown predicate `{a}`")),
        });
    }
    let l = list(x, "a predicate")?;
    let head = x.head().unwrap_or("");
    let arg = |i: usize| l.get(i).ok_or_else(|| Error { message: format!("({head} …)"), span: x.span() });
    let b = Box::new;
    Ok(match head {
        "type" => Pred::Type(
            CardType::parse(atom(arg(1)?, "type")?)
                .ok_or_else(|| Error { message: "unknown card type".into(), span: x.span() })?,
        ),
        "supertype" => Pred::Supertype(
            Supertype::parse(atom(arg(1)?, "supertype")?)
                .ok_or_else(|| Error { message: "unknown supertype".into(), span: x.span() })?,
        ),
        "subtype" => Pred::Subtype(atom(arg(1)?, "subtype")?.to_lowercase()),
        // 301.5a: attached to OBJ (any of a set).
        "attached-to" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object, Ty::Objects, Ty::Player, Ty::Players], "objects or players")?;
            Pred::AttachedTo(b(e))
        }
        "controlled-by" | "owned-by" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Player, Ty::Players], "players")?;
            if head == "controlled-by" { Pred::ControlledBy(b(e)) } else { Pred::OwnedBy(b(e)) }
        }
        "is" | "same-name-as" => {
            let (e, t) = expr(arg(1)?, cx)?;
            // `is` tests membership: one object, or any of a set.
            expect(arg(1)?, t, &[Ty::Object, Ty::Target, Ty::Objects, Ty::Targets], "an object or a set")?;
            if head == "is" { Pred::Is(b(e)) } else { Pred::SameNameAs(b(e)) }
        }
        "power" | "toughness" | "mana-value" => {
            let op = cmp(atom(arg(1)?, "comparison")?);
            let (e, t) = expr(arg(2)?, cx)?;
            expect(arg(2)?, t, &[Ty::Int], "a number")?;
            match head {
                "power" => Pred::Power(op, b(e)),
                "toughness" => Pred::Toughness(op, b(e)),
                _ => Pred::ManaValue(op, b(e)),
            }
        }
        "and" | "or" => {
            let parts = l[1..].iter().map(|p| pred(p, cx)).collect::<Result<Vec<_>, _>>()?;
            if head == "and" { Pred::And(parts) } else { Pred::Or(parts) }
        }
        "not" => Pred::Not(Box::new(pred(arg(1)?, cx)?)),
        // (counters KIND OP N)
        "counters" => {
            let k = atom(arg(1)?, "counter kind")?.to_string();
            let op = cmp(atom(arg(2)?, "comparison")?);
            let (e, t) = expr(arg(3)?, cx)?;
            expect(arg(3)?, t, &[Ty::Int], "a number")?;
            Pred::Counters(k, op, b(e))
        }
        "has" => {
            let k = atom(arg(1)?, "keyword")?;
            if !cx.prelude.is_keyword(k) {
                return err(x, format!("unknown keyword `{k}`"));
            }
            Pred::Has(k.to_string())
        }
        "color" => Pred::Color(colors(&l[1..2])?[0]),
        "name" => match l.get(1) {
            Some(Sx::Str(n, _)) => Pred::NameIs(n.clone()),
            _ => return err(x, "(name \"Card Name\")"),
        },
        // (targets PRED): a spell or ability that targets an object matching PRED (115.10).
        "targets" => Pred::Targets(Box::new(pred(arg(1)?, cx)?)),
        // (targets-only PRED): exactly one target, an object matching PRED.
        "targets-only" => Pred::TargetsOnly(Box::new(pred(arg(1)?, cx)?)),
        // (could-target SPELL): a legal candidate for one of SPELL's targets (115.1).
        "could-target" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object], "a spell")?;
            Pred::CouldTarget(b(e))
        }
        "shares-type-with" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object, Ty::Objects], "objects")?;
            Pred::SharesTypeWith(b(e))
        }
        "shares-color-with" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Object], "an object")?;
            Pred::SharesColorWith(b(e))
        }
        // (type-value V): has the permanent type V names (110.4).
        "type-value" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Int], "a chosen type")?;
            Pred::TypeValue(b(e))
        }
        "subtype-value" | "dealt-damage-by" => {
            let (e, _) = expr(arg(1)?, cx)?;
            if head == "subtype-value" { Pred::SubtypeValue(b(e)) } else { Pred::DealtDamageBy(b(e)) }
        }
        "in-zone" => Pred::InZone(zone(arg(1)?)?),
        "color-is" | "named" => {
            let (e, t) = expr(arg(1)?, cx)?;
            expect(arg(1)?, t, &[Ty::Int], "a value")?;
            if head == "color-is" { Pred::ColorIs(b(e)) } else { Pred::Named(b(e)) }
        }
        other => return err(x, format!("unknown predicate `{other}`")),
    })
}

/// A step's name (500.1).
fn step_named(st: &Sx) -> Result<StepName, Error> {
    Ok(match atom(st, "step")? {
        "untap" => StepName::Untap,
        "upkeep" => StepName::Upkeep,
        "draw" => StepName::Draw,
        "precombat-main" => StepName::PrecombatMain,
        "beginning-of-combat" => StepName::BeginningOfCombat,
        "declare-attackers" => StepName::DeclareAttackers,
        "declare-blockers" => StepName::DeclareBlockers,
        "combat-damage" => StepName::CombatDamage,
        "end-of-combat" => StepName::EndOfCombat,
        "postcombat-main" => StepName::PostcombatMain,
        "end" => StepName::End,
        "cleanup" => StepName::Cleanup,
        s => return err(st, format!("unknown step {s}")),
    })
}
