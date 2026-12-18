//! `tcg verify`: the per-card verification record, `cards/verify/` (master plan step 4;
//! `docs/reports/2026-12-02-step-4-record-proposal.md`, decided 2026-12-02; `cards/verify/README.md`).
//!
//! One TSV per check run, append-only: a correction is a newer row, and the latest row per (card,
//! check, ref) wins (files in name order, which starts with the date; rows in file order). Every
//! value is checked against the vocabularies below: an unknown one is refused, never written.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use tcg_ir::CardDef;
use tcg_ir::stable::{card_hash, hex};

pub const USAGE: &str = "\
  tcg verify hash FILE...          each card file's hash (and the corpus version, `lang`)
  tcg verify record --check C --result R [--class X] [--tokens N] [--batch B] [--ref P] [--note T]
                    [--drafted 'fragarach@COMMIT TIER'] [--label L] FILE...
                                   write one row per card file to a new run file of cards/verify/;
                                   --from TSV instead of --result…: one row per line (FILE RESULT
                                   CLASS TOKENS BATCH REF NOTE [DRAFTED], `-` for none)
  tcg verify gate --write|--check  --write: a gate row for every card whose hash (or gate result)
                                   has none yet; --check: fail if one has none (the commit gate),
                                   or if a row of the record is invalid
  tcg verify scenarios [--files PREFIX] [--batch B] [--tokens N]
                                   run cards/scenarios; a row per test whose result or card hash
                                   changed (the card: the test name's part before ':'); --files:
                                   only the files whose name starts with PREFIX (a batch's own, so
                                   its --batch and --tokens go on its rows only)
  tcg verify xmage                 from target/xmage/report.tsv (run `tcg xmage` first): a row per
                                   card a test names, when its result or hash changed
  tcg verify stale [--check C]     rows whose card hash changed since (stale), and for blind and
                                   audit rows the kernel commits since that touched a form the card
                                   uses (a ranking for re-audit, not a verdict)";

/// The record's columns, in order. `drafted` (arch: authoring.designed.drafted-by, owner 2026-12-18) is the 14th:
/// files written before it have the first 13, and their rows read as `-` there.
pub const COLUMNS: [&str; 14] = [
    "card", "date", "commit", "kernel", "lang", "hash", "check", "result", "class", "tokens", "batch", "ref", "note",
    "drafted",
];

/// The tiers of a fragarach draft (arch: fragarach.tiers).
pub const TIERS: [&str; 3] = ["clean", "flagged", "refused"];

/// The checks and the results each may record.
pub const CHECKS: [(&str, &[&str]); 5] = [
    ("gate", &["pass", "refused"]),
    (
        "blind",
        &["equal", "equivalent", "wrong", "second-wrong", "both-wrong", "differs", "blind-refused", "not-written"],
    ),
    ("scenario", &["pass", "fail"]),
    ("xmage", &["pass", "fail", "error", "known", "disputed", "ambiguous"]),
    ("audit", &["right", "wrong"]),
];

/// The error classes (proposal §4): 1–4 the card is right and something else wrong, 5–14 the card is
/// wrong; `other` needs a note.
pub const CLASSES: [&str; 15] = [
    "kernel",
    "compiler",
    "runner",
    "test",
    "approximation",
    "data",
    "identity",
    "condition",
    "sequence",
    "choice",
    "n-player",
    "scope",
    "value",
    "form-meaning",
    "other",
];

/// Results that say something is wrong: they need a class.
const NEEDS_CLASS: [&str; 3] = ["wrong", "second-wrong", "both-wrong"];

pub type Row = [String; 14];

fn col(name: &str) -> usize {
    COLUMNS.iter().position(|c| *c == name).expect("a column")
}

/// Why a row is invalid, if it is.
pub fn invalid(r: &Row) -> Option<String> {
    let get = |c: &str| r[col(c)].as_str();
    let hex16 = |s: &str| s == "?" || (s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    let Some((_, results)) = CHECKS.iter().find(|(c, _)| *c == get("check")) else {
        return Some(format!("unknown check `{}`", get("check")));
    };
    if !results.contains(&get("result")) {
        return Some(format!("unknown result `{}` for check {}: {}", get("result"), get("check"), results.join(" ")));
    }
    let class = get("class");
    if class != "-" && !CLASSES.contains(&class) {
        return Some(format!("unknown class `{class}`: {}", CLASSES.join(" ")));
    }
    let wrong = NEEDS_CLASS.contains(&get("result")) || (get("check") == "audit" && get("result") == "wrong");
    if wrong && class == "-" {
        return Some(format!("result {} needs a class", get("result")));
    }
    if class == "other" && get("note") == "-" {
        return Some("class other needs a note (it becomes a class proposal)".into());
    }
    let tokens = get("tokens");
    if tokens != "-" && tokens.trim_start_matches('~').parse::<u64>().is_err() {
        return Some(format!("tokens `{tokens}`: an integer, ~N (an estimate) or -"));
    }
    if !hex16(get("hash")) || !hex16(get("lang")) {
        return Some("hash and lang: 16 hex digits, or ? (not recoverable)".into());
    }
    let date = get("date").as_bytes();
    if date.len() != 10 || date[4] != b'-' || date[7] != b'-' {
        return Some(format!("date `{}`: YYYY-MM-DD", get("date")));
    }
    if get("card").is_empty() || get("card").contains('/') {
        return Some(format!("card `{}`: a card file's stem", get("card")));
    }
    let drafted = get("drafted");
    if drafted != "-" {
        let ok = drafted.split_once(' ').is_some_and(|(by, tier)| {
            by.strip_prefix("fragarach@").is_some_and(|c| c.len() >= 7 && c.bytes().all(|b| b.is_ascii_hexdigit()))
                && TIERS.contains(&tier)
        });
        if !ok {
            return Some(format!("drafted `{drafted}`: `fragarach@COMMIT TIER` (tier: {}) or -", TIERS.join(" ")));
        }
    }
    if r.iter().any(|f| f.is_empty() || f.contains('\t') || f.contains('\n')) {
        return Some("an empty field, or a tab or newline in one (`-` for none)".into());
    }
    None
}

/// Every row of the record, in order (files by name), with where it is; or the first error.
pub fn read_record(root: &Path) -> Result<Vec<(String, Row)>, String> {
    let dir = root.join("cards/verify");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "tsv")).collect())
        .unwrap_or_default();
    // By name without `.tsv`: `DATE-CHECK` before `DATE-CHECK-2` and `DATE-CHECK-LABEL` (by the full
    // name, `-` sorts before `.`, and a later run of the same day would read as an earlier one).
    files.sort_by_key(|p| p.file_stem().unwrap_or_default().to_os_string());
    let mut rows = Vec::new();
    for f in files {
        let name = f.file_name().unwrap_or_default().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&f).map_err(|e| format!("{name}: {e}"))?;
        // The number of columns of this file's header: all of them, or the 13 before `drafted`.
        let mut width = None;
        for (i, line) in text.lines().enumerate() {
            if line.starts_with('#') || line.is_empty() {
                continue;
            }
            let fields: Vec<&str> = line.split('\t').collect();
            let Some(width) = width else {
                if fields != COLUMNS && fields != COLUMNS[..COLUMNS.len() - 1] {
                    return Err(format!("{name}:{}: the header must be the columns: {}", i + 1, COLUMNS.join(" ")));
                }
                width = Some(fields.len());
                continue;
            };
            if fields.len() != width {
                return Err(format!("{name}:{}: {} fields, not {width}", i + 1, fields.len()));
            }
            let row: Row = fields
                .iter()
                .map(|s| s.to_string())
                .chain(std::iter::repeat_n("-".to_string(), COLUMNS.len() - width))
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| format!("{name}:{}: {} fields, not {}", i + 1, fields.len(), COLUMNS.len()))?;
            if let Some(why) = invalid(&row) {
                return Err(format!("{name}:{}: {why}", i + 1));
            }
            rows.push((format!("{name}:{}", i + 1), row));
        }
    }
    Ok(rows)
}

