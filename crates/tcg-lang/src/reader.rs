//! S-expression reader (ir-v2 §2): text → generic tree with byte spans. No knowledge of forms.
//!
//! Atoms: symbols, `:keywords`, integers, strings in double quotes, and mana literals: a run of
//! `{…}` groups (`{2}{G}{G}`) is one atom. Comments run from `;` to the end of the line.

use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Sx {
    /// A symbol, `:keyword`, integer or mana literal, as written.
    Atom(String, Span),
    Str(String, Span),
    List(Vec<Sx>, Span),
}

impl Sx {
    pub fn span(&self) -> Span {
        match self {
            Sx::Atom(_, s) | Sx::Str(_, s) | Sx::List(_, s) => *s,
        }
    }
    pub fn atom(&self) -> Option<&str> {
        match self {
            Sx::Atom(a, _) => Some(a),
            _ => None,
        }
    }
    pub fn list(&self) -> Option<&[Sx]> {
        match self {
            Sx::List(items, _) => Some(items),
            _ => None,
        }
    }
    /// The head symbol of a list form.
    pub fn head(&self) -> Option<&str> {
        self.list().and_then(|l| l.first()).and_then(Sx::atom)
    }
}

impl fmt::Display for Sx {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Sx::Atom(a, _) => write!(f, "{a}"),
            Sx::Str(s, _) => write!(f, "{s:?}"),
            Sx::List(items, _) => {
                write!(f, "(")?;
                for (i, x) in items.iter().enumerate() {
                    if i > 0 {
                        write!(f, " ")?;
                    }
                    write!(f, "{x}")?;
                }
                write!(f, ")")
            }
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ReadError {
    pub message: String,
    pub span: Span,
}

/// Deepest nesting accepted; deeper input is rejected, not a stack overflow.
const MAX_DEPTH: usize = 128;

pub fn read(src: &str) -> Result<Vec<Sx>, ReadError> {
    let bytes = src.as_bytes();
    let mut pos = 0usize;
    let mut stack: Vec<(Vec<Sx>, u32)> = Vec::new();
    let mut top: Vec<Sx> = Vec::new();
    let err = |message: &str, start: usize, end: usize| ReadError {
        message: message.into(),
        span: Span { start: start as u32, end: end as u32 },
    };
    while pos < bytes.len() {
        let c = bytes[pos];
        match c {
            b' ' | b'\t' | b'\n' | b'\r' => pos += 1,
            b';' => {
                while pos < bytes.len() && bytes[pos] != b'\n' {
                    pos += 1;
                }
            }
            b'(' => {
                if stack.len() >= MAX_DEPTH {
                    return Err(err("nesting too deep", pos, pos + 1));
                }
                stack.push((Vec::new(), pos as u32));
                pos += 1;
            }
            b')' => {
                let Some((items, start)) = stack.pop() else { return Err(err("unbalanced ')'", pos, pos + 1)) };
                pos += 1;
                let list = Sx::List(items, Span { start, end: pos as u32 });
                match stack.last_mut() {
                    Some((parent, _)) => parent.push(list),
                    None => top.push(list),
                }
            }
            b'"' => {
                let start = pos;
                pos += 1;
                let mut s = String::new();
                loop {
                    match bytes.get(pos) {
                        None => return Err(err("unterminated string", start, pos)),
                        Some(b'"') => {
                            pos += 1;
                            break;
                        }
                        Some(b'\\') if bytes.get(pos + 1).is_some() => {
                            s.push(bytes[pos + 1] as char);
                            pos += 2;
                        }
                        Some(_) => {
                            let ch = src[pos..].chars().next().expect("char");
                            s.push(ch);
                            pos += ch.len_utf8();
                        }
                    }
                }
                let atom = Sx::Str(s, Span { start: start as u32, end: pos as u32 });
                match stack.last_mut() {
                    Some((parent, _)) => parent.push(atom),
                    None => top.push(atom),
                }
            }
            _ => {
                let start = pos;
                while pos < bytes.len()
                    && !matches!(bytes[pos], b' ' | b'\t' | b'\n' | b'\r' | b'(' | b')' | b'"' | b';')
                {
                    pos += 1;
                }
                let atom = Sx::Atom(src[start..pos].to_string(), Span { start: start as u32, end: pos as u32 });
                match stack.last_mut() {
                    Some((parent, _)) => parent.push(atom),
                    None => top.push(atom),
                }
            }
        }
    }
    if let Some((_, start)) = stack.last() {
        return Err(err("unclosed '('", *start as usize, *start as usize + 1));
    }
    Ok(top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_forms_atoms_strings_mana() {
        let t =
            read("(card \"Shock\" (cost {R}) ; comment\n (spell (target t any-target) (damage this 2 t)))").unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].head(), Some("card"));
        assert_eq!(t[0].to_string(), "(card \"Shock\" (cost {R}) (spell (target t any-target) (damage this 2 t)))");
        let mana = &t[0].list().unwrap()[2].list().unwrap()[1];
        assert_eq!(mana.atom(), Some("{R}"));
    }

    #[test]
    fn errors_have_spans() {
        assert_eq!(read("(a (b)").unwrap_err().span.start, 0);
        assert_eq!(read("a)").unwrap_err().span.start, 1);
        assert!(read(&"(".repeat(200)).is_err());
    }
}
