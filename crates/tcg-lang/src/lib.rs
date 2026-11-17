//! The card language (`docs/architectures/ir-v2.md`): S-expression surface → IR v2.

mod compile;
pub mod reader;

pub use compile::{Error, Prelude, compile_card};
pub use reader::{Span, Sx, read};

use tcg_ir::CardDef;

/// Parse the prelude source (`cards/prelude.card`).
pub fn load_prelude(src: &str) -> Result<Prelude, Error> {
    let forms = read(src).map_err(|e| Error { message: e.message, span: e.span })?;
    Prelude::parse(&forms)
}

/// Compile every `(card …)` form in a source file. Errors are collected per card.
pub fn compile_source(src: &str, prelude: &Prelude) -> Result<Vec<CardDef>, Vec<Error>> {
    let forms = read(src).map_err(|e| vec![Error { message: e.message, span: e.span }])?;
    let (mut ok, mut errors) = (Vec::new(), Vec::new());
    for f in &forms {
        match compile_card(f, prelude) {
            Ok(c) => ok.push(c),
            Err(e) => errors.push(e),
        }
    }
    if errors.is_empty() { Ok(ok) } else { Err(errors) }
}

/// 1-based line and column of a byte offset, for error messages.
pub fn line_col(src: &str, offset: u32) -> (usize, usize) {
    let before = &src[..(offset as usize).min(src.len())];
    let line = before.matches('\n').count() + 1;
    let col = before.len() - before.rfind('\n').map_or(0, |i| i + 1) + 1;
    (line, col)
}
