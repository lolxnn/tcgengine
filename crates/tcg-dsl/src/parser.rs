//! Recursive-descent parser.

use crate::ast::*;
use crate::lexer::{Tok, Token};
use crate::{Error, Span};

pub struct Parser {
    toks: Vec<Token>,
    pos: usize,
    depth: u32,
}

/// Nesting limit for selector expressions, so hostile input can't overflow the stack.
const MAX_DEPTH: u32 = 64;

const KEYWORDS: &[&str] = &[
    "flying",
    "reach",
    "haste",
    "vigilance",
    "defender",
    "trample",
    "deathtouch",
    "lifelink",
    "menace",
    "indestructible",
    "first_strike",
    "double_strike",
    "ward",
    "prowess",
];

/// Words that start a card item; they end a type line's subtype list.
const ITEM_WORDS: &[&str] = &["cost", "type", "pt", "spell", "activated", "triggered", "static"];

impl Parser {
    pub fn new(toks: Vec<Token>) -> Parser {
        Parser { toks, pos: 0, depth: 0 }
    }

    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos).map(|t| &t.tok)
    }
    fn peek_at(&self, k: usize) -> Option<&Tok> {
        self.toks.get(self.pos + k).map(|t| &t.tok)
    }
    fn span(&self) -> Span {
        self.toks.get(self.pos).or(self.toks.last()).map_or(Span { line: 1, col: 1 }, |t| t.span)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.pos).map(|t| t.tok.clone());
        self.pos += 1;
        t
    }
    fn err<T>(&self, msg: impl Into<String>) -> Result<T, Error> {
        Err(Error::new(self.span(), msg))
    }
    fn expect(&mut self, t: Tok, what: &str) -> Result<(), Error> {
        if self.peek() == Some(&t) {
            self.pos += 1;
            Ok(())
        } else {
            self.err(format!("expected {what}"))
        }
    }
    fn is_word(&self, w: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(s)) if s == w)
    }
    fn eat_word(&mut self, w: &str) -> bool {
        if self.is_word(w) {
            self.pos += 1;
            true
        } else {
            false
        }
    }
    fn word(&mut self, w: &str) -> Result<(), Error> {
        if self.eat_word(w) { Ok(()) } else { self.err(format!("expected `{w}`")) }
    }
    fn ident(&mut self) -> Result<String, Error> {
        match self.peek() {
            Some(Tok::Ident(s)) => {
                let s = s.clone();
                self.pos += 1;
                Ok(s)
            }
            _ => self.err("expected a name"),
        }
    }
    fn int(&mut self) -> Result<i64, Error> {
        match self.peek() {
            Some(Tok::Int(n)) => {
                let n = *n;
                self.pos += 1;
                Ok(n)
            }
            _ => self.err("expected a number"),
        }
    }
    fn signed(&mut self) -> Result<i64, Error> {
        if self.peek() == Some(&Tok::Plus) {
            self.pos += 1;
        } else if self.peek() == Some(&Tok::Minus) {
            self.pos += 1;
            return Ok(-self.int()?);
        }
        self.int()
    }
    fn syms(&mut self) -> Vec<String> {
        let mut v = Vec::new();
        while let Some(Tok::Sym(s)) = self.peek() {
            v.push(s.clone());
            self.pos += 1;
        }
        v
    }
    fn comment(&mut self) -> Option<String> {
        if let Some(Tok::Comment(c)) = self.peek() {
            let c = c.clone();
            self.pos += 1;
            Some(c)
        } else {
            None
        }
    }

    fn blank(&self) -> bool {
        self.toks.get(self.pos).is_some_and(|t| t.blank_before)
    }

    pub fn file(&mut self) -> Result<File, Error> {
        let mut items = Vec::new();
        while self.peek().is_some() {
            let blank_before = self.blank();
            if let Some(text) = self.comment() {
                items.push(TopItem::Comment { text, blank_before });
            } else if self.is_word("card") {
                items.push(TopItem::Card(self.card()?));
            } else if self.is_word("selector") {
                let span = self.span();
                self.pos += 1;
                let name = self.ident()?;
                self.expect(Tok::Eq, "`=`")?;
                let expr = self.sel()?;
                items.push(TopItem::Selector { name, expr, span, blank_before });
            } else {
                return self.err("expected `card` or `selector`");
            }
        }
        Ok(File { items })
    }

    fn card(&mut self) -> Result<Card, Error> {
        let span = self.span();
        let blank_before = self.blank();
        self.word("card")?;
        let name = match self.next() {
            Some(Tok::Str(s)) => s,
            _ => return Err(Error::new(span, "expected the card name as a string")),
        };
        self.expect(Tok::LBrace, "`{`")?;
        let mut items = Vec::new();
        loop {
            if let Some(c) = self.comment() {
                items.push(Item::Comment(c));
                continue;
            }
            if self.peek() == Some(&Tok::RBrace) {
                self.pos += 1;
                break;
            }
            if self.peek().is_none() {
                return self.err("unclosed card");
            }
            items.push(self.item()?);
        }
        Ok(Card { name, span, blank_before, items })
    }

    fn item(&mut self) -> Result<Item, Error> {
        let span = self.span();
        let w = self.ident()?;
        Ok(match w.as_str() {
            "cost" => {
                let s = self.syms();
                if s.is_empty() {
                    return self.err("expected mana symbols such as {1}{G}");
                }
                Item::Cost(s, span)
            }
            "type" => {
                let mut words = Vec::new();
                while let Some(Tok::Ident(s)) = self.peek() {
                    if ITEM_WORDS.contains(&s.as_str()) || KEYWORDS.contains(&s.as_str()) {
                        break;
                    }
                    words.push(s.clone());
                    self.pos += 1;
                }
                let (mut supertypes, mut types) = (Vec::new(), Vec::new());
                for w in words {
                    if ["basic", "legendary", "snow", "world"].contains(&w.as_str()) {
                        supertypes.push(w);
                    } else {
                        types.push(w);
                    }
                }
                let mut subtypes = Vec::new();
                if self.peek() == Some(&Tok::Dash) {
                    self.pos += 1;
                    while let Some(Tok::Ident(s)) = self.peek() {
                        if ITEM_WORDS.contains(&s.as_str()) || KEYWORDS.contains(&s.as_str()) {
                            break;
                        }
                        subtypes.push(s.clone());
                        self.pos += 1;
                    }
                }
                if types.is_empty() {
                    return Err(Error::new(span, "a type line needs at least one card type"));
                }
                Item::Type { supertypes, types, subtypes, span }
            }
            "pt" => {
                let p = self.signed()?;
                self.expect(Tok::Slash, "`/`")?;
                let t = self.signed()?;
                Item::Pt(p, t, span)
            }
            "spell" => Item::Spell(self.block()?, span),
            "activated" => {
                let cost = self.syms();
                if cost.is_empty() {
                    return self.err("expected an activation cost such as {T}");
                }
                self.expect(Tok::Colon, "`:`")?;
                Item::Activated { cost, body: self.body()?, span }
            }
            "triggered" => {
                self.word("when")?;
                self.word("this")?;
                let when = if self.eat_word("dies") {
                    Trigger::ThisDies
                } else if self.eat_word("enters") {
                    Trigger::ThisEnters
                } else {
                    return self.err("expected `dies` or `enters`");
                };
                self.expect(Tok::Colon, "`:`")?;
                Item::Triggered { when, body: self.body()?, span }
            }
            "static" => {
                if self.eat_word("replace") {
                    self.word("damage")?;
                    let name = self.ident()?;
                    self.word("to")?;
                    let to = self.sel()?;
                    self.expect(Tok::LBrace, "`{`")?;
                    self.word("prevent")?;
                    let n = self.int()?;
                    self.word("of")?;
                    let of = self.ident()?;
                    if of != name {
                        return self.err(format!("`{of}` is not the damage event `{name}`"));
                    }
                    self.expect(Tok::RBrace, "`}`")?;
                    Item::StaticPrevent { name, to, n, span }
                } else {
                    self.expect(Tok::LBrace, "`{`")?;
                    let affected = self.sel()?;
                    self.word("get")?;
                    let power = self.signed()?;
                    self.expect(Tok::Slash, "`/`")?;
                    let toughness = self.signed()?;
                    self.expect(Tok::RBrace, "`}`")?;
                    Item::StaticPump { affected, power, toughness, span }
                }
            }
            k if KEYWORDS.contains(&k) => Item::Keyword(Kw { name: w.clone(), cost: self.syms(), span }),
            other => return Err(Error::new(span, format!("unknown card item `{other}`"))),
        })
    }

    /// A braced statement block, or a single statement.
    fn body(&mut self) -> Result<Vec<Stmt>, Error> {
        if self.peek() == Some(&Tok::LBrace) { self.block() } else { Ok(vec![self.stmt()?]) }
    }

    fn block(&mut self) -> Result<Vec<Stmt>, Error> {
        self.expect(Tok::LBrace, "`{`")?;
        let mut out = Vec::new();
        loop {
            if let Some(c) = self.comment() {
                out.push(Stmt::Comment(c));
                continue;
            }
            match self.peek() {
                Some(Tok::RBrace) => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(Tok::Semi) => {
                    self.pos += 1;
                }
                None => return self.err("unclosed block"),
                _ => out.push(self.stmt()?),
            }
        }
    }

    fn stmt(&mut self) -> Result<Stmt, Error> {
        let span = self.span();
        let w = self.ident()?;
        Ok(match w.as_str() {
            "target" => {
                let name = self.ident()?;
                self.expect(Tok::Colon, "`:`")?;
                Stmt::Target { name, sel: self.sel()?, span }
            }
            "deal" => {
                let n = self.int()?;
                self.word("damage")?;
                self.word("to")?;
                Stmt::Deal { n, to: self.ident()?, span }
            }
            "counter" => Stmt::Counter { what: self.ident()?, span },
            "destroy" => Stmt::Destroy { what: self.ident()?, span },
            "draw" => Stmt::Draw { who: None, n: self.int()?, span },
            "gain" => {
                let n = self.int()?;
                self.word("life")?;
                Stmt::Gain { who: None, n, span }
            }
            "lose" => {
                let n = self.int()?;
                self.word("life")?;
                Stmt::Lose { who: None, n, span }
            }
            "add" => {
                let mana = self.syms();
                if mana.is_empty() {
                    return self.err("expected mana symbols");
                }
                Stmt::Add { mana, span }
            }
            // `<player> draws N`, `<player> gains N life`, `<player> loses N life`
            who => {
                let who_name = who.to_string();
                let who = Some(who_name.clone());
                let verb = self.ident().map_err(|_| Error::new(span, format!("unknown statement `{w}`")))?;
                if verb == "gets" {
                    let power = self.signed()?;
                    self.expect(Tok::Slash, "`/`")?;
                    let toughness = self.signed()?;
                    for w in ["until", "end", "of", "turn"] {
                        self.word(w)?;
                    }
                    return Ok(Stmt::Pump { what: who_name, power, toughness, span });
                }
                let n = self.int()?;
                match verb.as_str() {
                    "draws" => Stmt::Draw { who, n, span },
                    "gains" => {
                        self.word("life")?;
                        Stmt::Gain { who, n, span }
                    }
                    "loses" => {
                        self.word("life")?;
                        Stmt::Lose { who, n, span }
                    }
                    _ => return Err(Error::new(span, format!("unknown statement `{w} {verb}`"))),
                }
            }
        })
    }

    // Selector expressions: `a | b`, `a & b`, `!a`, `(a)`, `a you control`.
    pub fn sel(&mut self) -> Result<Sel, Error> {
        let mut v = vec![self.sel_and()?];
        while self.peek() == Some(&Tok::Pipe) {
            self.pos += 1;
            v.push(self.sel_and()?);
        }
        Ok(if v.len() == 1 { v.pop().unwrap() } else { Sel::Or(v) })
    }

    fn sel_and(&mut self) -> Result<Sel, Error> {
        let mut v = vec![self.sel_atom()?];
        while self.peek() == Some(&Tok::Amp) {
            self.pos += 1;
            v.push(self.sel_atom()?);
        }
        Ok(if v.len() == 1 { v.pop().unwrap() } else { Sel::And(v) })
    }

    fn sel_atom(&mut self) -> Result<Sel, Error> {
        self.depth += 1;
        let r = self.sel_atom_inner();
        self.depth -= 1;
        r
    }

    fn sel_atom_inner(&mut self) -> Result<Sel, Error> {
        if self.depth > MAX_DEPTH {
            return self.err("selector nested too deeply");
        }
        let span = self.span();
        let base = match self.peek() {
            Some(Tok::Bang) => {
                self.pos += 1;
                Sel::Not(Box::new(self.sel_atom()?))
            }
            Some(Tok::LParen) => {
                self.pos += 1;
                let s = self.sel()?;
                self.expect(Tok::RParen, "`)`")?;
                s
            }
            Some(Tok::Ident(_)) => Sel::Name(self.ident()?, span),
            _ => return self.err("expected a selector"),
        };
        if self.is_word("you") && matches!(self.peek_at(1), Some(Tok::Ident(s)) if s == "control") {
            self.pos += 2;
            return Ok(Sel::YouControl(Box::new(base)));
        }
        Ok(base)
    }
}
