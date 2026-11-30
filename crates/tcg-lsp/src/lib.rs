//! A language server for the card language (toolchain step 4, `docs/ROADMAP.md`): `.card` cards and the
//! prelude, `.sx` scenarios. It answers from the compiler's own data, so what it says is what the
//! compiler does:
//! - diagnostics: the compiler's errors (shape errors with "did you mean" included);
//! - hover: a form's shape and meaning (the `//:` doc lines and the prelude's comments, `forms.rs`);
//! - go to definition: the compiler arm or the prelude definition of a form, or the binding of a name;
//! - references: every use of a form in the corpus;
//! - completion: form names after `(`, a form's options after `:`;
//! - document symbols: each card and its abilities, named by their Oracle sentence;
//! - workspace symbols: the Oracle sentences of every card ("how is this said?"), and form names.
//!
//! The protocol is JSON-RPC over stdio (`main.rs`); [`Server::handle`] takes one message and returns
//! the messages to send.

pub mod forms;

use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use tcg_lang::{Owner, Prelude, Span, Sx, attach, compile_source, load_prelude, read, read_with_comments};

/// A place in a file: its path and its LSP range (0-based lines, UTF-16 columns).
#[derive(Clone, Debug, PartialEq)]
pub struct Loc {
    pub path: PathBuf,
    pub range: [u32; 4],
}

/// An Oracle sentence of a card and the code that says it.
#[derive(Clone, Debug)]
pub struct Sentence {
    pub text: String,
    pub card: String,
    pub loc: Loc,
}

/// What the server knows of the corpus: every use of each form, and every Oracle sentence.
#[derive(Default)]
pub struct Index {
    pub uses: HashMap<String, Vec<Loc>>,
    pub sentences: Vec<Sentence>,
}

pub struct Server {
    root: PathBuf,
    prelude: Option<Prelude>,
    docs: HashMap<String, String>,
    index: Option<Index>,
}

// ---- Text positions --------------------------------------------------------------------------

/// (0-based line, UTF-16 column) of a byte offset.
pub fn position(text: &str, byte: usize) -> (u32, u32) {
    let byte = byte.min(text.len());
    let before = &text[..byte];
    let line = before.matches('\n').count() as u32;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[start..].encode_utf16().count() as u32)
}

/// The byte offset of an LSP position.
pub fn offset(text: &str, line: u32, col: u32) -> usize {
    let mut start = 0;
    for _ in 0..line {
        match text[start..].find('\n') {
            Some(i) => start += i + 1,
            None => return text.len(),
        }
    }
    let end = text[start..].find('\n').map_or(text.len(), |i| start + i);
    let mut units = 0;
    for (i, c) in text[start..end].char_indices() {
        if units >= col as usize {
            return start + i;
        }
        units += c.len_utf16();
    }
    end
}

fn range(text: &str, span: Span) -> [u32; 4] {
    let (a, b) = position(text, span.start as usize);
    let (c, d) = position(text, span.end as usize);
    [a, b, c, d]
}

fn range_json(r: [u32; 4]) -> Value {
    json!({"start": {"line": r[0], "character": r[1]}, "end": {"line": r[2], "character": r[3]}})
}

// ---- URIs --------------------------------------------------------------------------------------

pub fn path_of(uri: &str) -> PathBuf {
    let s = uri.strip_prefix("file://").unwrap_or(uri);
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(b) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    PathBuf::from(String::from_utf8_lossy(&out).to_string())
}

pub fn uri_of(path: &Path) -> String {
    let mut out = String::from("file://");
    for b in path.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn loc_json(l: &Loc) -> Value {
    json!({"uri": uri_of(&l.path), "range": range_json(l.range)})
}

// ---- Forms under the cursor ---------------------------------------------------------------------

/// The lists containing `at` (outermost first) and the atom under it, if any.
fn at_cursor(forms: &[Sx], at: u32) -> (Vec<&Sx>, Option<&Sx>) {
    let mut chain = Vec::new();
    let mut items = forms;
    let mut atom = None;
    'outer: loop {
        for x in items {
            let s = x.span();
            if s.start <= at && at <= s.end {
                match x {
                    Sx::List(inner, _) if at > s.start && at < s.end => {
                        chain.push(x);
                        items = inner;
                        continue 'outer;
                    }
                    Sx::List(..) => {}
                    _ => atom = Some(x),
                }
            }
        }
        break;
    }
    (chain, atom)
}

