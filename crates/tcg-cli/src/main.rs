//! `tcg pool | run | bench`

use std::process::ExitCode;
use std::time::Instant;

use tcg_base::Pcg64;
use tcg_harness::{db, play_out, random_setup};
use tcg_kernel::{Audience, CardId, Event, Game, Limits, Outcome, Zone};

mod fragarach;
mod verify;

const USAGE: &str = "\
usage:
  tcg pool                         the card pool, with capability status
  tcg check FILE...                compile card files; report errors or the capability status
  tcg fmt [--check] PATH...        rewrite card, prelude and scenario files in the canonical layout
                                   (a directory: its .card and .sx files; --check: change nothing,
                                   list the files that would change)
  tcg ir [--normal] FILE...        the compiled IR of card files (names of bindings and prelude
                                   definitions gone: two files with the same IR mean the same);
                                   --normal: its normal form (order-free lists sorted, bindings
                                   renumbered by first use: compare these)
  tcg set NAME                     a set's status: writes cards/sets/NAME.md
  tcg bundle                       write web/src/lib/assets/pool.bundle (the simulator's card pool)
  tcg replay FILE                  replay a simulator replay file; print the final state (JSON)
  tcg run [--seed N] [--stream S] [--log] [--checked]
                                   play one random game; --log prints the omniscient event log;
                                   --checked checks the runtime invariants after every action;
                                   --stream: the agent's random stream (property tests: 3)
  tcg bench [--games N] [--pool F] random games per second and decisions per second (--pool:
                                   decks from the card names in F only)
  tcg xmage [--only S] [--show]    run XMage's card tests translated by scripts/xmage-import.py
                                   (target/xmage/tests.sx): pass, fail, missing card, unsupported;
                                   writes target/xmage/report.tsv (--only: names containing S;
                                   --show: print each failure's reasons; --file F: the tests of F, a
                                   file of cards/scenarios, instead, without a report)
  tcg stuck --seed N [--tail K]    replay a random game that doesn't end (tcg fired reports its
                                   seed) up to the decision cap; print its last K decisions
  tcg fired [--games N]            firing coverage: random games over the pool; for each card's
                                   triggered ability, the games its card was in the ability's zone
                                   and the times it triggered (target/coverage/fired.tsv), and the
                                   abilities present often that never triggered
  tcg verify …                     the per-card verification record (cards/verify/): `tcg verify`
                                   alone for its commands
  tcg fragarach setup|build|measure
                                   the Oracle-text compiler in fragarach/: `tcg fragarach` alone
                                   for its commands";

/// Printed fields of a card's front face that differ from its raw file: starting loyalty,
/// power and toughness (when printed as numbers), mana cost.
fn raw_mismatches(d: &tcg_ir::CardDef, raw: &str) -> Vec<String> {
    // The front face only: a back face's lines (a planeswalker back's loyalty) aren't the card's
    // (Grist, Voracious Larva).
    let front = raw.split("\nface 2:").next().unwrap_or(raw);
    let field = |key: &str| front.lines().map(str::trim).find_map(|l| l.strip_prefix(key)).map(str::trim);
    let mut out = Vec::new();
    let loyalty = field("loyalty:").and_then(|v| v.parse::<i32>().ok());
    if loyalty != d.loyalty && (loyalty.is_some() || d.loyalty.is_some()) {
        out.push(format!("starting loyalty {:?}, printed {:?}", d.loyalty, loyalty));
    }
    // 722.2b-c: a station card's printed P/T box is part of a station symbol's static ability
    // (its base P/T at N+ counters); the card has none of its own.
    let station = d.abilities.iter().any(|a| matches!(a, tcg_ir::Ability::Keyword(k, _) if k == "station"));
    if let Some((p, t)) = field("power/toughness:").filter(|_| !station).and_then(|v| v.split_once('/')) {
        if let Some(n) = printed_value(p)
            && d.power != Some(n)
        {
            out.push(format!("power {:?}, printed {p}", d.power));
        }
        if let Some(n) = printed_value(t)
            && d.toughness != Some(n)
        {
            out.push(format!("toughness {:?}, printed {t}", d.toughness));
        }
    }
    // A split card's own mana cost is its halves' combined (709.4); the raw file lists each face's.
    if d.halves.is_empty()
        && let Some(cost) = field("mana_cost:")
        && !cost.is_empty()
        && let Some(printed) = tcg_ir::ManaCost::parse(cost)
        && d.mana_cost.as_ref() != Some(&printed)
    {
        out.push(format!("mana cost {:?}, printed {cost}", d.mana_cost));
    }
    out
}

