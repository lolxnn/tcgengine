//! `tcg-cr` (alias `cargo cr`): query and annotate the Comprehensive Rules.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use regex::RegexBuilder;
use tcg_cr::{Kind, Note, Notes, Rules, STATUSES, scan_test_citations, tests_by_entry, text_hash};

const USAGE: &str = "\
usage: cargo cr <command> [--cr FILE] [--notes FILE]

reading
  show ID... [--brief]          an entry with its sub-rules, examples, note and tests
  search WORD... [--regex RE] [--in PREFIX] [--status S] [--glossary] [--limit N]
                                entries whose text, examples or note contain every WORD
  refs ID                       what ID (or its sub-rules) cites, and what cites it
  term WORD...                  glossary entry (exact, else containing)
annotating
  annotate ID [--status S] [--reasoning TEXT] [--code REF]... [--design REF]... [--tag T]...
              [--replace] [--clear]
                                lists append unless --replace; --clear removes the note
  status [--status S] [--in PREFIX] [--tests]
                                notes (and with --tests, tested rules without notes)
  check                         notes on unknown or changed rules; test citations not in the CR
  rehash ID...                  accept the current text of reviewed rules
  reset                         every note back to status `needed`, code links dropped, rehashed
                                (done once at the start of the rewrite)

ID: rule number (613.6, 613.8a), section (613) or chapter (6). PREFIX: number prefix (6, 61, 613.).
S: needed | implemented | partial | gated | out-of-scope.
Files default to docs/cr/cr.txt and docs/cr/annotations.json, found from the current directory up.";

struct Args {
    words: Vec<String>,
    values: Vec<(String, String)>,
    flags: Vec<String>,
}

const VALUED: [&str; 10] = ["cr", "notes", "regex", "in", "status", "limit", "reasoning", "code", "design", "tag"];

impl Args {
    fn parse(raw: &[String]) -> Args {
        let mut a = Args { words: Vec::new(), values: Vec::new(), flags: Vec::new() };
        let mut it = raw.iter();
        while let Some(x) = it.next() {
            match x.strip_prefix("--") {
                Some(k) if VALUED.contains(&k) => {
                    if let Some(v) = it.next() {
                        a.values.push((k.to_string(), v.clone()));
                    }
                }
                Some(k) => a.flags.push(k.to_string()),
                None => a.words.push(x.clone()),
            }
        }
        a
    }
    fn value(&self, k: &str) -> Option<&str> {
        self.values.iter().rev().find(|(key, _)| key == k).map(|(_, v)| v.as_str())
    }
    fn all(&self, k: &str) -> Vec<String> {
        self.values.iter().filter(|(key, _)| key == k).map(|(_, v)| v.clone()).collect()
    }
    fn flag(&self, k: &str) -> bool {
        self.flags.iter().any(|f| f == k)
    }
}

struct Ctx {
    root: PathBuf,
    rules: Rules,
    notes: Notes,
    notes_path: PathBuf,
}