/// The documented forms named `head`.
fn forms_named(
    head: &str,
) -> Vec<&'static (&'static str, &'static str, &'static str, &'static str, &'static str, u32)> {
    forms::FORMS.iter().filter(|f| f.1 == head).collect()
}

/// What an atom names: a form (it heads its list, or is the keyword of `(keyword NAME …)`), or an
/// option of the list it is in.
enum Named<'a> {
    Form(&'a str),
    Option(&'a str, &'a str),
}

fn named<'a>(chain: &[&'a Sx], atom: &'a Sx) -> Option<Named<'a>> {
    let a = atom.atom()?;
    let list = chain.last()?.list()?;
    if a.starts_with(':') {
        return Some(Named::Option(chain.last()?.head()?, a));
    }
    let i = list.iter().position(|x| x.span() == atom.span())?;
    if i == 0 || (i == 1 && list[0].atom() == Some("keyword")) {
        return Some(Named::Form(a));
    }
    forms_named(a).first().map(|_| Named::Form(a))
}

impl Server {
    pub fn new(root: PathBuf) -> Server {
        let mut s = Server { root: PathBuf::new(), prelude: None, docs: HashMap::new(), index: None };
        s.set_root(root);
        s
    }

    fn set_root(&mut self, root: PathBuf) {
        // The repository root: where cards/prelude.card is, from the folder given or above it.
        let mut r = root.clone();
        while !r.join("cards/prelude.card").exists() {
            if !r.pop() {
                r = root;
                break;
            }
        }
        self.root = r;
        self.prelude =
            std::fs::read_to_string(self.root.join("cards/prelude.card")).ok().and_then(|s| load_prelude(&s).ok());
        self.index = None;
    }