/// A printed power or toughness as the card's field must hold it: a number, or a star form
/// (`*`, `1+*`, `*+1`) with the star as 0. 208.2a: the star is the characteristic-defining
/// ability's number; the card itself prints 0 for it, so a creature that loses that ability
/// (613.1f) is 0 plus the printed rest (`*/1+*` without abilities is 0/1), never "no
/// toughness". Other symbols (`?`, `∞`) aren't checked.
fn printed_value(v: &str) -> Option<i32> {
    let v = v.trim();
    if !v.contains('*') {
        return v.parse().ok();
    }
    match v {
        "*" => Some(0),
        _ => {
            let rest = v.strip_prefix("*+").or_else(|| v.strip_suffix("+*"))?;
            rest.parse().ok()
        }
    }
}

fn flag(args: &[String], name: &str) -> Option<u64> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("verify") => return verify::main(&args[1..]),
        Some("fragarach") => return fragarach::main(&args[1..]),
        // The canonical layout (tcg-lang `format`): meaning and comments kept, checked by its tests.
        Some("fmt") => {
            let check = args.iter().any(|a| a == "--check");
            let mut changed = 0;
            let mut failed = false;
            // A directory stands for its `.card` and `.sx` files, at any depth.
            fn walk(p: &std::path::Path, out: &mut Vec<String>) {
                if p.is_dir() {
                    let mut entries: Vec<_> =
                        std::fs::read_dir(p).into_iter().flatten().filter_map(|e| e.ok().map(|e| e.path())).collect();
                    entries.sort();
                    entries.iter().for_each(|e| walk(e, out));
                } else if p.extension().is_some_and(|x| x == "card" || x == "sx") {
                    out.push(p.to_string_lossy().to_string());
                }
            }
            let mut files = Vec::new();
            for a in args[1..].iter().filter(|a| *a != "--check") {
                let p = std::path::Path::new(a);
                if p.is_dir() { walk(p, &mut files) } else { files.push(a.clone()) }
            }
            for file in &files {
                let src = match std::fs::read_to_string(file) {
                    Ok(s) => s,
                    Err(e) => {
                        println!("{file}: {e}");
                        failed = true;
                        continue;
                    }
                };
                match tcg_lang::format(&src) {
                    Ok(out) if out != src => {
                        changed += 1;
                        if check {
                            println!("{file}: not in the canonical layout (tcg fmt FILE)");
                        } else if let Err(e) = std::fs::write(file, out) {
                            println!("{file}: {e}");
                            failed = true;
                        }
                    }
                    Ok(_) => {}
                    Err(e) => {
                        println!("{file}: {e:?}");
                        failed = true;
                    }
                }
            }
            if check {
                if changed > 0 {
                    println!("{changed} files not in the canonical layout");
                    return ExitCode::FAILURE;
                }
            } else if changed > 0 {
                println!("{changed} files formatted");
            }
            if failed {
                return ExitCode::FAILURE;
            }
        }
        Some("ir") => {
            let root = tcg_harness::repo_root();
            let prelude_src = std::fs::read_to_string(root.join("cards/prelude.card")).expect("prelude");
            let prelude = tcg_lang::load_prelude(&prelude_src).expect("prelude compiles");
            // The normal form (master plan step 3): order-free lists sorted, bindings renumbered.
            let normal = args.iter().any(|a| a == "--normal");
            for file in args[1..].iter().filter(|a| *a != "--normal") {
                let src = std::fs::read_to_string(file).unwrap_or_default();
                match tcg_lang::compile_source(&src, &prelude) {
                    Ok(defs) => {
                        for d in defs {
                            if normal {
                                println!("{:?}", tcg_ir::normal::card(&d));
                            } else {
                                println!("{d:?}");
                            }
                        }
                    }
                    Err(e) => println!("{file}: error: {e:?}"),
                }
            }
        }
        Some("check") => {
            // Each file on its own, against the prelude: compile errors, the oracle id against
            // the raw file of the same stem, and the capability gate (arch: engine.db.gate).
            let root = tcg_harness::repo_root();
            let prelude_src = std::fs::read_to_string(root.join("cards/prelude.card")).expect("prelude");
            let prelude = tcg_lang::load_prelude(&prelude_src).expect("prelude compiles");
            let keywords = tcg_harness::keywords(&root);
            let mut failed = false;
            for file in &args[1..] {
                let path = std::path::Path::new(file);
                let src = match std::fs::read_to_string(path) {
                    Ok(s) => s,
                    Err(e) => {
                        println!("{file}: {e}");
                        failed = true;
                        continue;
                    }
                };
                let defs = match tcg_lang::compile_source(&src, &prelude) {
                    Ok(d) => d,
                    Err(errs) => {
                        for e in errs {
                            println!("{file}: error: {e:?}");
                        }
                        failed = true;
                        continue;
                    }
                };
                let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                let raw = std::fs::read_to_string(root.join("cards/raw").join(format!("{stem}.txt"))).ok();
                for d in &defs {
                    if let (Some(raw), Some(id)) = (&raw, &d.oracle_id)
                        && !raw.contains(id.as_str())
                    {
                        println!("{file}: {}: oracle-id doesn't match cards/raw/{stem}.txt", d.name);
                        failed = true;
                    }
                    // The printed fields of the front face against the raw file: a card that
                    // compiles can still say the wrong thing (Tezzeret, Agent of Bolas had no
                    // starting loyalty).
                    if let Some(raw) = &raw {
                        for problem in raw_mismatches(d, raw) {
                            println!("{file}: {}: {problem} (cards/raw/{stem}.txt)", d.name);
                            failed = true;
                        }
                    }
                }
                let n = defs.len();
                let names: Vec<String> = defs.iter().map(|d| d.name.clone()).collect();
                match tcg_kernel::CardDb::with_keywords(defs, keywords.clone()) {
                    Ok(db) => {
                        for (i, fallback) in names.iter().enumerate().take(n) {
                            let status = match db.support(CardId(i as u32)) {
                                Some(Ok(())) => "playable".to_string(),
                                Some(Err(why)) => {
                                    failed = true;
                                    format!("gated: {why}")
                                }
                                None => "?".into(),
                            };
                            let name = db.get(CardId(i as u32)).map_or(fallback.clone(), |d| d.name.clone());
                            println!("{file}: {name}: {status}");
                        }
                    }
                    Err(e) => {
                        println!("{file}: {e:?}");
                        failed = true;
                    }
                }
            }
            if failed {
                return ExitCode::FAILURE;
            }
        }
        Some("pool") => {
            let db = db();
            for i in 0..db.len() {
                let c = db.get(CardId(i)).expect("card");
                let status = match db.support(CardId(i)) {
                    Some(Ok(())) => "playable".to_string(),
                    Some(Err(why)) => format!("gated: {why}"),
                    None => "?".into(),
                };
                println!("{:<20} {:<40} {status}", c.name, c.oracle_id.as_deref().unwrap_or("-"));
            }
        }
        Some("set") => {
            let Some(name) = args.get(1) else {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            };
            let root = tcg_harness::repo_root();
            let cards = tcg_harness::set_status(&root, name);
            let playable = cards.iter().filter(|c| c.status.is_ok()).count();
            let mut md = format!(
                "# {} status\n\nGenerated by `tcg set {name}`. {playable} of {} cards playable; the others are \
                 rejected with the vocabulary gap they need (`cards/sets/{name}-gaps.tsv`, arch: cards.gaps).\n\
                 Card data from Scryfall (https://scryfall.com).\n\n| # | Card | Status |\n|---|---|---|\n",
                name.to_uppercase(),
                cards.len()
            );
            for c in &cards {
                let status = match &c.status {
                    Ok(()) => "playable".to_string(),
                    Err(why) => why.clone(),
                };
                md.push_str(&format!("| {} | {} | {status} |\n", c.number, c.name));
            }
            let out = root.join(format!("cards/sets/{name}.md"));
            std::fs::write(&out, md).expect("write status");
            println!("{playable} of {} playable; wrote {}", cards.len(), out.display());
        }
        Some("bundle") => {
            let root = tcg_harness::repo_root();
            // Imported by the page with `?url` (web/src/lib/engine.ts), so it gets a hashed name.
            let out = root.join("web/src/lib/assets/pool.bundle");
            std::fs::create_dir_all(root.join("web/src/lib/assets")).expect("web/src/lib/assets");
            std::fs::write(&out, tcg_play::bundle(&root)).expect("write bundle");
            println!("wrote {}", out.display());
        }
        Some("replay") => {
            let Some(file) = args.get(1) else {
                eprintln!("{USAGE}");
                return ExitCode::FAILURE;
            };
            let root = tcg_harness::repo_root();
            let pool = tcg_play::Pool::from_bundle(&tcg_play::bundle(&root)).expect("pool");
            let mut s = tcg_play::Session::new(pool);
            let text = std::fs::read_to_string(file).expect("replay file");
            if let Err(e) = s.load_replay(&text) {
                eprintln!("replay failed: {e}");
                return ExitCode::FAILURE;
            }
            println!("{}", s.state("all").expect("state"));
        }
        // Firing coverage (the step between invariants and behavior): an ability whose card was
        // often where it functions but that never triggered is a suspect ("enters triggers of
        // tokens: zero hits" would have shown the token defect). Zero can also mean the random
        // player never set it up: a list to inspect, not a verdict.
        Some("fired") => {
            use std::collections::{BTreeMap, BTreeSet};
            let games = flag(&args, "--games").unwrap_or(200);
            let db = db();
            let mut present: BTreeMap<(u32, String), u64> = BTreeMap::new();
            let mut fired: BTreeMap<(u32, u16), u64> = BTreeMap::new();
            let mut keyword_fired: BTreeMap<String, u64> = BTreeMap::new();
            let mut hung = Vec::new();
            std::panic::set_hook(Box::new(|_| {}));
            for seed in 1..=games {
                let mut g = Game::new(db.clone(), random_setup(&db, seed, Limits::default())).expect("setup");
                // A game that doesn't end (the harness's decision cap) is reported, not fatal.
                let played = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    play_out(&mut g, &mut Pcg64::new(u128::from(seed), 1));
                }));
                if played.is_err() {
                    hung.push(seed);
                    continue;
                }
                let mut seen: BTreeSet<(u32, String)> = BTreeSet::new();
                for e in g.log() {
                    match &e.env.event {
                        Event::Move { card: Some(c), to, .. } => {
                            seen.insert((c.0, format!("{to:?}")));
                        }
                        Event::CreateTokens { card, .. } => {
                            seen.insert((card.0, format!("{:?}", Zone::Battlefield)));
                        }
                        Event::AbilityTriggered { card, ability, origin, .. } => match origin {
                            Some(tcg_kernel::TriggerOrigin::Keyword(k)) => {
                                *keyword_fired.entry(k.clone()).or_default() += 1
                            }
                            _ => *fired.entry((card.0, *ability)).or_default() += 1,
                        },
                        _ => {}
                    }
                }
                for k in seen {
                    *present.entry(k).or_default() += 1;
                }
            }
            let zone_of = |z: Option<tcg_ir::ZoneName>| match z {
                None | Some(tcg_ir::ZoneName::Battlefield) => Zone::Battlefield,
                Some(tcg_ir::ZoneName::Graveyard) => Zone::Graveyard,
                Some(tcg_ir::ZoneName::Exile) => Zone::Exile,
                Some(tcg_ir::ZoneName::Stack) => Zone::Stack,
                Some(tcg_ir::ZoneName::Hand) => Zone::Hand,
                Some(tcg_ir::ZoneName::Command) => Zone::Command,
                Some(tcg_ir::ZoneName::Library) => Zone::Library,
            };
            let mut rows = Vec::new();
            for i in 0..db.len() {
                let Some(c) = db.get(CardId(i)) else { continue };
                for (ai, a) in c.abilities.iter().enumerate() {
                    if let tcg_ir::Ability::Triggered { pattern, opts, .. } = a.unhidden() {
                        let zone = zone_of(opts.zone);
                        let p = present.get(&(i, format!("{zone:?}"))).copied().unwrap_or(0);
                        let f = fired.get(&(i, ai as u16)).copied().unwrap_or(0);
                        rows.push((p, f, c.name.clone(), ai, format!("{:?}", pattern.kind), format!("{zone:?}")));
                    }
                }
            }
            let root = tcg_harness::repo_root();
            std::fs::create_dir_all(root.join("target/coverage")).expect("target/coverage");
            let mut tsv = String::from("# card\tability\tpattern\tzone\tgames present\ttimes triggered\n");
            for (p, f, name, ai, kind, zone) in &rows {
                tsv.push_str(&format!("{name}\t{ai}\t{kind}\t{zone}\t{p}\t{f}\n"));
            }
            for (k, n) in &keyword_fired {
                tsv.push_str(&format!("keyword {k}\t-\t-\t-\t-\t{n}\n"));
            }
            std::fs::write(root.join("target/coverage/fired.tsv"), tsv).expect("write");
            let total = rows.len();
            let exposed = rows.iter().filter(|r| r.0 >= 5).count();
            let mut never: Vec<_> = rows.iter().filter(|r| r.0 >= 5 && r.1 == 0).collect();
            never.sort_by_key(|a| std::cmp::Reverse(a.0));
            println!(
                "{games} games: {total} triggered abilities; {exposed} present in 5+ games; {} of those never triggered",
                never.len()
            );
            for (p, _, name, ai, kind, zone) in never.iter().take(60) {
                println!("  {p:>4} games  {name} #{ai}  {kind} ({zone})");
            }
            if !hung.is_empty() {
                println!("games that hit the decision cap (seeds): {hung:?}");
            }
            println!("wrote target/coverage/fired.tsv");
        }
        Some("xmage") => {
            let root = tcg_harness::repo_root();
            // Scenarios of ours in the same format (cards/scenarios): no report, the ratchet's.
            let file = args.iter().position(|a| a == "--file").and_then(|i| args.get(i + 1)).cloned();
            let path = file.as_ref().map_or_else(|| root.join("target/xmage/tests.sx"), std::path::PathBuf::from);
            let src = std::fs::read_to_string(&path).expect("the test file (run scripts/xmage-import.py first)");
            let db = tcg_harness::db_skipping();
            let src = tcg_harness::xmage::spelled(&db, src);
            let forms = tcg_lang::read(&src).expect("the test file reads");
            let only = args.iter().position(|a| a == "--only").and_then(|i| args.get(i + 1)).cloned();
            let show = args.iter().any(|a| a == "--show");
            let (mut pass, mut fail, mut missing, mut unsupported, mut error, mut ambiguous) = (0, 0, 0, 0, 0, 0);
            // Tests whose expectation contradicts our reading of the rules, with the reason
            // (scripts/xmage-disputed.txt: "TEST<TAB>REASON"): a failure there is "disputed".
            let disputed: Vec<(String, String)> =
                std::fs::read_to_string(tcg_harness::repo_root().join("scripts/xmage-disputed.txt"))
                    .unwrap_or_default()
                    .lines()
                    .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
                    .filter_map(|l| l.split_once('\t').map(|(a, b)| (a.to_string(), b.to_string())))
                    .collect();
            let mut disputes = 0;
            let mut missing_cards: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
            let mut tsv = String::from("# test\tstatus\tdetail\n");
            // A panic's message and place, kept for the report (it was "panic" alone).
            static LAST_PANIC: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
            std::panic::set_hook(Box::new(|info| {
                if let Ok(mut l) = LAST_PANIC.lock() {
                    *l = info.to_string().replace('\n', " ");
                }
            }));
            // `--file`: one of our scenario files, in the scenario dialect (step 8a).
            let dialect =
                if file.is_some() { tcg_harness::xmage::Dialect::Scenario } else { tcg_harness::xmage::Dialect::Xmage };
            // Answers scripted but never asked for: reported, not failing (step 8a).
            let (mut unused_answers, mut unused_tests) = (0, 0);
            for f in &forms {
                let name = tcg_harness::xmage::test_name(f);
                if only.as_ref().is_some_and(|o| !name.contains(o.as_str())) {
                    continue;
                }
                let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    tcg_harness::xmage::run_full(&db, f, dialect)
                }))
                .unwrap_or_else(|_| {
                    let why = LAST_PANIC.lock().map(|l| l.clone()).unwrap_or_default();
                    tcg_harness::xmage::Run {
                        outcome: tcg_harness::xmage::Outcome::Error(format!("panic: {why}")),
                        log: Vec::new(),
                        unused: Vec::new(),
                    }
                });
                if !run.unused.is_empty() {
                    unused_answers += run.unused.len();
                    unused_tests += 1;
                    if show {
                        println!("UNUSED {name}: {}", run.unused.join("; "));
                    }
                }
                let out = run.outcome;
                let (status, detail) = match &out {
                    tcg_harness::xmage::Outcome::Pass => {
                        pass += 1;
                        ("pass", String::new())
                    }
                    tcg_harness::xmage::Outcome::Fail(why) if disputed.iter().any(|(t, _)| *t == *name) => {
                        disputes += 1;
                        if show {
                            let reason = &disputed.iter().find(|(t, _)| *t == *name).expect("listed").1;
                            println!("DISPUTED {name}: {reason}");
                        }
                        ("disputed", why.join("; "))
                    }
                    tcg_harness::xmage::Outcome::Fail(why) => {
                        fail += 1;
                        if show {
                            println!("FAIL {name}");
                            for w in why {
                                println!("     {w}");
                            }
                        }
                        ("fail", why.join("; "))
                    }
                    // The detail lists every missing card ("; "-separated; names contain ", ").
                    // The most-wanted list counts the tests a card alone blocks.
                    tcg_harness::xmage::Outcome::MissingCard(cs) => {
                        missing += 1;
                        if let [c] = cs.as_slice() {
                            *missing_cards.entry(c.clone()).or_default() += 1;
                        }
                        ("missing", cs.join("; "))
                    }
                    tcg_harness::xmage::Outcome::Unsupported(w) => {
                        unsupported += 1;
                        ("unsupported", w.clone())
                    }
                    tcg_harness::xmage::Outcome::Ambiguous(why) => {
                        ambiguous += 1;
                        if show {
                            println!("AMBIGUOUS {name}");
                            for w in why {
                                println!("     {w}");
                            }
                        }
                        ("ambiguous", why.join("; "))
                    }
                    tcg_harness::xmage::Outcome::Error(w) => {
                        error += 1;
                        if show {
                            println!("ERROR {name}: {w}");
                        }
                        ("error", w.clone())
                    }
                };
                tsv.push_str(&format!("{name}\t{status}\t{detail}\n"));
                // The decision log of a test that failed (priority and mana decisions left out).
                if show && matches!(status, "fail" | "ambiguous" | "error") {
                    for a in run.log.iter().filter(|a| !matches!(a.label.as_str(), "priority" | "mana" | "pay")) {
                        let who = "ABCDEFGH".chars().nth(a.decider.0 as usize).unwrap_or('?');
                        println!("     asked: turn {} {:?} {who} {} -> {}", a.turn, a.step, a.label, a.answer);
                    }
                }
            }
            if file.is_none() {
                std::fs::write(root.join("target/xmage/report.tsv"), tsv).expect("write report");
            }
            let ran = pass + fail + error + ambiguous + disputes;
            println!(
                "ran {ran}: {pass} pass, {fail} fail, {ambiguous} ambiguous (a guessed target), {disputes} disputed (scripts/xmage-disputed.txt), {error} error; not run: {missing} missing a card, {unsupported} unsupported"
            );
            println!("unused answers (scripted, never asked for): {unused_answers} in {unused_tests} tests");
            let mut top: Vec<_> = missing_cards.into_iter().collect();
            top.sort_by_key(|x| std::cmp::Reverse(x.1));
            println!("most-wanted missing cards (tests each alone blocks): {:?}", &top[..top.len().min(12)]);
            if file.is_none() {
                println!("wrote target/xmage/report.tsv");
            }
        }
        Some("stuck") => {
            let seed = flag(&args, "--seed").unwrap_or(1);
            let tail = flag(&args, "--tail").unwrap_or(30) as usize;
            let db = db();
            let mut g = Game::new(db.clone(), random_setup(&db, seed, Limits::default())).expect("setup");
            let mut rng = Pcg64::new(u128::from(seed), 1);
            let mut buf = Vec::new();
            let mut last: std::collections::VecDeque<String> = std::collections::VecDeque::new();
            let mut n = 0u64;
            while let Some(r) = tcg_harness::random_response(&g, &mut rng, &mut buf) {
                let p = g.pending().cloned();
                let names = |r: &tcg_kernel::Response| format!("{r:?}");
                let line = match &p {
                    Some(p) => format!(
                        "turn {} {:?} P{} {:?} -> {}",
                        g.turn_number(),
                        g.step(),
                        p.decider.0,
                        p.kind,
                        names(&r)
                    ),
                    None => String::new(),
                };
                last.push_back(line);
                if last.len() > tail {
                    last.pop_front();
                }
                g.respond(p.map(|p| p.id).expect("pending"), r).expect("legal");
                n += 1;
                if n >= tcg_harness::MAX_DECISIONS {
                    break;
                }
            }
            println!("seed {seed}: {n} decisions, turn {}", g.turn_number());
            for l in last {
                println!("  {}", l.chars().take(300).collect::<String>());
            }
            let v = g.view(Audience::Omniscient);
            println!("stack {} items; battlefield {} objects", v.stack.len(), v.battlefield.len());
            for o in v.stack.iter().chain(v.battlefield.iter()).take(40) {
                println!("  {:?} {}", o.id, o.card.and_then(|c| db.get(c)).map_or("?".into(), |d| d.name.clone()));
            }
        }
        Some("run") => {
            let seed = flag(&args, "--seed").unwrap_or(1);
            // --stream S: the random agent's stream (the property tests use 3, replays 5).
            let stream = flag(&args, "--stream").unwrap_or(1);
            let db = db();
            let mut g = Game::new(db.clone(), random_setup(&db, seed, Limits::default())).expect("setup");
            // --checked: the runtime invariants after every action (a violation panics, naming it).
            if args.iter().any(|a| a == "--checked") {
                g.set_checked(true);
            }
            let decisions = play_out(&mut g, &mut Pcg64::new(u128::from(seed), u128::from(stream)));
            if args.iter().any(|a| a == "--log") {
                for e in g.events(Audience::Omniscient) {
                    println!("{e:?}");
                }
            }
            let outcome = match g.outcome() {
                Some(Outcome::Win(p)) => format!("player {} wins", p.0),
                Some(Outcome::Draw) => "draw".into(),
                Some(Outcome::LimitDraw { limit, turn }) => format!("draw: limit {limit:?} at turn {turn}"),
                None => "unfinished".into(),
            };
            let losses: Vec<String> = g
                .events(Audience::Omniscient)
                .into_iter()
                .filter_map(|e| match e {
                    Event::LoseGame { player, reason } => Some(format!("player {} lost ({reason:?})", player.0)),
                    _ => None,
                })
                .collect();
            println!(
                "seed {seed}: {outcome} after {} turns, {decisions} decisions; {}",
                g.turn_number(),
                losses.join(", ")
            );
            println!("state hash {}", g.state_hash());
        }
        Some("bench") => {
            let games = flag(&args, "--games").unwrap_or(200);
            let db = db();
            // --pool FILE: decks from these card names only (one per line, # comments).
            let pool = match args.iter().position(|a| a == "--pool").and_then(|i| args.get(i + 1)) {
                Some(f) => {
                    let text = std::fs::read_to_string(f).unwrap_or_else(|e| panic!("{f}: {e}"));
                    let names: Vec<&str> =
                        text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
                    match tcg_harness::pool_of(&db, &names) {
                        Ok(p) => Some(p),
                        Err(e) => {
                            eprintln!("{f}: {e}");
                            return ExitCode::FAILURE;
                        }
                    }
                }
                None => None,
            };
            // The games run side by side, one per thread (each game is single-threaded, as the
            // engine is). --jobs defaults to a quarter of the hardware threads: with fewer cores busy
            // the boost clock holds and the per-core rate stays steady (2026-11-21, Ryzen 5800X, 80
            // games: 4 threads read 98% of one thread with a 1.5% spread over five runs; 8 threads
            // 85% with 7%). The rate is per core: decisions over the summed time of the games.
            let jobs = flag(&args, "--jobs")
                .map(|j| j as usize)
                .unwrap_or_else(|| (std::thread::available_parallelism().map_or(4, |n| n.get()) / 4).max(1));
            let start = Instant::now();
            let runs = tcg_harness::par_seeds_on(jobs, 0..games, |seed| {
                let setup = match &pool {
                    Some(p) => tcg_harness::random_setup_among(&db, p, seed, Limits::default(), 2, Default::default()),
                    None => random_setup(&db, seed, Limits::default()),
                };
                let t = Instant::now();
                let mut g = Game::new(db.clone(), setup).expect("setup");
                let d = play_out(&mut g, &mut Pcg64::new(u128::from(seed), 1));
                (d, u64::from(g.turn_number()), t.elapsed().as_secs_f64())
            });
            let wall = start.elapsed().as_secs_f64();
            let decisions: u64 = runs.iter().map(|r| r.0).sum();
            let turns: u64 = runs.iter().map(|r| r.1).sum();
            let secs: f64 = runs.iter().map(|r| r.2).sum();
            println!(
                "{games} games on {jobs} threads in {wall:.2}s: {:.0} decisions/s per core, {:.0} in all, {:.1} turns/game, {:.0} decisions/game",
                decisions as f64 / secs,
                decisions as f64 / wall,
                turns as f64 / games as f64,
                decisions as f64 / games as f64
            );
            // Kernel counters per decision (TCG_TRACE builds count them): where time goes.
            let per = |n: u64| n as f64 / decisions.max(1) as f64;
            let stats: Vec<String> =
                tcg_kernel::stats::snapshot().iter().map(|(k, n)| format!("{k} {:.1}", per(*n))).collect();
            if tcg_kernel::stats::snapshot().iter().any(|(_, n)| *n > 0) {
                eprintln!("per decision: {}", stats.join(", "));
            }
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