impl Ctx {
    fn load(a: &Args) -> Result<Ctx, String> {
        let root = std::env::current_dir()
            .ok()
            .and_then(|d| d.ancestors().find(|p| p.join("docs/cr/cr.txt").is_file()).map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        let cr = a.value("cr").map(PathBuf::from).unwrap_or_else(|| root.join("docs/cr/cr.txt"));
        let notes_path = a.value("notes").map(PathBuf::from).unwrap_or_else(|| root.join("docs/cr/annotations.json"));
        let src = std::fs::read_to_string(&cr).map_err(|e| format!("{}: {e}", cr.display()))?;
        Ok(Ctx { rules: Rules::parse(&src)?, notes: Notes::load(&notes_path)?, notes_path, root })
    }

    fn entry(&self, id: &str) -> Result<usize, String> {
        self.rules.find(id).ok_or_else(|| format!("{id}: not in the CR effective {}", self.rules.effective))
    }

    fn tests(&self) -> BTreeMap<String, Vec<String>> {
        tests_by_entry(&self.rules, &scan_test_citations(&self.root))
    }

    fn save(&mut self) -> Result<(), String> {
        self.notes.cr_effective = self.rules.effective.clone();
        let path = self.notes_path.clone();
        self.notes.save(&path, &self.rules)
    }
}

fn heading(kind: Kind, id: &str, text: &str) -> String {
    match kind {
        Kind::Subrule => format!("{id} {text}"),
        _ => format!("{id}. {text}"),
    }
}

fn line(s: &str, max: usize) -> String {
    let flat = s.replace('\n', " ");
    if flat.chars().count() <= max { flat } else { format!("{}…", flat.chars().take(max).collect::<String>()) }
}

fn write_note(out: &mut String, n: &Note, current_hash: &str, pad: &str) {
    let stale = if n.text_hash == current_hash { "" } else { " — STALE: the rule changed since this was written" };
    let _ = writeln!(out, "{pad}[note] {}{stale}", n.status.as_deref().unwrap_or("-"));
    for l in n.reasoning.lines() {
        let _ = writeln!(out, "{pad}  {l}");
    }
    for (label, list) in [("code", &n.code), ("design", &n.design), ("tags", &n.tags)] {
        if !list.is_empty() {
            let _ = writeln!(out, "{pad}  {label}: {}", list.join(", "));
        }
    }
}

fn show(cx: &Ctx, a: &Args) -> Result<String, String> {
    if a.words.is_empty() {
        return Err("usage: cargo cr show ID... [--brief]".into());
    }
    let tests = cx.tests();
    let mut out = String::new();
    for id in &a.words {
        let top = cx.entry(id)?;
        let path: Vec<String> = cx
            .rules
            .ancestors(top)
            .iter()
            .map(|&p| {
                let e = cx.rules.get(p);
                heading(e.kind, &e.id, &e.text)
            })
            .collect();
        let _ = writeln!(
            out,
            "{}{}CR effective {}\n",
            path.join(" › "),
            if path.is_empty() { "" } else { "\n" },
            cx.rules.effective
        );
        let depth0 = cx.rules.ancestors(top).len();
        for i in cx.rules.subtree(top) {
            let e = cx.rules.get(i);
            let pad = "  ".repeat(cx.rules.ancestors(i).len() - depth0);
            let h = heading(e.kind, &e.id, &e.text);
            if a.flag("brief") && i != top {
                let _ = writeln!(out, "{pad}{}", line(&h, 110));
            } else {
                let _ = writeln!(out, "{pad}{}", h.replace('\n', &format!("\n{pad}  ")));
                for ex in &e.examples {
                    let _ = writeln!(out, "{pad}  Example: {ex}");
                }
            }
            if let Some(n) = cx.notes.get(&e.id) {
                write_note(&mut out, n, &text_hash(e), &format!("{pad}  "));
            }
            if let Some(t) = tests.get(&e.id) {
                let _ = writeln!(out, "{pad}  [tests] {}", t.join(", "));
            }
        }
        let cited_by = cx.rules.entries.iter().filter(|e| e.cites.contains(&top)).count();
        let _ = writeln!(
            out,
            "\n({} is cited by {cited_by} entries: `cargo cr refs {}`)\n",
            cx.rules.get(top).id,
            cx.rules.get(top).id
        );
    }
    Ok(out)
}

fn search(cx: &Ctx, a: &Args) -> Result<String, String> {
    let words: Vec<String> = a.words.iter().map(|w| w.to_lowercase()).collect();
    let regex = a
        .value("regex")
        .map(|r| RegexBuilder::new(r).case_insensitive(true).build().map_err(|e| e.to_string()))
        .transpose()?;
    if words.is_empty() && regex.is_none() {
        return Err(
            "usage: cargo cr search WORD... [--regex RE] [--in PREFIX] [--status S] [--glossary] [--limit N]".into()
        );
    }
    let limit: usize = a.value("limit").map_or(Ok(50), str::parse).map_err(|_| "--limit: not a number")?;
    let matches = |text: &str| {
        let low = text.to_lowercase();
        words.iter().all(|w| low.contains(w.as_str())) && regex.as_ref().is_none_or(|r| r.is_match(text))
    };
    let mut out = String::new();
    let mut found = 0usize;
    if a.flag("glossary") {
        for t in &cx.rules.glossary {
            if matches(&format!("{}\n{}", t.term, t.definition)) {
                found += 1;
                if found <= limit {
                    let _ = writeln!(out, "{}: {}", t.term, line(&t.definition, 140));
                }
            }
        }
    } else {
        for e in &cx.rules.entries {
            if a.value("in").is_some_and(|p| !e.id.starts_with(p)) {
                continue;
            }
            let note = cx.notes.get(&e.id);
            if let Some(s) = a.value("status")
                && note.and_then(|n| n.status.as_deref()) != Some(s)
            {
                continue;
            }
            let mut text = e.text.clone();
            for ex in &e.examples {
                text.push('\n');
                text.push_str(ex);
            }
            if let Some(n) = note {
                text.push('\n');
                text.push_str(&n.reasoning);
            }
            if matches(&text) {
                found += 1;
                if found <= limit {
                    let mark = note.and_then(|n| n.status.as_deref()).map(|s| format!(" [{s}]")).unwrap_or_default();
                    let _ = writeln!(out, "{:<9}{mark} {}", e.id, line(&e.text, 130));
                }
            }
        }
    }
    let more = if found > limit { format!(", first {limit} shown (--limit)") } else { String::new() };
    let _ = writeln!(out, "-- {found} match{}{more}", if found == 1 { "" } else { "es" });
    Ok(out)
}

fn refs(cx: &Ctx, a: &Args) -> Result<String, String> {
    let id = a.words.first().ok_or("usage: cargo cr refs ID")?;
    let top = cx.entry(id)?;
    let inside = cx.rules.subtree(top);
    let e = cx.rules.get(top);
    let mut out = format!("{}\n\ncites:\n", line(&heading(e.kind, &e.id, &e.text), 120));
    let mut cites: Vec<usize> =
        inside.iter().flat_map(|&i| cx.rules.get(i).cites.iter().copied()).filter(|c| !inside.contains(c)).collect();
    cites.sort_unstable();
    cites.dedup();
    for c in cites {
        let x = cx.rules.get(c);
        let _ = writeln!(out, "  {}", line(&heading(x.kind, &x.id, &x.text), 110));
    }
    let _ = writeln!(out, "\ncited by (outside {}):", e.id);
    for (i, x) in cx.rules.entries.iter().enumerate() {
        if !inside.contains(&i) && x.cites.iter().any(|c| inside.contains(c)) {
            let _ = writeln!(out, "  {}", line(&heading(x.kind, &x.id, &x.text), 110));
        }
    }
    Ok(out)
}

fn term(cx: &Ctx, a: &Args) -> Result<String, String> {
    let w = a.words.join(" ").to_lowercase();
    if w.is_empty() {
        return Err("usage: cargo cr term WORD...".into());
    }
    let exact: Vec<_> = cx.rules.glossary.iter().filter(|t| t.term.to_lowercase() == w).collect();
    let hits = if exact.is_empty() {
        cx.rules.glossary.iter().filter(|t| t.term.to_lowercase().contains(&w)).collect()
    } else {
        exact
    };
    if hits.is_empty() {
        return Err(format!("no glossary term matches {w:?}; try `cargo cr search {w} --glossary`"));
    }
    Ok(hits.iter().map(|t| format!("{}\n{}\n\n", t.term, t.definition)).collect())
}

fn annotate(cx: &mut Ctx, a: &Args) -> Result<String, String> {
    let id = a.words.first().ok_or("usage: cargo cr annotate ID [--status S] [--reasoning TEXT] [--code REF]... [--design REF]... [--tag T]... [--replace] [--clear]")?;
    let e = cx.rules.get(cx.entry(id)?);
    let (rule, hash) = (e.id.clone(), text_hash(e));
    if let Some(s) = a.value("status")
        && !STATUSES.contains(&s)
    {
        return Err(format!("--status: one of {}", STATUSES.join(", ")));
    }
    if a.flag("clear") {
        cx.notes.notes.retain(|n| n.rule != rule);
    } else {
        let n = cx.notes.get_or_insert(&rule);
        if let Some(s) = a.value("status") {
            n.status = Some(s.to_string());
        }
        if let Some(r) = a.value("reasoning") {
            n.reasoning = r.to_string();
        }
        for (key, list) in [("code", &mut n.code), ("design", &mut n.design), ("tag", &mut n.tags)] {
            let new = a.all(key);
            if a.flag("replace") && !new.is_empty() {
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
    cx.save()?;
    Ok(format!("{} {rule}\n", if a.flag("clear") { "cleared" } else { "annotated" }))
}

fn status(cx: &Ctx, a: &Args) -> Result<String, String> {
    let tests = cx.tests();
    let prefix = a.value("in");
    let in_scope = |id: &str| prefix.is_none_or(|p| id.starts_with(p));
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut rows: Vec<(usize, String)> = Vec::new();
    for n in cx.notes.notes.iter().filter(|n| in_scope(&n.rule)) {
        let s = n.status.clone().unwrap_or_else(|| "-".into());
        *counts.entry(s.clone()).or_default() += 1;
        if a.value("status").is_some_and(|w| w != s) {
            continue;
        }
        let at = cx.rules.find(&n.rule);
        let flag = match at {
            None => " UNKNOWN",
            Some(i) if text_hash(cx.rules.get(i)) != n.text_hash => " STALE",
            _ => "",
        };
        let t = tests.get(&n.rule).map(|t| format!(" tests:{}", t.len())).unwrap_or_default();
        rows.push((at.unwrap_or(usize::MAX), format!("{:<9} {s:<13}{flag}{t} {}", n.rule, line(&n.reasoning, 90))));
    }
    if a.flag("tests") && a.value("status").is_none() {
        for (rule, t) in tests.iter().filter(|(r, _)| in_scope(r) && cx.notes.get(r).is_none()) {
            rows.push((
                cx.rules.find(rule).unwrap_or(usize::MAX),
                format!("{rule:<9} {:<13} tests: {}", "(no note)", t.join(", ")),
            ));
        }
    }
    rows.sort();
    let mut out: String = rows.into_iter().map(|(_, r)| r + "\n").collect();
    let summary: Vec<String> = counts.iter().map(|(s, n)| format!("{s}: {n}")).collect();
    let tested = tests.keys().filter(|r| in_scope(r)).count();
    let _ = writeln!(
        out,
        "-- notes: {} | entries with tests: {tested} | CR {}",
        if summary.is_empty() { "none".into() } else { summary.join(", ") },
        cx.rules.effective
    );
    Ok(out)
}

fn check(cx: &Ctx) -> Result<String, String> {
    let mut problems = Vec::new();
    for n in &cx.notes.notes {
        match cx.rules.find(&n.rule) {
            None => problems
                .push(format!("{}: no such entry in CR {} (renumbered or removed?)", n.rule, cx.rules.effective)),
            Some(i) if text_hash(cx.rules.get(i)) != n.text_hash => problems.push(format!(
                "{}: the rule changed since the note was written; review it, then `cargo cr rehash {}`\n    now: {}",
                n.rule,
                n.rule,
                line(&cx.rules.get(i).text, 150)
            )),
            _ => {}
        }
    }
    let tests = cx.tests();
    for (cite, names) in &tests {
        if cx.rules.find(cite).is_none() {
            problems.push(format!("{cite}: cited by {} but not in CR {}", names.join(", "), cx.rules.effective));
        }
    }
    if problems.is_empty() {
        Ok(format!(
            "ok: {} notes and {} cited entries match CR {}\n",
            cx.notes.notes.len(),
            tests.len(),
            cx.rules.effective
        ))
    } else {
        Err(format!("{}\n{} problem(s)", problems.join("\n"), problems.len()))
    }
}

fn rehash(cx: &mut Ctx, a: &Args) -> Result<String, String> {
    if a.words.is_empty() {
        return Err("usage: cargo cr rehash ID...".into());
    }
    for id in &a.words {
        let e = cx.rules.get(cx.entry(id)?);
        let (rule, hash) = (e.id.clone(), text_hash(e));
        cx.notes.notes.iter_mut().find(|n| n.rule == rule).ok_or_else(|| format!("{rule}: no note"))?.text_hash = hash;
    }
    cx.save()?;
    Ok(format!("rehashed {}\n", a.words.join(", ")))
}

fn reset(cx: &mut Ctx) -> Result<String, String> {
    let mut n = 0;
    for note in cx.notes.notes.iter_mut() {
        if let Some(i) = cx.rules.find(&note.rule) {
            note.status = Some("needed".into());
            note.code.clear();
            note.text_hash = text_hash(cx.rules.get(i));
            n += 1;
        }
    }
    cx.save()?;
    Ok(format!("reset {n} notes to `needed`, code links dropped\n"))
}

fn run(raw: &[String]) -> Result<String, String> {
    let Some(cmd) = raw.first() else { return Err(USAGE.into()) };
    let a = Args::parse(&raw[1..]);
    if !["show", "search", "refs", "term", "annotate", "status", "check", "rehash", "reset"].contains(&cmd.as_str()) {
        return Err(USAGE.into());
    }
    let mut cx = Ctx::load(&a)?;
    match cmd.as_str() {
        "show" => show(&cx, &a),
        "search" => search(&cx, &a),
        "refs" => refs(&cx, &a),
        "term" => term(&cx, &a),
        "annotate" => annotate(&mut cx, &a),
        "status" => status(&cx, &a),
        "check" => check(&cx),
        "rehash" => rehash(&mut cx, &a),
        _ => reset(&mut cx),
    }
}

fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    match run(&raw) {
        Ok(out) => {
            print!("{out}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
