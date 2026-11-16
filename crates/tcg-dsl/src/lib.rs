//! `tcg-dsl`: the card language front-end (§10). Cards are S-expressions, chosen to be trivial to
//! parse and completely regular for an LLM to write; see `docs/card-authoring.md`.
//!
//! Pipeline: source → S-expressions (with spans) → prelude expansion and name resolution → type
//! check → IR → read-set/listener analysis. The engine's capability gate runs afterwards, in
//! `CardDb::from_ir`.

pub mod compile;
pub mod sexpr;

use tcg_ir::CardSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Span {
    pub line: u32,
    pub col: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    pub span: Span,
    pub msg: String,
    /// Source file label, if known.
    pub file: Option<String>,
    pub card: Option<String>,
}

impl Error {
    pub fn new(span: Span, msg: impl Into<String>) -> Error {
        Error { span, msg: msg.into(), file: None, card: None }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if let Some(file) = &self.file {
            write!(f, "{file}:")?;
        }
        write!(f, "{}:{}: ", self.span.line, self.span.col)?;
        if let Some(c) = &self.card {
            write!(f, "in \"{c}\": ")?;
        }
        f.write_str(&self.msg)
    }
}

impl std::error::Error for Error {}

/// Read source into top-level forms.
pub fn parse(src: &str) -> Result<Vec<sexpr::Node>, Error> {
    sexpr::read(src)
}

/// Reformat source canonically (comments are preserved).
pub fn format(src: &str) -> Result<String, Error> {
    Ok(sexpr::print(&parse(src)?))
}

/// The standard prelude (named selectors).
pub const PRELUDE: &str = include_str!("../../../cards/prelude.card");

/// Compile labelled sources into one `CardSet`. Selectors from every source are visible to every
/// card. All errors are reported, not just the first.
pub fn compile(sources: &[(&str, &str)]) -> Result<CardSet, Vec<Error>> {
    let mut errors = Vec::new();
    let mut files = Vec::new();
    for (label, src) in sources {
        match parse(src) {
            Ok(f) => files.push((*label, f)),
            Err(mut e) => {
                e.file = Some(label.to_string());
                errors.push(e);
            }
        }
    }
    let mut env = compile::Env::default();
    for (label, forms) in &files {
        let mut errs = Vec::new();
        env.add_forms(forms, &mut errs);
        errors.extend(errs.into_iter().map(|mut e| {
            e.file = Some(label.to_string());
            e
        }));
    }
    let mut cards: Vec<tcg_ir::CardDef> = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    let mut oracle_ids = std::collections::BTreeMap::new();
    for (label, forms) in &files {
        for form in forms {
            match form.head() {
                Some("card") => {}
                Some("selector") => continue,
                _ if matches!(form, sexpr::Node::Comment(..)) => continue,
                _ => {
                    let mut e = Error::new(form.span(), "expected (card ...) or (selector ...)");
                    e.file = Some(label.to_string());
                    errors.push(e);
                    continue;
                }
            }
            let name = match form.items().and_then(|i| i.get(1).cloned().cloned()) {
                Some(sexpr::Node::Str(s, _)) => Some(s),
                _ => None,
            };
            if let Some(n) = &name
                && !names.insert(n.clone())
            {
                let mut e = Error::new(form.span(), "duplicate card name");
                e.file = Some(label.to_string());
                e.card = name.clone();
                errors.push(e);
                continue;
            }
            match compile::card(&env, form) {
                Ok(def) => {
                    if let Some(id) = &def.oracle_id
                        && let Some(prev) = oracle_ids.insert(id.clone(), def.name.clone())
                    {
                        let mut e = Error::new(form.span(), format!("oracle-id {id} is already used by \"{prev}\""));
                        e.file = Some(label.to_string());
                        e.card = Some(def.name.clone());
                        errors.push(e);
                    }
                    cards.push(def)
                }
                Err(mut e) => {
                    e.file = Some(label.to_string());
                    e.card = name;
                    errors.push(e);
                }
            }
        }
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut set = CardSet::new(cards);
    tcg_ir::analysis::finalize(&mut set);
    Ok(set)
}

/// Compile with the standard prelude.
pub fn compile_with_prelude(sources: &[(&str, &str)]) -> Result<CardSet, Vec<Error>> {
    let mut all = vec![("prelude.card", PRELUDE)];
    all.extend_from_slice(sources);
    compile(&all)
}