/// The latest row per (card, check, ref).
pub fn latest(rows: &[(String, Row)]) -> HashMap<(String, String, String), Row> {
    let mut out = HashMap::new();
    for (_, r) in rows {
        out.insert((r[col("card")].clone(), r[col("check")].clone(), r[col("ref")].clone()), r.clone());
    }
    out
}

/// A field as the record writes it: `-` for nothing, no tabs or newlines.
pub fn field(s: &str) -> String {
    let s = s.replace(['\t', '\n', '\r'], " ");
    let s = s.trim();
    if s.is_empty() { "-".into() } else { s.to_string() }
}

/// Write a new run file `cards/verify/DATE-CHECK[-LABEL].tsv` (`-2`, `-3`… if taken); never an
/// existing one. Every row is validated first.
pub fn write_run(
    root: &Path,
    date: &str,
    check: &str,
    label: &str,
    about: &[String],
    rows: &[Row],
) -> Result<PathBuf, String> {
    for r in rows {
        if let Some(why) = invalid(r) {
            return Err(format!("{}: {why}", r[0]));
        }
    }
    let dir = root.join("cards/verify");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let base =
        if label.is_empty() || label == "-" { format!("{date}-{check}") } else { format!("{date}-{check}-{label}") };
    let mut path = dir.join(format!("{base}.tsv"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{base}-{n}.tsv"));
        n += 1;
    }
    let mut text = String::new();
    for a in about {
        text.push_str(&format!("# {}\n", field(a)));
    }
    text.push_str(&COLUMNS.join("\t"));
    text.push('\n');
    for r in rows {
        text.push_str(&r.join("\t"));
        text.push('\n');
    }
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Today, local time (`date +%F`, the date the commits and reports carry), as YYYY-MM-DD; UTC if
/// `date` can't be run.
fn today() -> String {
    if let Ok(o) = std::process::Command::new("date").arg("+%F").output() {
        let d = String::from_utf8_lossy(&o.stdout).trim().to_string();
        if d.len() == 10 {
            return d;
        }
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    // Days to civil date (Howard Hinnant's algorithm).
    let z = (secs / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

fn git(root: &Path, args: &[&str]) -> String {
    std::process::Command::new("git")
        .args(args)
        .current_dir(root)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

/// What every row of a run shares, and how cards are compiled and hashed.
pub struct Ctx {
    pub root: PathBuf,
    prelude: tcg_lang::Prelude,
    keywords: Vec<(String, Vec<tcg_ir::Ability>)>,
    pub lang: String,
    pub date: String,
    /// HEAD (8 digits), `+` if `cards/` (but `cards/verify/`) or `crates/` has uncommitted changes.
    pub commit: String,
    /// The last commit touching `crates/tcg-kernel`.
    pub kernel: String,
}

impl Ctx {
    pub fn new() -> Ctx {
        let root = tcg_harness::repo_root();
        let src = std::fs::read_to_string(root.join("cards/prelude.card")).expect("cards/prelude.card");
        let prelude = tcg_lang::load_prelude(&src).expect("prelude compiles");
        let keywords = prelude.keywords().expect("keywords compile");
        let lang = hex(prelude.version().expect("prelude version"));
        // The record's own new files don't make the tree dirty.
        let dirty = !git(&root, &["status", "--porcelain", "--", "cards", "crates", ":!cards/verify"]).is_empty();
        let commit = git(&root, &["rev-parse", "--short=8", "HEAD"]) + if dirty { "+" } else { "" };
        let kernel = git(&root, &["log", "-1", "--format=%h", "--abbrev=8", "--", "crates/tcg-kernel"]);
        Ctx { root, prelude, keywords, lang, date: today(), commit, kernel }
    }

    pub fn compile(&self, path: &Path) -> Result<Vec<CardDef>, String> {
        let src = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        tcg_lang::compile_source(&src, &self.prelude).map_err(|e| format!("{e:?}"))
    }

    pub fn hash(&self, defs: &[CardDef]) -> String {
        hex(card_hash(defs, &self.keywords))
    }

    /// A row for a card, with this run's date, commits and corpus version.
    #[allow(clippy::too_many_arguments)]
    pub fn row(
        &self,
        card: &str,
        hash: &str,
        check: &str,
        result: &str,
        class: &str,
        tokens: &str,
        batch: &str,
        r#ref: &str,
        note: &str,
        drafted: &str,
    ) -> Row {
        [
            card,
            &self.date,
            &self.commit,
            &self.kernel,
            &self.lang,
            hash,
            check,
            result,
            class,
            tokens,
            batch,
            r#ref,
            note,
            drafted,
        ]
        .map(field)
    }

    /// `cards/oracle/*.card`, sorted.
    fn card_files(&self) -> Vec<PathBuf> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(self.root.join("cards/oracle"))
            .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "card")).collect())
            .unwrap_or_default();
        files.sort();
        files
    }

    /// Every card file compiled: (stem, its cards or the error).
    fn corpus(&self) -> Vec<(String, Result<Vec<CardDef>, String>)> {
        self.card_files().iter().map(|f| (stem(f), self.compile(f))).collect()
    }

    fn about(&self, what: &str) -> Vec<String> {
        vec![
            format!("{what} (tcg verify, cards/verify/README.md)"),
            format!("{} at {}, kernel {}, lang {}", self.date, self.commit, self.kernel, self.lang),
        ]
    }
}

fn stem(p: &Path) -> String {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string()
}

/// Every name a card file's cards answer to (faces, halves, adventure, prepare spell), to its stem.
fn names(corpus: &[(String, Result<Vec<CardDef>, String>)]) -> HashMap<String, String> {
    fn add(d: &CardDef, stem: &str, out: &mut HashMap<String, String>) {
        out.entry(d.name.clone()).or_insert_with(|| stem.to_string());
        for f in [&d.back, &d.adventure, &d.prepare].into_iter().flatten() {
            add(f, stem, out);
        }
        for h in &d.halves {
            add(h, stem, out);
        }
    }
    let mut out = HashMap::new();
    for (stem, defs) in corpus {
        for d in defs.iter().flatten() {
            add(d, stem, &mut out);
        }
    }
    out
}

fn opt<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// The positional arguments: those that are neither an option nor an option's value.
fn positional<'a>(args: &'a [String], with_value: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if with_value.contains(&a.as_str()) {
            skip = true;
        } else if !a.starts_with("--") {
            out.push(a.as_str());
        }
    }
    out
}

