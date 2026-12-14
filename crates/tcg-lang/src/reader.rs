//! S-expression reader (arch: language.compiler.organization): text → generic tree with byte spans. No knowledge of forms.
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
    read_inner(src, None)
}

/// A `;` comment: its text after the `;` (one leading space dropped), and its span (`;` to the end of
/// the line, the newline excluded).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Comment {
    pub text: String,
    pub span: Span,
}

/// The forms and every comment. With the source, the forms' spans and the comments' spans cover every
/// byte that isn't whitespace: nothing of the file is lost (toolchain step 1, `docs/archive/ROADMAP-to-2026-12-01.md`).
pub fn read_with_comments(src: &str) -> Result<(Vec<Sx>, Vec<Comment>), ReadError> {
    let mut comments = Vec::new();
    let forms = read_inner(src, Some(&mut comments))?;
    Ok((forms, comments))
}

/// Where a comment belongs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Owner {
    /// Above (or before, on its line) the form starting at this span: an Oracle sentence leads the
    /// code that says it.
    Leads(Span),
    /// After the last element of the list with this span, before its `)`.
    Trails(Span),
    /// After every form of the file.
    End,
}

/// Each comment's owner: the form that starts at the next token after it, or, when that token is a
/// `)`, the list it closes.
pub fn attach(src: &str, forms: &[Sx], comments: &[Comment]) -> Vec<Owner> {
    fn starting_at(xs: &[Sx], pos: u32) -> Option<Span> {
        for x in xs {
            let s = x.span();
            if s.start == pos {
                return Some(s);
            }
            if s.start < pos && pos < s.end {
                return x.list().and_then(|l| starting_at(l, pos));
            }
        }
        None
    }
    fn closing(xs: &[Sx], pos: u32) -> Option<Span> {
        for x in xs {
            let s = x.span();
            if s.start < pos && pos < s.end {
                return x.list().and_then(|l| closing(l, pos)).or(Some(s));
            }
        }
        None
    }
    let bytes = src.as_bytes();
    comments
        .iter()
        .map(|c| {
            // The next token: past whitespace and other comments.
            let mut pos = c.span.end as usize;
            loop {
                while pos < bytes.len() && matches!(bytes[pos], b' ' | b'\t' | b'\n' | b'\r') {
                    pos += 1;
                }
                if bytes.get(pos) == Some(&b';') {
                    while pos < bytes.len() && bytes[pos] != b'\n' {
                        pos += 1;
                    }
                    continue;
                }
                break;
            }
            match bytes.get(pos) {
                None => Owner::End,
                Some(b')') => closing(forms, pos as u32).map_or(Owner::End, Owner::Trails),
                Some(_) => starting_at(forms, pos as u32).map_or(Owner::End, Owner::Leads),
            }
        })
        .collect()
}

fn read_inner(src: &str, mut comments: Option<&mut Vec<Comment>>) -> Result<Vec<Sx>, ReadError> {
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
                let start = pos;
                while pos < bytes.len() && bytes[pos] != b'\n' {
                    pos += 1;
                }
                if let Some(out) = comments.as_deref_mut() {
                    let text = src[start + 1..pos].trim_end_matches('\r');
                    out.push(Comment {
                        text: text.strip_prefix(' ').unwrap_or(text).to_string(),
                        span: Span { start: start as u32, end: pos as u32 },
                    });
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
    fn comments_lead_the_form_after_them() {
        let src = "; top\n(card \"X\"\n  ; When it enters, draw.\n  (triggered (enters x (is this)) (draw you 1))\n  (pt 1 1) ; trailing\n)\n; end";
        let (forms, comments) = read_with_comments(src).unwrap();
        assert_eq!(
            comments.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(),
            ["top", "When it enters, draw.", "trailing", "end"]
        );
        let owners = attach(src, &forms, &comments);
        assert_eq!(owners[0], Owner::Leads(forms[0].span()));
        let trig = forms[0].list().unwrap()[2].span();
        assert_eq!(owners[1], Owner::Leads(trig));
        assert_eq!(owners[2], Owner::Trails(forms[0].span()));
        assert_eq!(owners[3], Owner::End);
        // `read` gives the same forms.
        assert_eq!(read(src).unwrap(), forms);
    }

    #[test]
    fn errors_have_spans() {
        assert_eq!(read("(a (b)").unwrap_err().span.start, 0);
        assert_eq!(read("a)").unwrap_err().span.start, 1);
        assert!(read(&"(".repeat(200)).is_err());
    }
}