    /// The corpus index, built on first use: every card, scenario and the prelude.
    pub fn index(&mut self) -> &Index {
        if self.index.is_none() {
            let mut ix = Index::default();
            let mut files = vec![self.root.join("cards/prelude.card")];
            for (dir, ext) in [("cards/oracle", "card"), ("cards/scenarios", "sx")] {
                if let Ok(rd) = std::fs::read_dir(self.root.join(dir)) {
                    files.extend(
                        rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == ext)),
                    );
                }
            }
            files.sort();
            for f in files {
                let Ok(text) = std::fs::read_to_string(&f) else { continue };
                let Ok((forms, comments)) = read_with_comments(&text) else { continue };
                fn walk(x: &Sx, text: &str, f: &Path, ix: &mut Index) {
                    if let Sx::List(items, s) = x {
                        if let Some(h) = x.head() {
                            ix.uses
                                .entry(h.to_string())
                                .or_default()
                                .push(Loc { path: f.to_path_buf(), range: range(text, *s) });
                            // A keyword's name is a use of its definition.
                            if h == "keyword"
                                && let Some(Sx::Atom(k, ks)) = items.get(1)
                            {
                                ix.uses
                                    .entry(k.clone())
                                    .or_default()
                                    .push(Loc { path: f.to_path_buf(), range: range(text, *ks) });
                            }
                        }
                        items.iter().for_each(|i| walk(i, text, f, ix));
                    }
                }
                forms.iter().for_each(|x| walk(x, &text, &f, &mut ix));
                if f.extension().is_some_and(|x| x == "card") {
                    for (c, o) in comments.iter().zip(attach(&text, &forms, &comments)) {
                        let Owner::Leads(span) = o else { continue };
                        // An Oracle sentence leads a card's ability; notes are parenthesized.
                        if c.text.starts_with('(') || span.start == 0 {
                            continue;
                        }
                        let card = forms
                            .iter()
                            .find(|x| x.span().start <= span.start && span.end <= x.span().end)
                            .and_then(|x| x.list().and_then(|l| l.get(1)))
                            .and_then(|n| match n {
                                Sx::Str(s, _) => Some(s.clone()),
                                _ => None,
                            })
                            .unwrap_or_default();
                        ix.sentences.push(Sentence {
                            text: c.text.clone(),
                            card,
                            loc: Loc { path: f.clone(), range: range(&text, span) },
                        });
                    }
                }
            }
            self.index = Some(ix);
        }
        self.index.as_ref().unwrap()
    }

    fn text(&self, uri: &str) -> Option<String> {
        self.docs.get(uri).cloned().or_else(|| std::fs::read_to_string(path_of(uri)).ok())
    }

    // ---- Features ---------------------------------------------------------------------------

    /// The compiler's errors for a document: a card file is compiled with the prelude; the prelude
    /// is loaded; a scenario file is read.
    pub fn diagnostics(&self, uri: &str, text: &str) -> Vec<Value> {
        let path = path_of(uri);
        let mut errors: Vec<(Span, String)> = Vec::new();
        if path.file_name().is_some_and(|n| n == "prelude.card") {
            if let Err(e) = load_prelude(text) {
                errors.push((e.span, e.message));
            }
        } else if path.extension().is_some_and(|x| x == "card") {
            match &self.prelude {
                Some(p) => {
                    if let Err(es) = compile_source(text, p) {
                        errors.extend(es.into_iter().map(|e| (e.span, e.message)));
                    }
                }
                None => {
                    if let Err(e) = read(text) {
                        errors.push((e.span, e.message));
                    }
                }
            }
        } else if let Err(e) = read(text) {
            errors.push((e.span, e.message));
        }
        errors
            .into_iter()
            .map(|(s, m)| json!({"range": range_json(range(text, s)), "severity": 1, "source": "tcg", "message": m}))
            .collect()
    }

    /// Markdown for the form or option under the cursor.
    pub fn hover(&self, text: &str, at: usize) -> Option<String> {
        let forms = read(text).ok()?;
        let (chain, atom) = at_cursor(&forms, at as u32);
        let atom = atom?;
        let (head, option) = match named(&chain, atom)? {
            Named::Form(h) => (h, None),
            Named::Option(h, o) => (h, Some(o)),
        };
        let found = forms_named(head);
        if found.is_empty() {
            return None;
        }
        let mut out = Vec::new();
        for (family, _, shape, doc, file, line) in found {
            if let Some(o) = option
                && !shape.contains(o)
            {
                continue;
            }
            out.push(format!("```\n{shape}\n```\n{doc}\n\n*{family}*, `{file}:{line}`"));
        }
        (!out.is_empty()).then(|| out.join("\n\n---\n\n"))
    }

    /// Where the form under the cursor is defined, or the binding a name refers to.
    pub fn definition(&self, text: &str, path: &Path, at: usize) -> Vec<Loc> {
        let Ok(forms) = read(text) else { return Vec::new() };
        let (chain, atom) = at_cursor(&forms, at as u32);
        let Some(atom) = atom else { return Vec::new() };
        if let Some(Named::Form(h)) = named(&chain, atom) {
            let found: Vec<Loc> = forms_named(h)
                .into_iter()
                .map(|f| Loc { path: self.root.join(f.4), range: [f.5.saturating_sub(1), 0, f.5.saturating_sub(1), 0] })
                .collect();
            if !found.is_empty() {
                return found;
            }
        }
        // A name: the nearest enclosing form that binds it, `(HEAD NAME …)` with a shape starting with
        // NAME or a target slot (the compiler's rule for what binds), in the same top-level form.
        let Some(name) = atom.atom() else { return Vec::new() };
        for outer in chain.iter().rev() {
            let mut best: Option<Span> = None;
            fn binders(x: &Sx, name: &str, best: &mut Option<Span>, before: u32) {
                if let Sx::List(items, _) = x {
                    if let (Some(h), Some(Sx::Atom(n, s))) = (x.head(), items.get(1))
                        && n == name
                        && s.start < before
                        && (h == "target" || forms_named(h).iter().any(|f| f.2.starts_with(&format!("({h} NAME"))))
                    {
                        *best = Some(*s);
                    }
                    items.iter().for_each(|i| binders(i, name, best, before));
                }
            }
            binders(outer, name, &mut best, atom.span().start + 1);
            if let Some(s) = best
                && s != atom.span()
            {
                return vec![Loc { path: path.to_path_buf(), range: range(text, s) }];
            }
        }
        Vec::new()
    }

    /// Every use in the corpus of the form under the cursor.
    pub fn references(&mut self, text: &str, at: usize) -> Vec<Loc> {
        let Ok(forms) = read(text) else { return Vec::new() };
        let (chain, atom) = at_cursor(&forms, at as u32);
        let head = match atom.and_then(|a| named(&chain, a)) {
            Some(Named::Form(h)) => h.to_string(),
            _ => return Vec::new(),
        };
        self.index().uses.get(&head).cloned().unwrap_or_default()
    }

    /// Form names after `(`, and the options of the enclosing form after `:`.
    pub fn completion(&self, text: &str, at: usize) -> Vec<Value> {
        let at = at.min(text.len());
        let bytes = text.as_bytes();
        let delim = |b: u8| b.is_ascii_whitespace() || b"()\";".contains(&b);
        let mut start = at;
        while start > 0 && !delim(bytes[start - 1]) {
            start -= 1;
        }
        let word = &text[start..at];
        if word.starts_with(':') {
            // The enclosing form's head: back to its unmatched `(`.
            let mut depth = 0i32;
            let mut i = start;
            while i > 0 {
                i -= 1;
                match bytes[i] {
                    b')' => depth += 1,
                    b'(' if depth == 0 => break,
                    b'(' => depth -= 1,
                    _ => {}
                }
            }
            let mut j = i + 1;
            while j < text.len() && !delim(bytes[j]) {
                j += 1;
            }
            let head = &text[(i + 1).min(j)..j];
            let mut seen = Vec::new();
            for (_, _, shape, _, _, _) in forms_named(head) {
                for o in tcg_lang::shape_options(shape) {
                    if !seen.contains(&o) {
                        seen.push(o);
                    }
                }
            }
            return seen.into_iter().map(|o| json!({"label": format!(":{o}"), "kind": 10, "detail": head})).collect();
        }
        if start > 0 && bytes[start - 1] == b'(' {
            let mut by: BTreeMap<&str, Vec<&(&str, &str, &str, &str, &str, u32)>> = BTreeMap::new();
            for f in forms::FORMS {
                if f.1.starts_with(word) && !f.0.starts_with("prelude-keywords") {
                    by.entry(f.1).or_default().push(f);
                }
            }
            return by
                .into_iter()
                .map(|(h, fs)| {
                    json!({
                        "label": h,
                        "kind": 3,
                        "detail": fs.iter().map(|f| f.2).collect::<Vec<_>>().join("  |  "),
                        "documentation": {"kind": "markdown", "value": fs[0].3},
                    })
                })
                .collect();
        }
        Vec::new()
    }

    /// Each card (or prelude definition, or scenario test) and, for a card, its abilities named by
    /// their Oracle sentence.
    pub fn document_symbols(&self, text: &str) -> Vec<Value> {
        let Ok((forms, comments)) = read_with_comments(text) else { return Vec::new() };
        let owners = attach(text, &forms, &comments);
        let mut out = Vec::new();
        for f in &forms {
            let Some(items) = f.list() else { continue };
            let head = f.head().unwrap_or("");
            let name = match items.get(1) {
                Some(Sx::Str(s, _)) => s.clone(),
                Some(Sx::Atom(a, _)) => format!("{head} {a}"),
                _ => head.to_string(),
            };
            let mut children = Vec::new();
            for x in items.iter().skip(2) {
                let sentence = comments
                    .iter()
                    .zip(&owners)
                    .filter(|(_, o)| **o == Owner::Leads(x.span()))
                    .map(|(c, _)| c.text.clone())
                    .find(|t| !t.starts_with('('));
                if let Some(s) = sentence {
                    let r = range_json(range(text, x.span()));
                    children.push(json!({"name": s, "kind": 12, "range": r, "selectionRange": r}));
                }
            }
            let r = range_json(range(text, f.span()));
            out.push(json!({"name": name, "kind": 5, "range": r, "selectionRange": r, "children": children}));
        }
        out
    }

    /// Oracle sentences containing every word of the query, then form names containing it.
    pub fn workspace_symbols(&mut self, query: &str) -> Vec<Value> {
        let words: Vec<String> = query.to_lowercase().split_whitespace().map(str::to_string).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::new();
        for s in &self.index().sentences {
            let t = s.text.to_lowercase();
            if words.iter().all(|w| t.contains(w.as_str())) {
                out.push(json!({"name": s.text, "kind": 15, "containerName": s.card, "location": loc_json(&s.loc)}));
                if out.len() >= 200 {
                    break;
                }
            }
        }
        let root = self.root.clone();
        for f in forms::FORMS {
            if words.iter().all(|w| f.1.contains(w.as_str())) {
                let l = Loc { path: root.join(f.4), range: [f.5.saturating_sub(1), 0, f.5.saturating_sub(1), 0] };
                out.push(json!({"name": f.2, "kind": 12, "containerName": f.0, "location": loc_json(&l)}));
            }
        }
        out
    }

    // ---- Protocol ---------------------------------------------------------------------------

    /// One message in, the messages to send out.
    pub fn handle(&mut self, msg: &Value) -> Vec<Value> {
        let method = msg["method"].as_str().unwrap_or("");
        let id = msg.get("id").cloned();
        let p = &msg["params"];
        let reply = |result: Value| vec![json!({"jsonrpc": "2.0", "id": id.clone(), "result": result})];
        let doc = |p: &Value| p["textDocument"]["uri"].as_str().unwrap_or("").to_string();
        let pos = |p: &Value| {
            (
                p["position"]["line"].as_u64().unwrap_or(0) as u32,
                p["position"]["character"].as_u64().unwrap_or(0) as u32,
            )
        };
        match method {
            "initialize" => {
                let root = p["rootUri"]
                    .as_str()
                    .map(path_of)
                    .or_else(|| p["workspaceFolders"][0]["uri"].as_str().map(path_of))
                    .or_else(|| p["rootPath"].as_str().map(PathBuf::from));
                if let Some(r) = root {
                    self.set_root(r);
                }
                reply(json!({
                    "capabilities": {
                        "textDocumentSync": 1,
                        "hoverProvider": true,
                        "definitionProvider": true,
                        "referencesProvider": true,
                        "documentSymbolProvider": true,
                        "workspaceSymbolProvider": true,
                        "completionProvider": {"triggerCharacters": ["(", ":"]},
                    },
                    "serverInfo": {"name": "tcg-lsp", "version": env!("CARGO_PKG_VERSION")},
                }))
            }
            "shutdown" => reply(Value::Null),
            "textDocument/didOpen" | "textDocument/didChange" => {
                let uri = doc(p);
                let text = if method == "textDocument/didOpen" {
                    p["textDocument"]["text"].as_str().unwrap_or("").to_string()
                } else {
                    p["contentChanges"]
                        .as_array()
                        .and_then(|c| c.last())
                        .and_then(|c| c["text"].as_str())
                        .unwrap_or("")
                        .to_string()
                };
                let diagnostics = self.diagnostics(&uri, &text);
                self.docs.insert(uri.clone(), text);
                vec![
                    json!({"jsonrpc": "2.0", "method": "textDocument/publishDiagnostics", "params": {"uri": uri, "diagnostics": diagnostics}}),
                ]
            }
            "textDocument/didClose" => {
                self.docs.remove(&doc(p));
                Vec::new()
            }
            "textDocument/hover" => {
                let (l, c) = pos(p);
                let r = self.text(&doc(p)).and_then(|t| self.hover(&t, offset(&t, l, c)));
                reply(r.map_or(Value::Null, |md| json!({"contents": {"kind": "markdown", "value": md}})))
            }
            "textDocument/definition" => {
                let (l, c) = pos(p);
                let uri = doc(p);
                let r =
                    self.text(&uri).map(|t| self.definition(&t, &path_of(&uri), offset(&t, l, c))).unwrap_or_default();
                reply(Value::Array(r.iter().map(loc_json).collect()))
            }
            "textDocument/references" => {
                let (l, c) = pos(p);
                let r = match self.text(&doc(p)) {
                    Some(t) => self.references(&t, offset(&t, l, c)),
                    None => Vec::new(),
                };
                reply(Value::Array(r.iter().map(loc_json).collect()))
            }
            "textDocument/completion" => {
                let (l, c) = pos(p);
                let r = self.text(&doc(p)).map(|t| self.completion(&t, offset(&t, l, c))).unwrap_or_default();
                reply(Value::Array(r))
            }
            "textDocument/documentSymbol" => {
                let r = self.text(&doc(p)).map(|t| self.document_symbols(&t)).unwrap_or_default();
                reply(Value::Array(r))
            }
            "workspace/symbol" => {
                let q = p["query"].as_str().unwrap_or("").to_string();
                reply(Value::Array(self.workspace_symbols(&q)))
            }
            _ if id.is_some() && !method.is_empty() => {
                vec![
                    json!({"jsonrpc": "2.0", "id": id, "error": {"code": -32601, "message": format!("{method} isn't supported")}}),
                ]
            }
            _ => Vec::new(),
        }
    }
}
