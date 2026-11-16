//! S-expression reader and canonical printer.
//!
//! The card language is plain S-expressions: atoms are symbols, integers (with optional sign),
//! strings, and mana/cost symbol runs such as `{1}{G}` or `{T}`. `;` starts a comment that runs to
//! the end of the line; comments are kept as nodes so the formatter preserves them.

use crate::{Error, Span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Node {
    Sym(String, Span),
    Int(i64, Span),
    Str(String, Span),
    /// A run of `{...}` symbols, without the braces: `{1}{G}` → `["1", "G"]`.
    Mana(Vec<String>, Span),
    List(Vec<Node>, Span),
    Comment(String, Span),
}

impl Node {
    pub fn span(&self) -> Span {
        match self {
            Node::Sym(_, s)
            | Node::Int(_, s)
            | Node::Str(_, s)
            | Node::Mana(_, s)
            | Node::List(_, s)
            | Node::Comment(_, s) => *s,
        }
    }
    pub fn sym(&self) -> Option<&str> {
        match self {
            Node::Sym(s, _) => Some(s),
            _ => None,
        }
    }
    /// The list's items without comments.
    pub fn items(&self) -> Option<Vec<&Node>> {
        match self {
            Node::List(v, _) => Some(v.iter().filter(|n| !matches!(n, Node::Comment(..))).collect()),
            _ => None,
        }
    }
    /// Head symbol of a list.
    pub fn head(&self) -> Option<&str> {
        self.items()?.first()?.sym()
    }
}

/// Nesting limit, so hostile input can't overflow the stack.
const MAX_DEPTH: usize = 128;

pub fn read(src: &str) -> Result<Vec<Node>, Error> {
    let chars: Vec<char> = src.chars().collect();
    let mut r = Reader { c: chars, i: 0, line: 1, col: 1 };
    let mut out = Vec::new();
    loop {
        r.skip_ws();
        if r.i >= r.c.len() {
            return Ok(out);
        }
        out.push(r.node(0)?);
    }
}

struct Reader {
    c: Vec<char>,
    i: usize,
    line: u32,
    col: u32,
}

impl Reader {
    fn span(&self) -> Span {
        Span { line: self.line, col: self.col }
    }
    fn peek(&self) -> Option<char> {
        self.c.get(self.i).copied()
    }
    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.i += 1;
        if ch == '\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(ch)
    }
    fn skip_ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }
    fn node(&mut self, depth: usize) -> Result<Node, Error> {
        let span = self.span();
        if depth > MAX_DEPTH {
            return Err(Error::new(span, "nested too deeply"));
        }
        match self.peek() {
            None => Err(Error::new(span, "unexpected end of input")),
            Some(';') => {
                let mut s = String::new();
                while let Some(ch) = self.peek() {
                    if ch == '\n' {
                        break;
                    }
                    s.push(ch);
                    self.bump();
                }
                Ok(Node::Comment(s.trim_end().to_string(), span))
            }
            Some('(') => {
                self.bump();
                let mut v = Vec::new();
                loop {
                    self.skip_ws();
                    match self.peek() {
                        None => return Err(Error::new(span, "unclosed `(`")),
                        Some(')') => {
                            self.bump();
                            return Ok(Node::List(v, span));
                        }
                        _ => v.push(self.node(depth + 1)?),
                    }
                }
            }
            Some(')') => Err(Error::new(span, "unexpected `)`")),
            Some('"') => {
                self.bump();
                let mut s = String::new();
                loop {
                    match self.bump() {
                        None | Some('\n') => return Err(Error::new(span, "unterminated string")),
                        Some('"') => return Ok(Node::Str(s, span)),
                        Some('\\') => match self.bump() {
                            Some(ch @ ('"' | '\\')) => s.push(ch),
                            _ => return Err(Error::new(span, "bad escape in string")),
                        },
                        Some(ch) => s.push(ch),
                    }
                }
            }
            Some('{') => {
                let mut syms = Vec::new();
                while self.peek() == Some('{') {
                    self.bump();
                    let mut s = String::new();
                    loop {
                        match self.bump() {
                            Some('}') => break,
                            Some(ch) if ch.is_ascii_alphanumeric() || ch == '/' => s.push(ch),
                            _ => return Err(Error::new(span, "bad mana symbol")),
                        }
                    }
                    if s.is_empty() {
                        return Err(Error::new(span, "empty mana symbol"));
                    }
                    syms.push(s);
                }
                Ok(Node::Mana(syms, span))
            }
            Some(_) => {
                let mut s = String::new();
                while let Some(ch) = self.peek() {
                    if ch.is_whitespace() || "();\"{}".contains(ch) {
                        break;
                    }
                    s.push(ch);
                    self.bump();
                }
                if s.is_empty() {
                    // e.g. a stray `}`: must consume or report, never loop.
                    return Err(Error::new(span, format!("unexpected `{}`", self.peek().unwrap_or(' '))));
                }
                let looks_numeric = s.trim_start_matches(['+', '-']).chars().next().is_some_and(|c| c.is_ascii_digit());
                if looks_numeric {
                    let n = s
                        .trim_start_matches('+')
                        .parse::<i64>()
                        .map_err(|_| Error::new(span, format!("bad number `{s}`")))?;
                    Ok(Node::Int(n, span))
                } else {
                    Ok(Node::Sym(s, span))
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Canonical printer

const WIDTH: usize = 100;

fn atom(n: &Node) -> Option<String> {
    Some(match n {
        Node::Sym(s, _) => s.clone(),
        Node::Int(i, _) => i.to_string(),
        Node::Str(s, _) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
        Node::Mana(v, _) => v.iter().map(|x| format!("{{{x}}}")).collect(),
        _ => return None,
    })
}

fn has_comment(n: &Node) -> bool {
    match n {
        Node::Comment(..) => true,
        Node::List(v, _) => v.iter().any(has_comment),
        _ => false,
    }
}

/// Single-line rendering, if the node contains no comments.
fn flat(n: &Node) -> Option<String> {
    if let Some(a) = atom(n) {
        return Some(a);
    }
    match n {
        Node::List(v, _) if !has_comment(n) => {
            Some(format!("({})", v.iter().map(flat).collect::<Option<Vec<_>>>()?.join(" ")))
        }
        _ => None,
    }
}

fn pretty(n: &Node, indent: usize, out: &mut String) {
    if let Some(f) = flat(n).filter(|f| indent + f.chars().count() <= WIDTH) {
        out.push_str(&f);
        return;
    }
    match n {
        Node::Comment(c, _) => out.push_str(c),
        Node::List(v, _) => {
            // `(head first-arg` on the opening line, the rest one per line.
            out.push('(');
            let mut it = v.iter().peekable();
            let mut on_head_line = 0;
            while let Some(x) = it.peek() {
                if on_head_line >= 2 || matches!(x, Node::Comment(..) | Node::List(..)) {
                    break;
                }
                if on_head_line > 0 {
                    out.push(' ');
                }
                pretty(x, indent + 1, out);
                it.next();
                on_head_line += 1;
            }
            for x in it {
                out.push('\n');
                out.push_str(&" ".repeat(indent + 2));
                pretty(x, indent + 2, out);
            }
            out.push(')');
        }
        other => out.push_str(&atom(other).unwrap_or_default()),
    }
}

/// Canonical text for a sequence of top-level forms. Top-level forms are separated by a blank
/// line, except that consecutive comments stay together with the form they precede.
pub fn print(nodes: &[Node]) -> String {
    let mut out = String::new();
    let mut prev_comment = false;
    for (i, n) in nodes.iter().enumerate() {
        if i > 0 && !prev_comment {
            out.push('\n');
        }
        pretty(n, 0, &mut out);
        out.push('\n');
        prev_comment = matches!(n, Node::Comment(..));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_atoms_and_lists() {
        let v = read("(card \"A\" (cost {1}{G}) (pt 2 -1) +3) ; hi").unwrap();
        assert_eq!(v.len(), 2);
        let items = v[0].items().unwrap();
        assert_eq!(items[0].sym(), Some("card"));
        assert!(matches!(items[2].items().unwrap()[1], Node::Mana(m, _) if m == &["1", "G"]));
        assert!(matches!(items[3].items().unwrap()[2], Node::Int(-1, _)));
        assert!(matches!(items[4], Node::Int(3, _)));
        assert!(matches!(v[1], Node::Comment(..)));
    }

    #[test]
    fn errors() {
        assert!(read("(a").is_err());
        assert!(read(")").is_err());
        assert!(read("\"x").is_err());
        assert!(read("{}").is_err());
        assert!(read("}").is_err());
        assert!(read("(a })").is_err());
        assert!(read(&"(".repeat(1000)).unwrap_err().msg.contains("deeply"));
    }

    #[test]
    fn print_round_trips() {
        let src = "; c\n(card \"A\" (cost {1}{G}) (types creature) (spell (target t any) (deal 3 t)))\n";
        let once = print(&read(src).unwrap());
        assert_eq!(print(&read(&once).unwrap()), once);
    }
}
