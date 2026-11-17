//! `tcg cr`: a queryable Comprehensive Rules database.
//!
//! Rule text is derived: it is parsed from `docs/cr/cr.txt` on every run (milliseconds), so nothing
//! generated is checked in. Our knowledge about rules lives in `docs/cr/annotations.json`, keyed
//! by rule number, with a hash of the rule text it was written against so a CR update flags stale
//! notes. Tests are derived live from `/// CR:` annotations on test functions.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

pub const USAGE: &str = "\
usage: tcg cr <command> [--cr FILE] [--notes FILE]
  show ID... [--brief]                 a rule (or section/chapter) with sub-rules, examples, notes, tests
  search TERM... [--regex RE] [--in PREFIX] [--status S] [--glossary] [--limit N]
                                       rules whose text (and examples) contain every TERM (case-insensitive)
  refs ID                              rules ID cites, and rules citing ID (or its sub-rules)
  term WORD                            glossary lookup (exact, else entries containing WORD)
  annotate ID [--status S] [--reasoning TEXT] [--code REF]... [--design REF]... [--tag T]...
              [--replace] [--clear]    add or update the note on a rule (lists append unless --replace)
  status [--status S] [--in PREFIX] [--tests]
                                       annotated rules, statuses and tests; --tests lists tested rules too
  check                                notes on unknown rules or whose rule text changed since written
  rehash ID...                         accept the current rule text for reviewed notes