pub fn main(args: &[String]) -> ExitCode {
    let fail = |m: String| {
        eprintln!("tcg verify: {m}");
        ExitCode::FAILURE
    };
    match args.first().map(String::as_str) {
        Some("hash") => {
            let ctx = Ctx::new();
            println!("# lang {}", ctx.lang);
            let mut bad = false;
            for f in &args[1..] {
                match ctx.compile(Path::new(f)) {
                    Ok(defs) => println!("{}\t{}", stem(Path::new(f)), ctx.hash(&defs)),
                    Err(e) => {
                        bad = true;
                        println!("{}\terror: {}", stem(Path::new(f)), field(&e));
                    }
                }
            }
            if bad { ExitCode::FAILURE } else { ExitCode::SUCCESS }
        }
        Some("record") => record(&args[1..]).unwrap_or_else(fail),
        Some("gate") => gate(&args[1..]).unwrap_or_else(fail),
        Some("scenarios") => scenarios(&args[1..]).unwrap_or_else(fail),
        Some("xmage") => xmage().unwrap_or_else(fail),
        Some("stale") => stale(&args[1..]).unwrap_or_else(fail),
        _ => {
            eprintln!("usage:\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}

fn record(args: &[String]) -> Result<ExitCode, String> {
    const VALUED: [&str; 10] =
        ["--check", "--result", "--class", "--tokens", "--batch", "--ref", "--note", "--drafted", "--label", "--from"];
    let ctx = Ctx::new();
    let check = opt(args, "--check").ok_or("--check C")?;
    // (file, result, class, tokens, batch, ref, note, drafted)
    let mut lines: Vec<[String; 8]> = Vec::new();
    if let Some(from) = opt(args, "--from") {
        let text = std::fs::read_to_string(from).map_err(|e| format!("{from}: {e}"))?;
        for (i, l) in text.lines().enumerate().filter(|(_, l)| !l.starts_with('#') && !l.trim().is_empty()) {
            let mut f: Vec<String> = l.split('\t').map(str::to_string).collect();
            if f.len() == 7 {
                f.push("-".into()); // no DRAFTED field
            }
            let a: [String; 8] = f.try_into().map_err(|_| {
                format!("{from}:{}: FILE RESULT CLASS TOKENS BATCH REF NOTE [DRAFTED], tab-separated", i + 1)
            })?;
            lines.push(a);
        }
    } else {
        let result = opt(args, "--result").ok_or("--result R")?;
        let o = |n: &str| opt(args, n).unwrap_or("-").to_string();
        for f in positional(args, &VALUED) {
            lines.push([
                f.to_string(),
                result.into(),
                o("--class"),
                o("--tokens"),
                o("--batch"),
                o("--ref"),
                o("--note"),
                o("--drafted"),
            ]);
        }
    }
    if lines.is_empty() {
        return Err("no card file given".into());
    }
    let mut rows = Vec::new();
    for [file, result, class, tokens, batch, r#ref, note, drafted] in &lines {
        let path = Path::new(file);
        if !path.exists() {
            return Err(format!("{file}: no such card file"));
        }
        // A card that doesn't compile now has no hash: `?`.
        let hash = ctx.compile(path).map_or("?".into(), |d| ctx.hash(&d));
        rows.push(ctx.row(&stem(path), &hash, check, result, class, tokens, batch, r#ref, note, drafted));
    }
    let label = opt(args, "--label").or(opt(args, "--batch")).unwrap_or("-");
    let path = write_run(
        &ctx.root,
        &ctx.date,
        check,
        label,
        &ctx.about(&format!("{check} rows written by `tcg verify record`")),
        &rows,
    )?;
    println!("{} rows: {}", rows.len(), path.strip_prefix(&ctx.root).unwrap_or(&path).display());
    Ok(ExitCode::SUCCESS)
}

/// Each card file's gate result now: `pass` (compiles, playable), `refused` (compiles, the kernel's
/// capability gate refuses it); with its hash. Files that don't compile, apart.
fn gate_now(ctx: &Ctx) -> (Vec<(String, String, &'static str)>, Vec<String>) {
    let corpus = ctx.corpus();
    let mut cards: Vec<CardDef> = Vec::new();
    let mut spans: Vec<(String, String, std::ops::Range<usize>)> = Vec::new();
    let mut broken = Vec::new();
    for (stem, defs) in corpus {
        match defs {
            Ok(defs) => {
                let start = cards.len();
                let hash = ctx.hash(&defs);
                cards.extend(defs);
                spans.push((stem, hash, start..cards.len()));
            }
            Err(e) => broken.push(format!("{stem}: {}", field(&e))),
        }
    }
    let db = tcg_kernel::CardDb::with_keywords(cards, ctx.keywords.clone()).expect("the corpus fits");
    let out = spans
        .into_iter()
        .map(|(stem, hash, ids)| {
            let ok = ids.into_iter().all(|i| matches!(db.support(tcg_kernel::CardId(i as u32)), Some(Ok(()))));
            (stem, hash, if ok { "pass" } else { "refused" })
        })
        .collect();
    (out, broken)
}

fn gate(args: &[String]) -> Result<ExitCode, String> {
    let write = args.iter().any(|a| a == "--write");
    if !write && !args.iter().any(|a| a == "--check") {
        return Err("gate --write | --check".into());
    }
    let ctx = Ctx::new();
    let record = read_record(&ctx.root)?;
    let last = latest(&record);
    let (now, broken) = gate_now(&ctx);
    let missing: Vec<&(String, String, &str)> = now
        .iter()
        .filter(|(stem, hash, result)| {
            last.get(&(stem.clone(), "gate".into(), "-".into()))
                .is_none_or(|r| r[col("hash")] != *hash || r[col("result")] != *result)
        })
        .collect();
    if !broken.is_empty() {
        for b in broken.iter().take(10) {
            println!("doesn't compile: {b}");
        }
        return Err(format!("{} card files don't compile", broken.len()));
    }
    if write {
        if missing.is_empty() {
            println!("every card's hash has its gate row ({} cards)", now.len());
            return Ok(ExitCode::SUCCESS);
        }
        let rows: Vec<Row> = missing
            .iter()
            .map(|(stem, hash, result)| ctx.row(stem, hash, "gate", result, "-", "-", "-", "-", "-", "-"))
            .collect();
        let path = write_run(
            &ctx.root,
            &ctx.date,
            "gate",
            "-",
            &ctx.about("gate rows: cards whose hash or gate result changed"),
            &rows,
        )?;
        println!("{} gate rows: {}", rows.len(), path.strip_prefix(&ctx.root).unwrap_or(&path).display());
        return Ok(ExitCode::SUCCESS);
    }
    if missing.is_empty() {
        println!("record: {} rows valid; every one of {} cards has a gate row for its hash", record.len(), now.len());
        return Ok(ExitCode::SUCCESS);
    }
    for (stem, hash, result) in missing.iter().take(20) {
        println!("no gate row: {stem} {hash} {result}");
    }
    Err(format!(
        "{} cards have no gate row for their current hash: run `tcg verify gate --write` and commit cards/verify/",
        missing.len()
    ))
}

/// The card a scenario is about: its name starts with the card's name, then `:`.
fn subject(test: &str, names: &HashMap<String, String>) -> Option<String> {
    let head = test.split(':').next()?.trim();
    names.get(head).cloned()
}

/// Write a row per (card, ref) whose result or hash differs from its latest row.
fn changed_rows(
    ctx: &Ctx,
    check: &str,
    found: Vec<(String, String, String, String, String)>,
) -> Result<Vec<Row>, String> {
    let record = read_record(&ctx.root)?;
    let last = latest(&record);
    Ok(found
        .into_iter()
        .filter(|(stem, hash, result, r#ref, _)| {
            last.get(&(stem.clone(), check.into(), field(r#ref)))
                .is_none_or(|r| r[col("hash")] != *hash || r[col("result")] != *result)
        })
        .map(|(stem, hash, result, r#ref, note)| {
            ctx.row(&stem, &hash, check, &result, "-", "-", "-", &r#ref, &note, "-")
        })
        .collect())
}

fn scenarios(args: &[String]) -> Result<ExitCode, String> {
    use tcg_harness::xmage;
    if let Some(a) = positional(args, &["--files", "--batch", "--tokens"]).first() {
        return Err(format!("unexpected argument {a}"));
    }
    let prefix = opt(args, "--files").unwrap_or("");
    let ctx = Ctx::new();
    let corpus = ctx.corpus();
    let names = names(&corpus);
    let hashes: HashMap<&str, String> =
        corpus.iter().filter_map(|(s, d)| d.as_ref().ok().map(|d| (s.as_str(), ctx.hash(d)))).collect();
    let dir = ctx.root.join("cards/scenarios");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|e| e.to_string())?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "sx"))
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(prefix)))
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(format!("no scenario file starts with {prefix:?}"));
    }
    let mut forms = Vec::new();
    for f in &files {
        let src = std::fs::read_to_string(f).map_err(|e| e.to_string())?;
        let file = f.file_name().unwrap_or_default().to_string_lossy().to_string();
        forms
            .extend(tcg_lang::read(&src).map_err(|e| format!("{file}: {e:?}"))?.into_iter().map(|x| (file.clone(), x)));
    }
    let db = tcg_harness::db();
    let outcomes = tcg_harness::par_seeds(0..forms.len() as u64, |i| {
        xmage::run(&db, &forms[i as usize].1, xmage::Dialect::Scenario)
    });
    let mut found = Vec::new();
    let mut unattributed = 0;
    for ((file, form), out) in forms.iter().zip(outcomes) {
        let name = xmage::test_name(form);
        let Some(stem) = subject(&name, &names) else {
            unattributed += 1;
            continue;
        };
        let (result, note) = match out {
            xmage::Outcome::Pass => ("pass", String::new()),
            other => ("fail", format!("{other:?}")),
        };
        let hash = hashes.get(stem.as_str()).cloned().unwrap_or_else(|| "?".into());
        found.push((stem, hash, result.to_string(), format!("cards/scenarios/{file}::{name}"), note));
    }
    let tests = found.len();
    let mut rows = changed_rows(&ctx, "scenario", found)?;
    for r in &mut rows {
        r[col("tokens")] = field(opt(args, "--tokens").unwrap_or("-"));
        r[col("batch")] = field(opt(args, "--batch").unwrap_or("-"));
    }
    println!(
        "{} scenarios: {tests} about one card, {unattributed} not (their name doesn't start with a card's)",
        forms.len()
    );
    if rows.is_empty() {
        println!("no result or hash changed");
        return Ok(ExitCode::SUCCESS);
    }
    let path = write_run(
        &ctx.root,
        &ctx.date,
        "scenario",
        opt(args, "--batch").unwrap_or("-"),
        &ctx.about("scenario rows: results or hashes that changed"),
        &rows,
    )?;
    println!("{} scenario rows: {}", rows.len(), path.strip_prefix(&ctx.root).unwrap_or(&path).display());
    Ok(ExitCode::SUCCESS)
}

/// Every string a form holds (card names, among others).
fn strings(x: &tcg_lang::Sx, out: &mut BTreeSet<String>) {
    match x {
        tcg_lang::Sx::Str(s, _) => {
            out.insert(s.clone());
        }
        tcg_lang::Sx::List(items, _) => items.iter().for_each(|i| strings(i, out)),
        tcg_lang::Sx::Atom(..) => {}
    }
}

fn xmage() -> Result<ExitCode, String> {
    let ctx = Ctx::new();
    let report = std::fs::read_to_string(ctx.root.join("target/xmage/report.tsv"))
        .map_err(|e| format!("target/xmage/report.tsv: {e} (run `tcg xmage` first)"))?;
    let tests = std::fs::read_to_string(ctx.root.join("target/xmage/tests.sx"))
        .map_err(|e| format!("target/xmage/tests.sx: {e} (scripts/xmage-import.py)"))?;
    let known: BTreeSet<String> = std::fs::read_to_string(ctx.root.join("scripts/xmage-known.txt"))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split('\t').next().map(String::from))
        .collect();
    let corpus = ctx.corpus();
    let names = names(&corpus);
    let hashes: HashMap<&str, String> =
        corpus.iter().filter_map(|(s, d)| d.as_ref().ok().map(|d| (s.as_str(), ctx.hash(d)))).collect();
    let mut cards_of: HashMap<String, BTreeSet<String>> = HashMap::new();
    for f in tcg_lang::read(&tests).map_err(|e| format!("tests.sx: {e:?}"))? {
        let mut s = BTreeSet::new();
        strings(&f, &mut s);
        cards_of
            .insert(tcg_harness::xmage::test_name(&f), s.into_iter().filter_map(|n| names.get(&n).cloned()).collect());
    }
    let mut found = Vec::new();
    let mut counted: BTreeMap<&str, usize> = BTreeMap::new();
    for line in report.lines().filter(|l| !l.starts_with('#')) {
        let mut f = line.splitn(3, '\t');
        let (Some(test), Some(status)) = (f.next(), f.next()) else { continue };
        let result = match status {
            "fail" | "error" if known.contains(test) => "known",
            s @ ("pass" | "fail" | "error" | "disputed" | "ambiguous") => s,
            _ => continue, // missing a card, unsupported: not run
        };
        *counted.entry(result).or_default() += 1;
        let note = f.next().unwrap_or("").chars().take(200).collect::<String>();
        for stem in cards_of.get(test).into_iter().flatten() {
            let hash = hashes.get(stem.as_str()).cloned().unwrap_or_else(|| "?".into());
            found.push((stem.clone(), hash, result.to_string(), test.to_string(), note.clone()));
        }
    }
    let n = found.len();
    let rows = changed_rows(&ctx, "xmage", found)?;
    println!("tests run, by result: {counted:?}; {n} (card, test) pairs");
    if rows.is_empty() {
        println!("no result or hash changed");
        return Ok(ExitCode::SUCCESS);
    }
    let path = write_run(
        &ctx.root,
        &ctx.date,
        "xmage",
        "-",
        &ctx.about("xmage rows: results or hashes that changed (target/xmage/report.tsv)"),
        &rows,
    )?;
    println!("{} xmage rows: {}", rows.len(), path.strip_prefix(&ctx.root).unwrap_or(&path).display());
    Ok(ExitCode::SUCCESS)
}

/// The IR's variant names a card's compiled text uses (its forms, as the kernel matches them).
fn variants(defs: &[CardDef]) -> BTreeSet<String> {
    let text = format!("{defs:?}");
    let mut out = BTreeSet::new();
    let mut in_str = false;
    let mut word = String::new();
    let mut prev = '\0';
    for c in text.chars() {
        if c == '"' && prev != '\\' {
            in_str = !in_str;
        }
        if !in_str && (c.is_ascii_alphanumeric() || c == '_') {
            word.push(c);
        } else {
            if word.starts_with(|w: char| w.is_ascii_uppercase()) {
                out.insert(core::mem::take(&mut word));
            }
            word.clear();
        }
        prev = c;
    }
    out
}

fn stale(args: &[String]) -> Result<ExitCode, String> {
    let only = opt(args, "--check");
    let ctx = Ctx::new();
    let record = read_record(&ctx.root)?;
    let corpus: HashMap<String, Result<Vec<CardDef>, String>> = ctx.corpus().into_iter().collect();
    // Kernel commits, newest first, and the identifiers each one's changes name (changed lines and
    // the function each hunk is in): an approximation of "touched an arm or function naming a form".
    let commits: Vec<String> = git(&ctx.root, &["log", "--format=%h", "--abbrev=8", "--", "crates/tcg-kernel"])
        .lines()
        .map(String::from)
        .collect();
    let mut touched: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut idents = |c: &str| -> BTreeSet<String> {
        touched
            .entry(c.to_string())
            .or_insert_with(|| {
                let diff = git(&ctx.root, &["show", "-U0", "--format=", c, "--", "crates/tcg-kernel"]);
                let mut out = BTreeSet::new();
                for l in diff.lines().filter(|l| {
                    (l.starts_with('+') || l.starts_with('-') || l.starts_with("@@"))
                        && !l.starts_with("+++")
                        && !l.starts_with("---")
                }) {
                    for w in l.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                        if w.starts_with(|c: char| c.is_ascii_uppercase()) {
                            out.insert(w.to_string());
                        }
                    }
                }
                out
            })
            .clone()
    };
    let mut out: Vec<(usize, String)> = Vec::new();
    let (mut n_stale, mut n_current, mut n_unknown) = (0, 0, 0);
    for ((card, check, r#ref), row) in latest(&record) {
        if only.is_some_and(|c| c != check) {
            continue;
        }
        let now = match corpus.get(&card) {
            Some(Ok(d)) => d,
            _ => {
                out.push((usize::MAX, format!("{card}\t{check}\t{ref}\t{}\tno card file now", row[col("date")])));
                continue;
            }
        };
        let hash = ctx.hash(now);
        if row[col("hash")] == "?" {
            n_unknown += 1;
        } else if row[col("hash")] != hash {
            n_stale += 1;
            out.push((usize::MAX - 1, format!("{card}\t{check}\t{ref}\t{}\tstale: hash changed", row[col("date")])));
            continue;
        } else {
            n_current += 1;
        }
        if check == "blind" || check == "audit" {
            let since = row[col("kernel")].as_str();
            let Some(end) = commits.iter().position(|c| c.starts_with(since) || since.starts_with(c.as_str())) else {
                continue;
            };
            let used = variants(now);
            let n = commits[..end].iter().filter(|c| !idents(c).is_disjoint(&used)).count();
            if n > 0 {
                out.push((n, format!("{card}\t{check}\t{ref}\t{}\tkernel-touched {n}", row[col("date")])));
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    println!("# card\tcheck\tref\tdate\tstatus");
    for (_, l) in &out {
        println!("{l}");
    }
    println!(
        "# {n_stale} stale (hash changed), {n_current} current, {n_unknown} with no recorded hash (?); kernel-touched: a ranking for re-audit, not a verdict"
    );
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(drafted: &str) -> Row {
        [
            "a--1",
            "2026-12-18",
            "f12dcad6",
            "66eea4bf",
            "0123456789abcdef",
            "0123456789abcdef",
            "audit",
            "right",
            "-",
            "-",
            "-",
            "-",
            "-",
            drafted,
        ]
        .map(String::from)
    }

    #[test]
    fn drafted_is_empty_or_fragarach_at_a_commit_with_a_tier() {
        for ok in ["-", "fragarach@f12dcad6 clean", "fragarach@f12dcad6 flagged", "fragarach@f12dcad6c0ffee refused"] {
            assert_eq!(invalid(&row(ok)), None, "{ok}");
        }
        for bad in ["fragarach@f12dcad6", "fragarach@f12 clean", "fragarach@xyzxyzx clean", "me@f12dcad6 clean"] {
            assert!(invalid(&row(bad)).is_some(), "{bad}");
        }
        assert!(invalid(&row("fragarach@f12dcad6 sure")).is_some());
    }

    #[test]
    fn files_of_13_and_14_columns_both_read() {
        let root = std::env::temp_dir().join(format!("tcg-verify-test-{}", std::process::id()));
        let dir = root.join("cards/verify");
        std::fs::create_dir_all(&dir).unwrap();
        let old = row("-")[..13].join("\t");
        let header13 = COLUMNS[..13].join("\t");
        std::fs::write(dir.join("2026-12-01-audit.tsv"), format!("# old\n{header13}\n{old}\n")).unwrap();
        let new = row("fragarach@f12dcad6 clean").join("\t");
        std::fs::write(dir.join("2026-12-18-audit.tsv"), format!("{}\n{new}\n", COLUMNS.join("\t"))).unwrap();
        let rows = read_record(&root);
        // A 14-field row under a 13-column header is refused.
        std::fs::write(dir.join("2026-12-19-audit.tsv"), format!("{header13}\n{new}\n")).unwrap();
        let mixed = read_record(&root);
        std::fs::remove_dir_all(&root).unwrap();
        let rows = rows.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].1[col("drafted")], "-");
        assert_eq!(rows[1].1[col("drafted")], "fragarach@f12dcad6 clean");
        assert!(mixed.unwrap_err().contains("14 fields, not 13"));
    }
}
