//! Tokenizer. Comments (`#` or `//` to end of line) are kept as tokens so the formatter can
//! preserve whole-line comments.

use crate::{Error, Span};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tok {
    Str(String),
    Ident(String),
    Int(i64),
    /// A mana/cost symbol such as `{G}`, `{2}` or `{T}`, without braces.
    Sym(String),
    LBrace,
    RBrace,
    LParen,
    RParen,
    Colon,
    Semi,
    Slash,
    Plus,
    Minus,
    /// `—` or `--`
    Dash,
    Amp,
    Pipe,
    Bang,
    Eq,
    Comment(String),
}

#[derive(Clone, Debug)]
pub struct Token {
    pub tok: Tok,
    pub span: Span,
    /// The source has a blank line between this token and the previous one.
    pub blank_before: bool,
}

pub fn lex(src: &str) -> Result<Vec<Token>, Error> {
    let chars: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let (mut i, mut line, mut col) = (0usize, 1u32, 1u32);
    let mut last_line: Option<u32> = None;
    macro_rules! adv {
        () => {{
            if chars[i] == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
            i += 1;
        }};
    }
    while i < chars.len() {
        let c = chars[i];
        let span = Span { line, col };
        if c.is_whitespace() {
            adv!();
            continue;
        }
        let blank_before = last_line.is_some_and(|l| span.line > l + 1);
        last_line = Some(span.line);
        let push = |out: &mut Vec<Token>, tok| out.push(Token { tok, span, blank_before });
        if c == '#' || (c == '/' && chars.get(i + 1) == Some(&'/')) {
            let start = i;
            while i < chars.len() && chars[i] != '\n' {
                adv!();
            }
            push(&mut out, Tok::Comment(chars[start..i].iter().collect::<String>().trim_end().to_string()));
            continue;
        }
        if c == '"' {
            adv!();
            let start = i;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\n' {
                    return Err(Error::new(span, "unterminated string"));
                }
                adv!();
            }
            if i >= chars.len() {
                return Err(Error::new(span, "unterminated string"));
            }
            let s: String = chars[start..i].iter().collect();
            adv!();
            push(&mut out, Tok::Str(s));
            continue;
        }
        if c == '{' {
            // A symbol if the brace encloses only symbol characters.
            let mut j = i + 1;
            while j < chars.len() && (chars[j].is_ascii_alphanumeric() || chars[j] == '/') {
                j += 1;
            }
            if j > i + 1 && chars.get(j) == Some(&'}') {
                let s: String = chars[i + 1..j].iter().collect();
                while i <= j {
                    adv!();
                }
                push(&mut out, Tok::Sym(s));
                continue;
            }
            adv!();
            push(&mut out, Tok::LBrace);
            continue;
        }
        if c.is_ascii_digit() {
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                adv!();
            }
            let s: String = chars[start..i].iter().collect();
            let n = s.parse::<i64>().map_err(|_| Error::new(span, "number too large"))?;
            push(&mut out, Tok::Int(n));
            continue;
        }
        if c.is_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '\'') {
                adv!();
            }
            push(&mut out, Tok::Ident(chars[start..i].iter().collect()));
            continue;
        }
        let tok = match c {
            '}' => Tok::RBrace,
            '(' => Tok::LParen,
            ')' => Tok::RParen,
            ':' => Tok::Colon,
            ';' => Tok::Semi,
            '/' => Tok::Slash,
            '+' => Tok::Plus,
            '—' => Tok::Dash,
            '-' if chars.get(i + 1) == Some(&'-') => {
                adv!();
                Tok::Dash
            }
            '-' => Tok::Minus,
            '&' => Tok::Amp,
            '|' => Tok::Pipe,
            '!' => Tok::Bang,
            '=' => Tok::Eq,
            _ => return Err(Error::new(span, format!("unexpected character {c:?}"))),
        };
        adv!();
        push(&mut out, tok);
    }
    Ok(out)
}