ID is a rule number (613.6, 613.8a), a section (613) or a chapter (6). PREFIX filters by
rule-number prefix (\"6\", \"61\", \"613.\").
S is one of: needed, implemented, partial, gated, out-of-scope.
Defaults: docs/cr/cr.txt and docs/cr/annotations.json, found from the current directory upward.";

pub const STATUSES: [&str; 5] = ["needed", "implemented", "partial", "gated", "out-of-scope"];

// -------------------------------------------------------------------------------------------
// Parsed rules

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Level {
    Chapter,
    Section,
    Rule,
    Subrule,
}

#[derive(Debug)]
pub struct Rule {
    pub id: String,
    pub level: Level,
    pub text: String,
    pub examples: Vec<String>,
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub cites: Vec<usize>,
}

#[derive(Debug)]
pub struct Term {
    pub name: String,
    pub text: String,
}

pub struct Cr {
    pub effective: String,
    pub rules: Vec<Rule>,
    pub index: BTreeMap<String, usize>,
    pub glossary: Vec<Term>,
}

fn rule_re() -> Regex {
    // "100.1. Text", "100.1a Text", "119.1d. Text" (stray period), "606.5 Text" (missing period).
    Regex::new(r"^(\d{3})\.(\d+)([a-z]*)\.? (.*)$").unwrap()
}

impl Cr {
    pub fn parse(src: &str) -> Result<Cr, String> {
        let lines: Vec<&str> = src.lines().map(|l| l.trim_end_matches('\r')).collect();
        let effective = lines
            .iter()
            .find_map(|l| l.strip_prefix("These rules are effective as of "))
            .map(|s| s.trim_end_matches('.').to_string())
            .unwrap_or_default();
        // The table of contents repeats the headings; the body starts at the second "1. ".
        let starts: Vec<usize> = (0..lines.len()).filter(|&i| lines[i].starts_with("1. ")).collect();
        let body = *starts.get(1).ok_or("cr.txt: rules body not found")?;
        let gloss = (body..lines.len()).find(|&i| lines[i] == "Glossary").ok_or("cr.txt: glossary not found")?;
        let credits = (gloss..lines.len()).find(|&i| lines[i] == "Credits").unwrap_or(lines.len());

        let chapter_re = Regex::new(r"^(\d)\. (.*)$").unwrap();
        let section_re = Regex::new(r"^(\d{3})\. (.*)$").unwrap();
        let rule_re = rule_re();

        let mut cr = Cr { effective, rules: Vec::new(), index: BTreeMap::new(), glossary: Vec::new() };
        let (mut chapter, mut section, mut rule): (Option<usize>, Option<usize>, Option<usize>) = (None, None, None);
        for &line in &lines[body..gloss] {
            if line.trim().is_empty() {
                continue;
            }
            if let Some(c) = rule_re.captures(line) {
                let sub = !c[3].is_empty();
                let id = format!("{}.{}{}", &c[1], &c[2], &c[3]);
                let parent = if sub { rule } else { section };
                let i = cr.push(id, if sub { Level::Subrule } else { Level::Rule }, c[4].to_string(), parent);
                if !sub {
                    rule = Some(i);
                }
            } else if let Some(c) = section_re.captures(line) {
                let i = cr.push(c[1].to_string(), Level::Section, c[2].to_string(), chapter);
                section = Some(i);
                rule = None;
            } else if let Some(c) = chapter_re.captures(line) {
                let i = cr.push(c[1].to_string(), Level::Chapter, c[2].to_string(), None);
                chapter = Some(i);
                section = None;
                rule = None;
            } else if let Some(ex) = line.strip_prefix("Example: ") {
                if let Some(last) = cr.rules.last_mut() {
                    last.examples.push(ex.to_string());
                }
            } else if let Some(last) = cr.rules.last_mut() {
                // Indented continuation (lists of names, notes).
                last.text.push('\n');
                last.text.push_str(line.trim());
            }
        }

        // Glossary: blank-line separated entries, the first line being the term.
        let mut entry: Vec<&str> = Vec::new();
        for &line in lines[gloss + 1..credits].iter().chain([""].iter()) {
            if line.trim().is_empty() {
                if let Some((name, rest)) = entry.split_first() {
                    cr.glossary.push(Term { name: name.trim().to_string(), text: rest.join("\n") });
                }
                entry.clear();
            } else {
                entry.push(line);
            }
        }

        cr.link_citations();
        Ok(cr)
    }

    fn push(&mut self, id: String, level: Level, text: String, parent: Option<usize>) -> usize {
        let i = self.rules.len();
        if let Some(p) = parent {
            self.rules[p].children.push(i);
        }
        self.index.insert(id.clone(), i);
        self.rules.push(Rule {
            id,
            level,
            text,
            examples: Vec::new(),
            parent,
            children: Vec::new(),
            cites: Vec::new(),
        });
        i
    }

    /// Rule numbers mentioned in a text, with ranges ("601.2a–d", "119.7–8") expanded.
    pub fn mentions(&self, text: &str) -> Vec<usize> {
        static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        let re = RE.get_or_init(|| Regex::new(r"\b(\d{3})(?:\.(\d+)([a-z]*))?(?:[–-](\d+|[a-z]+)\b)?").unwrap());
        let mut out = Vec::new();
        for c in re.captures_iter(text) {
            let Some(num) = c.get(2) else {
                // A bare three-digit number is a section only when cited as such ("rule 613").
                let before = &text[..c.get(0).unwrap().start()];
                if (before.ends_with("rule ") || before.ends_with("rules ") || before.ends_with("section "))
                    && let Some(&i) = self.index.get(&c[1])
                {
                    out.push(i);
                }
                continue;
            };
            let letters = c.get(3).map_or("", |m| m.as_str());
            let start = format!("{}.{}{}", &c[1], num.as_str(), letters);
            let Some(&s) = self.index.get(&start) else { continue };
            out.push(s);
            if let Some(end) = c.get(4) {
                let end = end.as_str();
                let end_id = if end.chars().all(|ch| ch.is_ascii_digit()) {
                    if !letters.is_empty() {
                        continue;
                    }
                    format!("{}.{}", &c[1], end)
                } else {
                    if letters.is_empty() {
                        continue;
                    }
                    format!("{}.{}{}", &c[1], num.as_str(), end)
                };
                if let Some(&e) = self.index.get(&end_id) {
                    let level = self.rules[s].level;
                    out.extend((s + 1..=e).filter(|&k| self.rules[k].level == level));
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    fn link_citations(&mut self) {
        for i in 0..self.rules.len() {
            let r = &self.rules[i];
            let mut all = r.text.clone();
            for ex in &r.examples {
                all.push('\n');
                all.push_str(ex);
            }
            let cites: Vec<usize> = self.mentions(&all).into_iter().filter(|&k| k != i).collect();
            self.rules[i].cites = cites;
        }
    }

    pub fn get(&self, id: &str) -> Option<usize> {
        let id = id.trim().trim_end_matches('.');
        self.index.get(id).copied()
    }

    /// The rule plus everything below it.
    pub fn subtree(&self, i: usize) -> Vec<usize> {
        let mut out = vec![i];
        let mut k = 0;
        while k < out.len() {
            out.extend(self.rules[out[k]].children.iter().copied());
            k += 1;
        }
        out.sort_unstable();
        out
    }

    /// Chapter › section › rule titles above a rule.
    pub fn path(&self, i: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut p = self.rules[i].parent;
        while let Some(k) = p {
            out.push(k);
            p = self.rules[k].parent;
        }
        out.reverse();
        out
    }
}

/// FNV-1a 64 over the rule text: detects edits between CR versions.
pub fn text_hash(r: &Rule) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in r.text.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

// -------------------------------------------------------------------------------------------
// Annotations

#[derive(Serialize, Deserialize, Default, Clone, Debug)]
pub struct Note {
    pub rule: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reasoning: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub code: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub design: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    /// Hash of the rule text the note was written against (`tcg cr check`).
    #[serde(default)]
    pub text_hash: String,
}

#[derive(Serialize, Deserialize, Default, Debug)]
pub struct Notes {
    /// CR version ("November 6, 2026") the notes were last checked against.
    pub cr_effective: String,
    pub notes: Vec<Note>,
}

impl Notes {
    fn load(path: &Path) -> Result<Notes, String> {
        match std::fs::read_to_string(path) {
            Ok(s) => serde_json::from_str(&s).map_err(|e| format!("{}: {e}", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Notes::default()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    }

    fn save(&mut self, path: &Path, cr: &Cr) -> Result<(), String> {
        // Document order, unknown rules last; one note per line block keeps diffs small.
        self.notes.sort_by_key(|n| (cr.get(&n.rule).unwrap_or(usize::MAX), n.rule.clone()));
        let mut s = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        s.push('\n');
        std::fs::write(path, s).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn find(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|n| n.rule == id)
    }
}

// -------------------------------------------------------------------------------------------
// Tests from `/// CR:` annotations

/// Tests per CR rule, with ranges ("601.2a-i") expanded to the rules they cover. Entries that
/// name no rule in this CR are kept under their raw text so `check` reports them.
fn tests_by_rule(root: &Path, cr: &Cr) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (raw, tests) in raw_tests(root) {
        let ids: Vec<usize> = match cr.get(&raw) {
            Some(i) => vec![i],
            None => cr.mentions(&raw),
        };
        let keys: Vec<String> =
            if ids.is_empty() { vec![raw] } else { ids.iter().map(|&i| cr.rules[i].id.clone()).collect() };
        for k in keys {
            let v = out.entry(k).or_default();
            for t in &tests {
                if !v.contains(t) {
                    v.push(t.clone());
                }
            }
        }
    }
    out
}

fn raw_tests(root: &Path) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let fn_re = Regex::new(r"fn ([a-z0-9_]+)").unwrap();
    let Ok(crates) = std::fs::read_dir(root.join("crates")) else { return out };
    let mut files = Vec::new();
    for c in crates.flatten() {
        if let Ok(ts) = std::fs::read_dir(c.path().join("tests")) {
            files.extend(ts.flatten().map(|t| t.path()).filter(|p| p.extension().is_some_and(|e| e == "rs")));
        }
    }
    files.sort();
    for f in files {
        let Ok(src) = std::fs::read_to_string(&f) else { continue };
        let lines: Vec<&str> = src.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            let Some(rules) = l.trim().strip_prefix("/// CR:") else { continue };
            let name = lines[i + 1..].iter().take(4).find_map(|n| fn_re.captures(n).map(|c| c[1].to_string()));
            let Some(name) = name else { continue };
            for r in rules.split(',').map(str::trim).filter(|r| !r.is_empty()) {
                // Drop a trailing comment: "509.1b (restrictions printed as abilities)".
                let r = r.split(" (").next().unwrap_or(r).trim();
                out.entry(r.to_string()).or_default().push(name.clone());
            }
        }
    }
    out
}

// -------------------------------------------------------------------------------------------
// Commands

struct Ctx {
    root: PathBuf,
    cr: Cr,
    notes_path: PathBuf,
    notes: Notes,
}

fn find_root() -> Option<PathBuf> {
    let mut d = std::env::current_dir().ok()?;
    loop {
        if d.join("docs/cr/cr.txt").is_file() {
            return Some(d);
        }
        if !d.pop() {
            return None;
        }
    }
}

fn load(o: &crate::Opts) -> Result<Ctx, String> {
    let root = find_root().unwrap_or_else(|| PathBuf::from("."));
    let cr_path = o.get("cr").map(PathBuf::from).unwrap_or_else(|| root.join("docs/cr/cr.txt"));
    let notes_path = o.get("notes").map(PathBuf::from).unwrap_or_else(|| root.join("docs/cr/annotations.json"));
    let src = std::fs::read_to_string(&cr_path).map_err(|e| format!("{}: {e}", cr_path.display()))?;
    let cr = Cr::parse(&src)?;
    let notes = Notes::load(&notes_path)?;
    Ok(Ctx { root, cr, notes_path, notes })
}

pub fn main(args: &[String]) -> Result<(), String> {
    let o = crate::opts(
        args.get(1..).unwrap_or(&[]),
        &["cr", "notes", "regex", "in", "status", "limit", "reasoning", "code", "design", "tag"],
    );
    let cmd = args.first().map(String::as_str);
    if !matches!(cmd, Some("show" | "search" | "refs" | "term" | "annotate" | "status" | "check" | "rehash")) {
        return Err(USAGE.to_string());
    }
    let mut cx = load(&o)?;
    let out = match cmd.unwrap() {
        "show" => show(&cx, &o),
        "search" => search(&cx, &o),
        "refs" => refs(&cx, &o),
        "term" => term(&cx, &o),
        "annotate" => return annotate(&mut cx, &o),
        "status" => status(&cx, &o),
        "check" => return check(&cx),
        "rehash" => return rehash(&mut cx, &o),
        _ => unreachable!(),
    }?;
    print!("{out}");
    Ok(())
}

fn rule_of<'a>(cx: &'a Ctx, id: &str) -> Result<(usize, &'a Rule), String> {
    let i = cx.cr.get(id).ok_or_else(|| format!("no rule {id} in the CR ({})", cx.cr.effective))?;
    Ok((i, &cx.cr.rules[i]))
}

fn heading(r: &Rule) -> String {
    match r.level {
        Level::Chapter | Level::Section => format!("{}. {}", r.id, r.text),
        Level::Rule => format!("{}. {}", r.id, r.text),
        Level::Subrule => format!("{} {}", r.id, r.text),
    }
}

fn one_line(s: &str, max: usize) -> String {
    let s = s.replace('\n', " ");
    if s.chars().count() <= max { s } else { format!("{}…", s.chars().take(max).collect::<String>()) }
}

fn note_block(out: &mut String, n: &Note, r: &Rule, indent: &str) {
    let stale = if n.text_hash != text_hash(r) { " (STALE: rule text changed since written)" } else { "" };
    let _ = writeln!(out, "{indent}[note] status: {}{stale}", n.status.as_deref().unwrap_or("-"));
    if !n.reasoning.is_empty() {
        for l in n.reasoning.lines() {
            let _ = writeln!(out, "{indent}  {l}");
        }
    }
    for (label, v) in [("code", &n.code), ("design", &n.design), ("tags", &n.tags)] {
        if !v.is_empty() {
            let _ = writeln!(out, "{indent}  {label}: {}", v.join(", "));
        }
    }
}

fn show(cx: &Ctx, o: &crate::Opts) -> Result<String, String> {
    if o.files.is_empty() {
        return Err("usage: tcg cr show ID... [--brief]".into());
    }
    let tests = tests_by_rule(&cx.root, &cx.cr);
    let brief = o.has("brief");
    let mut out = String::new();
    for id in &o.files {
        let (i, _) = rule_of(cx, id)?;
        let path: Vec<String> = cx.cr.path(i).iter().map(|&k| heading(&cx.cr.rules[k])).collect();
        if !path.is_empty() {
            let _ = writeln!(out, "{}", path.join(" › "));
        }
        let _ = writeln!(out, "CR effective {}\n", cx.cr.effective);
        for k in cx.cr.subtree(i) {
            let r = &cx.cr.rules[k];
            let depth = cx.cr.path(k).len() - cx.cr.path(i).len();
            let ind = "  ".repeat(depth);
            if brief && k != i {
                let _ = writeln!(out, "{ind}{}", one_line(&heading(r), 110));
            } else {
                let _ = writeln!(out, "{ind}{}", heading(r).replace('\n', &format!("\n{ind}  ")));
                for ex in &r.examples {
                    let _ = writeln!(out, "{ind}  Example: {ex}");
                }
            }
            if let Some(n) = cx.notes.find(&r.id) {
                note_block(&mut out, n, r, &format!("{ind}  "));
            }
            if let Some(t) = tests.get(&r.id) {
                let _ = writeln!(out, "{ind}  [tests] {}", t.join(", "));
            }
        }
        let cited_by = cx.cr.rules.iter().filter(|r| r.cites.contains(&i)).count();
        let _ =
            writeln!(out, "\n({} cited by {cited_by} rules; `tcg cr refs {}`)\n", cx.cr.rules[i].id, cx.cr.rules[i].id);
    }
    Ok(out)
}

fn prefix_ok(id: &str, prefix: Option<&str>) -> bool {
    prefix.is_none_or(|p| id.starts_with(p))
}

fn search(cx: &Ctx, o: &crate::Opts) -> Result<String, String> {
    let terms: Vec<String> = o.files.iter().map(|t| t.to_lowercase()).collect();
    let re = match o.get("regex") {
        Some(r) => Some(RegexBuilder::new(r).case_insensitive(true).build().map_err(|e| e.to_string())?),
        None => None,
    };
    if terms.is_empty() && re.is_none() {
        return Err(
            "usage: tcg cr search TERM... [--regex RE] [--in PREFIX] [--status S] [--glossary] [--limit N]".into()
        );
    }
    let limit: usize = o.get("limit").map_or(Ok(50), str::parse).map_err(|_| "--limit: not a number")?;
    let status = o.get("status");
    let hit = |text: &str| {
        let low = text.to_lowercase();
        terms.iter().all(|t| low.contains(t.as_str())) && re.as_ref().is_none_or(|re| re.is_match(text))
    };
    let mut out = String::new();
    let mut n = 0;
    if o.has("glossary") {
        for t in &cx.cr.glossary {
            if hit(&format!("{}\n{}", t.name, t.text)) {
                n += 1;
                if n <= limit {
                    let _ = writeln!(out, "{}: {}", t.name, one_line(&t.text, 140));
                }
            }
        }
    } else {
        for r in &cx.cr.rules {
            if !prefix_ok(&r.id, o.get("in")) {
                continue;
            }
            let note = cx.notes.find(&r.id);
            if let Some(s) = status
                && note.and_then(|n| n.status.as_deref()) != Some(s)
            {
                continue;
            }
            let mut all = r.text.clone();
            for ex in &r.examples {
                all.push('\n');
                all.push_str(ex);
            }
            if let Some(n) = note {
                all.push('\n');
                all.push_str(&n.reasoning);
            }
            if hit(&all) {
                n += 1;
                if n <= limit {
                    let mark = note.and_then(|n| n.status.as_deref()).map(|s| format!(" [{s}]")).unwrap_or_default();
                    let _ = writeln!(out, "{:<9}{mark} {}", r.id, one_line(&r.text, 130));
                }
            }
        }
    }
    let _ = writeln!(
        out,
        "-- {n} match{}{}",
        if n == 1 { "" } else { "es" },
        if n > limit { format!(", first {limit} shown (--limit)") } else { String::new() }
    );
    Ok(out)
}

fn refs(cx: &Ctx, o: &crate::Opts) -> Result<String, String> {
    let id = o.files.first().ok_or("usage: tcg cr refs ID")?;
    let (i, r) = rule_of(cx, id)?;
    let sub = cx.cr.subtree(i);
    let mut out = String::new();
    let _ = writeln!(out, "{}\n\ncites:", one_line(&heading(r), 120));
    let mut cites: Vec<usize> =
        sub.iter().flat_map(|&k| cx.cr.rules[k].cites.iter().copied()).filter(|k| !sub.contains(k)).collect();
    cites.sort_unstable();
    cites.dedup();
    for k in &cites {
        let _ = writeln!(out, "  {}", one_line(&heading(&cx.cr.rules[*k]), 110));
    }
    let _ = writeln!(out, "\ncited by (rules outside {} mentioning it or a sub-rule):", r.id);
    for (k, other) in cx.cr.rules.iter().enumerate() {
        if !sub.contains(&k) && other.cites.iter().any(|c| sub.contains(c)) {
            let _ = writeln!(out, "  {}", one_line(&heading(other), 110));
        }
    }
    Ok(out)
}

fn term(cx: &Ctx, o: &crate::Opts) -> Result<String, String> {
    let w = o.files.join(" ").to_lowercase();
    if w.is_empty() {
        return Err("usage: tcg cr term WORD".into());
    }
    let exact: Vec<&Term> = cx.cr.glossary.iter().filter(|t| t.name.to_lowercase() == w).collect();
    let hits: Vec<&Term> = if exact.is_empty() {
        cx.cr.glossary.iter().filter(|t| t.name.to_lowercase().contains(&w)).collect()
    } else {
        exact
    };
    if hits.is_empty() {
        return Err(format!("no glossary entry matching {w:?}; try `tcg cr search {w} --glossary`"));
    }
    let mut out = String::new();
    for t in hits {
        let _ = writeln!(out, "{}\n{}\n", t.name, t.text);
    }
    Ok(out)
}

fn annotate(cx: &mut Ctx, o: &crate::Opts) -> Result<(), String> {
    let id = o.files.first().ok_or("usage: tcg cr annotate ID [--status S] [--reasoning TEXT] [--code REF]... [--design REF]... [--tag T]... [--replace] [--clear]")?;
    let (_, r) = rule_of(cx, id)?;
    let (rid, hash) = (r.id.clone(), text_hash(r));
    if let Some(s) = o.get("status")
        && !STATUSES.contains(&s)
    {
        return Err(format!("--status must be one of {}", STATUSES.join(", ")));
    }
    if o.has("clear") {
        cx.notes.notes.retain(|n| n.rule != rid);
    } else {
        let pos = match cx.notes.notes.iter().position(|n| n.rule == rid) {
            Some(p) => p,
            None => {
                cx.notes.notes.push(Note { rule: rid.clone(), ..Note::default() });
                cx.notes.notes.len() - 1
            }
        };
        let n = &mut cx.notes.notes[pos];
        let replace = o.has("replace");
        if let Some(s) = o.get("status") {
            n.status = Some(s.to_string());
        }
        if let Some(t) = o.get("reasoning") {
            n.reasoning = t.to_string();
        }
        for (flag, list) in [("code", &mut n.code), ("design", &mut n.design), ("tag", &mut n.tags)] {
            let new = o.all(flag);
            if replace && !new.is_empty() {
                list.clear();
            }
            for v in new {
                if !list.contains(&v) {
                    list.push(v);
                }
            }
        }
        n.text_hash = hash;
    }
    cx.notes.cr_effective = cx.cr.effective.clone();
    let path = cx.notes_path.clone();
    cx.notes.save(&path, &cx.cr)?;
    println!("{} {rid} in {}", if o.has("clear") { "cleared" } else { "annotated" }, path.display());
    Ok(())
}

fn status(cx: &Ctx, o: &crate::Opts) -> Result<String, String> {
    let tests = tests_by_rule(&cx.root, &cx.cr);
    let want = o.get("status");
    let prefix = o.get("in");
    let mut out = String::new();
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    let mut rows: Vec<(usize, String)> = Vec::new();
    for n in &cx.notes.notes {
        let s = n.status.as_deref().unwrap_or("-");
        if !prefix_ok(&n.rule, prefix) {
            continue;
        }
        *counts.entry(s).or_default() += 1;
        if want.is_some_and(|w| w != s) {
            continue;
        }
        let pos = cx.cr.get(&n.rule).unwrap_or(usize::MAX);
        let stale = match cx.cr.get(&n.rule) {
            None => " UNKNOWN-RULE",
            Some(i) if text_hash(&cx.cr.rules[i]) != n.text_hash => " STALE",
            _ => "",
        };
        let t = tests.get(&n.rule).map(|t| format!(" tests:{}", t.len())).unwrap_or_default();
        rows.push((pos, format!("{:<9} {:<13}{stale}{t} {}", n.rule, s, one_line(&n.reasoning, 90))));
    }
    if o.has("tests") && want.is_none() {
        for (rule, t) in &tests {
            if cx.notes.find(rule).is_none() && prefix_ok(rule, prefix) {
                let pos = cx.cr.get(rule).unwrap_or(usize::MAX);
                rows.push((pos, format!("{rule:<9} {:<13} tests: {}", "(no note)", t.join(", "))));
            }
        }
    }
    rows.sort();
    for (_, l) in rows {
        let _ = writeln!(out, "{l}");
    }
    let summary: Vec<String> = counts.iter().map(|(s, n)| format!("{s}: {n}")).collect();
    let tested = tests.keys().filter(|r| prefix_ok(r, prefix)).count();
    let _ = writeln!(
        out,
        "-- notes: {} | rules with tests: {tested} | CR {}",
        if summary.is_empty() { "none".into() } else { summary.join(", ") },
        cx.cr.effective
    );
    if !cx.notes.cr_effective.is_empty() && cx.notes.cr_effective != cx.cr.effective {
        let _ = writeln!(out, "-- notes were last checked against CR {}; run `tcg cr check`", cx.notes.cr_effective);
    }
    Ok(out)
}

fn check(cx: &Ctx) -> Result<(), String> {
    let mut bad = 0;
    for n in &cx.notes.notes {
        match cx.cr.get(&n.rule) {
            None => {
                bad += 1;
                println!("{}: no such rule in CR {} (renumbered or removed?)", n.rule, cx.cr.effective);
            }
            Some(i) if text_hash(&cx.cr.rules[i]) != n.text_hash => {
                bad += 1;
                println!(
                    "{}: rule text changed since the note was written; review, then `tcg cr rehash {}`",
                    n.rule, n.rule
                );
                println!("    now: {}", one_line(&cx.cr.rules[i].text, 150));
            }
            _ => {}
        }
    }
    let tests = tests_by_rule(&cx.root, &cx.cr);
    for (rule, t) in &tests {
        if cx.cr.get(rule).is_none() {
            bad += 1;
            println!("{rule}: cited by tests {} but not in CR {}", t.join(", "), cx.cr.effective);
        }
    }
    if bad == 0 {
        println!("ok: {} notes and {} tested rules match CR {}", cx.notes.notes.len(), tests.len(), cx.cr.effective);
        Ok(())
    } else {
        Err(format!("{bad} problem(s)"))
    }
}

fn rehash(cx: &mut Ctx, o: &crate::Opts) -> Result<(), String> {
    if o.files.is_empty() {
        return Err("usage: tcg cr rehash ID...".into());
    }
    for id in &o.files {
        let (_, r) = rule_of(cx, id)?;
        let (rid, h) = (r.id.clone(), text_hash(r));
        let n = cx.notes.notes.iter_mut().find(|n| n.rule == rid).ok_or_else(|| format!("no note on {rid}"))?;
        n.text_hash = h;
    }
    cx.notes.cr_effective = cx.cr.effective.clone();
    let path = cx.notes_path.clone();
    cx.notes.save(&path, &cx.cr)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRC: &str = "Magic\n\nThese rules are effective as of November 6, 2026.\n\nContents\n\n1. Game Concepts\n100. General\nGlossary\nCredits\n\n\
1. Game Concepts\n\n100. General\n\n100.1. First rule, see rules 100.1a–b and rule 101.\n\n100.1a Sub a.\nExample: An example.\n\n100.1b. Sub b.\n     continued\n\n100.2 Missing period.\n\n\
101. Next\n\n101.1. Mentions 100.1–2.\n\nGlossary\n\nAbility\n1. Text.\n2. More.\n\nDies\nSee 100.1.\n\nCredits\n\nx\n";

    #[test]
    fn parses_structure_and_quirks() {
        let cr = Cr::parse(SRC).unwrap();
        assert_eq!(cr.effective, "November 6, 2026");
        let ids: Vec<&str> = cr.rules.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["1", "100", "100.1", "100.1a", "100.1b", "100.2", "101", "101.1"]);
        let b = &cr.rules[cr.get("100.1b").unwrap()];
        assert_eq!(b.text, "Sub b.\ncontinued");
        assert_eq!(cr.rules[cr.get("100.1a").unwrap()].examples, ["An example."]);
        assert_eq!(cr.rules[cr.get("100.2").unwrap()].parent, cr.get("100"));
        assert_eq!(cr.glossary.len(), 2);
        assert_eq!(cr.glossary[0].text, "1. Text.\n2. More.");
    }

    #[test]
    fn citations_expand_ranges() {
        let cr = Cr::parse(SRC).unwrap();
        let ids = |v: &[usize]| v.iter().map(|&i| cr.rules[i].id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&cr.rules[cr.get("100.1").unwrap()].cites), ["100.1a", "100.1b", "101"]);
        assert_eq!(ids(&cr.rules[cr.get("101.1").unwrap()].cites), ["100.1", "100.2"]);
    }

    #[test]
    fn parses_the_real_cr() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/cr/cr.txt");
        let Ok(src) = std::fs::read_to_string(root) else { return };
        let cr = Cr::parse(&src).unwrap();
        for id in ["613.6", "616.1", "704.5a", "733.4", "119.1d", "606.5"] {
            assert!(cr.get(id).is_some(), "{id} missing");
        }
        assert!(cr.rules.len() > 3000);
        assert!(cr.glossary.iter().any(|t| t.name == "Dies"));
        let c = &cr.rules[cr.get("603.3d").unwrap()].cites;
        assert!(c.contains(&cr.get("601.2c").unwrap()) && c.contains(&cr.get("601.2d").unwrap()));
    }
}
