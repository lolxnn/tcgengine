//! The card language (arch: language.ir-and-compiler): S-expression surface → IR v2.

mod compile;
pub mod format;
pub mod reader;

pub use format::format;

pub use compile::{Error, Prelude, compile_card, shape_options};
pub use reader::{Comment, Owner, Span, Sx, attach, read, read_with_comments};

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
            // Macro hygiene renames a binding to `name%N` everywhere in its macro: an atom used
            // both as a binding name and as a word (a subtype, a counter kind) would silently
            // become `army%1` (found writing amass). Bindings compile to numbers, so a `%` in any
            // string of the result is that leak.
            Ok(c) if has_renamed_word(&c) => errors.push(Error {
                message: format!(
                    "{}: a word in a prelude macro is also one of its binding names (hygiene renamed it); rename the binding",
                    c.name
                ),
                span: f.span(),
            }),
            Ok(c) => ok.push(c),
            Err(e) => errors.push(e),
        }
    }
    if errors.is_empty() { Ok(ok) } else { Err(errors) }
}

/// Whether a string anywhere in the card holds a `%`. Read from its stable encoding, which reaches
/// every string (`Sink::str`).
fn has_renamed_word(c: &CardDef) -> bool {
    struct Percent(bool);
    impl tcg_base::Sink for Percent {
        fn bytes(&mut self, _: &[u8]) {}
        fn str(&mut self, s: &str) {
            self.0 |= s.contains('%');
        }
    }
    let mut p = Percent(false);
    tcg_base::Canon::canon(c, &mut p);
    p.0
}

/// 1-based line and column of a byte offset, for error messages.
pub fn line_col(src: &str, offset: u32) -> (usize, usize) {
    let before = &src[..(offset as usize).min(src.len())];
    let line = before.matches('\n').count() + 1;
    let col = before.len() - before.rfind('\n').map_or(0, |i| i + 1) + 1;
    (line, col)
}
