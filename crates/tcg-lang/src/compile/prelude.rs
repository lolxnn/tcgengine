//! The prelude (arch: language.prelude): macros (defverb, defselector, defkeyword), their expansion with
//! hygiene, and the checks on them (no cycles, known parameters).

use super::*;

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
                        Some("pred") => Ty::Pred,
                        Some("cost") => Ty::Cost,
                        _ => return err(pdef, "(PARAM TYPE), TYPE: mana int object objects player pred cost"),
                    };
                    params.push((pn.unwrap_or("").to_string(), ty));
                    if !KERNEL_READS_ARGS.contains(&name) {
                        unmentioned(pn.unwrap_or(""), &items[3..], pdef, name)?;
                    }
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
            for (param, at) in params.iter().zip(items[2].list().unwrap_or(&[])) {
                unmentioned(param, &items[3..], at, name)?;
            }
            let m = Macro { params, body: items[3..].to_vec() };
            let table = if kind == "defverb" { &mut p.verbs } else { &mut p.selectors };
            if table.insert(name.to_string(), m).is_some() {
                return err(&items[1], format!("{name} defined twice"));
            }
        }
        p.check_acyclic()?;
        Ok(p)
    }

    /// Compile every `defkeyword` to its abilities (arch: language.prelude.keywords: expanded when the projection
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

    /// The corpus version (master plan step 4, amendment 2: derived, not numbered): 64 bits of the
    /// stable hash (`tcg_ir::stable::hash64`) of the prelude's definitions as parsed trees (names,
    /// parameters, bodies; comments and layout are not in the tree), the keywords' compiled
    /// abilities in normal form, and every form's signature as parsed from its shape (what it takes,
    /// not the words of its doc line). `tcg fmt` changes none of them.
    pub fn version(&self) -> Result<u64, Error> {
        use tcg_base::{Canon, Sink};
        fn sx<S: Sink>(x: &Sx, s: &mut S) {
            match x {
                Sx::Atom(a, _) => {
                    s.u8(0);
                    a.canon(s);
                }
                Sx::Str(t, _) => {
                    s.u8(1);
                    t.canon(s);
                }
                Sx::List(items, _) => {
                    s.u8(2);
                    s.len(items.len());
                    items.iter().for_each(|i| sx(i, s));
                }
            }
        }
        fn macros<S: Sink>(table: &HashMap<String, Macro>, s: &mut S) {
            let mut names: Vec<&String> = table.keys().collect();
            names.sort();
            s.len(names.len());
            for n in names {
                let m = &table[n];
                n.canon(s);
                m.params.canon(s);
                s.len(m.body.len());
                m.body.iter().for_each(|b| sx(b, s));
            }
        }
        let mut h = tcg_base::SipHasher128::default();
        macros(&self.verbs, &mut h);
        macros(&self.selectors, &mut h);
        let mut forms: Vec<&KeywordForm> = self.keyword_forms.iter().collect();
        forms.sort_by(|a, b| a.0.cmp(&b.0));
        h.len(forms.len());
        for (name, params, body) in forms {
            name.canon(&mut h);
            h.len(params.len());
            for (p, ty) in params {
                p.canon(&mut h);
                // A fieldless enum: its `Debug` text is its variant's name.
                format!("{ty:?}").canon(&mut h);
            }
            h.len(body.len());
            body.iter().for_each(|b| sx(b, &mut h));
        }
        let keywords: Vec<(String, Vec<Ability>)> =
            self.keywords()?.into_iter().map(|(k, a)| (k, a.iter().map(tcg_ir::normal::ability).collect())).collect();
        keywords.canon(&mut h);
        super::signature::canon(&mut h);
        let b = h.finish().0;
        Ok(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    pub fn is_keyword(&self, name: &str) -> bool {
        self.keyword_forms.iter().any(|(n, ..)| n == name) || INTRINSIC.contains(&name)
    }

    /// A keyword's parameter types (none for an intrinsic one).
    pub(super) fn keyword_params(&self, name: &str) -> Vec<Ty> {
        self.keyword_forms
            .iter()
            .find(|(n, ..)| n == name)
            .map_or(Vec::new(), |(_, p, _)| p.iter().map(|x| x.1).collect())
    }

    /// Whether a keyword's `i`th parameter is a cost used only as the whole cost of its activated abilities
    /// (`(activated (cost (given c)) …)`, reconfigure): there "pay A or B" may be its argument (`one-of`,
    /// 601.2b), which `(given c)` spells into the activation cost; anywhere else (ward's "unless pays") not.
    pub(super) fn keyword_cost_activated_only(&self, name: &str, i: usize) -> bool {
        fn mentions(x: &Sx, p: &str) -> usize {
            match x {
                Sx::Atom(a, _) => usize::from(a == p),
                Sx::Str(..) => 0,
                Sx::List(items, _) => items.iter().map(|i| mentions(i, p)).sum(),
            }
        }
        fn activated_given(x: &Sx, p: &str) -> usize {
            let Sx::List(items, _) = x else { return 0 };
            let whole = x.head() == Some("activated")
                && items.get(1).and_then(|c| c.list()).is_some_and(|c| {
                    c.len() == 2
                        && c[0].atom() == Some("cost")
                        && c[1]
                            .list()
                            .is_some_and(|g| g.len() == 2 && g[0].atom() == Some("given") && g[1].atom() == Some(p))
                });
            usize::from(whole) + items.iter().map(|i| activated_given(i, p)).sum::<usize>()
        }
        let Some((_, params, body)) = self.keyword_forms.iter().find(|(n, ..)| n == name) else { return false };
        let Some((p, Ty::Cost)) = params.get(i) else { return false };
        let uses: usize = body.iter().map(|b| mentions(b, p)).sum();
        uses > 0 && uses == body.iter().map(|b| activated_given(b, p)).sum::<usize>()
    }

    /// R5: the prelude's call graph is acyclic.
    pub(super) fn check_acyclic(&self) -> Result<(), Error> {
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

/// A definition's parameter its body never mentions (MASTER_PLAN step 1c): the argument a card passes is
/// dropped without a word, so the card compiles and means less than it says ("each player" taken and
/// ignored). Every parameter appears in the body; a body that passes it to another definition is held to
/// the same rule there. A keyword whose arguments a kernel procedure reads is listed in
/// `KERNEL_READS_ARGS` with where they're read; any other keyword is held to the rule.
fn unmentioned(param: &str, body: &[Sx], at: &Sx, def: &str) -> Result<(), Error> {
    fn mentions(x: &Sx, param: &str) -> bool {
        match x {
            Sx::Atom(a, _) => a == param,
            Sx::List(items, _) => items.iter().any(|i| mentions(i, param)),
            Sx::Str(..) => false,
        }
    }
    if body.iter().any(|b| mentions(b, param)) {
        Ok(())
    } else {
        err(at, format!("`{param}` is a parameter of {def} its body never uses: a card's argument would be dropped"))
    }
}

pub(super) fn expand(m: &Macro, args: &[Sx], at: &Sx, fresh: &mut u32, prelude: &Prelude) -> Result<Vec<Sx>, Error> {
    // A last parameter `&rest` takes the remaining arguments and is spliced where it appears. A
    // definition with several `&` parameters (`(p &first &second)`) takes one list per `&`
    // parameter instead, and splices its items: two statement lists, `(verb p (A…) (B…))`.
    let splices = m.params.iter().filter(|p| p.starts_with('&')).count();
    let variadic = splices == 1 && m.params.last().is_some_and(|p| p.starts_with('&'));
    let fixed = m.params.len() - usize::from(variadic);
    if splices > 1 {
        for (p, a) in m.params.iter().zip(args) {
            if p.starts_with('&') && a.list().is_none() {
                return err(a, format!("`{p}` takes a list of statements: ({p}…)"));
            }
        }
    }
    if args.len() < fixed || (!variadic && args.len() != fixed) {
        return err(
            at,
            format!("expected {}{} arguments, found {}", fixed, if variadic { "+" } else { "" }, args.len()),
        );
    }
    // Rename names the template binds, so they can't capture the caller's names.
    let mut renames: HashMap<String, String> = HashMap::new();
    fn binders(x: &Sx, params: &[String], out: &mut HashMap<String, String>, fresh: &mut u32, prelude: &Prelude) {
        if let Sx::List(items, _) = x {
            if let (Some(h), Some(Sx::Atom(n, _))) = (items.first().and_then(Sx::atom), items.get(1))
                && super::signature::binds_name(h, prelude)
                && n != "_"
                && !params.contains(n)
                && !out.contains_key(n)
            {
                *fresh += 1;
                out.insert(n.clone(), format!("{n}%{fresh}"));
            }
            items.iter().for_each(|i| binders(i, params, out, fresh, prelude));
        }
    }
    m.body.iter().for_each(|b| binders(b, &m.params, &mut renames, fresh, prelude));
    fn subst(x: &Sx, m: &Macro, args: &[Sx], fixed: usize, renames: &HashMap<String, String>) -> Vec<Sx> {
        match x {
            Sx::Atom(a, s) => {
                let at = m.params.iter().position(|p| p == a);
                if a.starts_with('&') && fixed < m.params.len() && m.params.last() == Some(a) {
                    args[fixed..].to_vec()
                } else if let Some(i) = at.filter(|_| a.starts_with('&')) {
                    args[i].list().map(<[Sx]>::to_vec).unwrap_or_default()
                } else if let Some(i) = at {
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
