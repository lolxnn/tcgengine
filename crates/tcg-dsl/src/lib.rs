//! `tcg-dsl`: the card language front-end (§10). Source → tokens → AST → prelude expansion and
//! name resolution → type check → IR → read-set/listener analysis. The engine's capability gate
//! runs afterwards, in `CardDb::from_ir`.

pub mod ast;
pub mod compile;
pub mod fmt;
pub mod lexer;
pub mod parser;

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

pub fn parse(src: &str) -> Result<ast::File, Error> {
    parser::Parser::new(lexer::lex(src)?).file()
}

/// Reformat source canonically.
pub fn format(src: &str) -> Result<String, Error> {
    Ok(fmt::file(&parse(src)?))
}

/// The standard prelude (named selectors).
pub const PRELUDE: &str = include_str!("../../../cards/prelude.card");

/// Compile labelled sources into one `CardSet`. Selectors from every source (including the
/// prelude if passed) are visible to every card. All errors are reported, not just the first.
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
    for (label, f) in &files {
        let mut errs = Vec::new();
        env.add_file(f, &mut errs);
        errors.extend(errs.into_iter().map(|mut e| {
            e.file = Some(label.to_string());
            e
        }));
    }
    let mut cards = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    for (label, f) in &files {
        for item in &f.items {
            let ast::TopItem::Card(c) = item else { continue };
            if !names.insert(c.name.clone()) {
                let mut e = Error::new(c.span, "duplicate card name");
                e.file = Some(label.to_string());
                e.card = Some(c.name.clone());
                errors.push(e);
                continue;
            }
            match compile::card(&env, c) {
                Ok(def) => cards.push(def),
                Err(mut e) => {
                    e.file = Some(label.to_string());
                    e.card = Some(c.name.clone());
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
