//! `tcg check | fmt | run | replay | bench`

use std::process::ExitCode;
use std::sync::Arc;
use std::time::Instant;

use tcg_engine::{Audience, CardDb, Game, GameSetup, PlayerSetup, Replay, Status, capabilities};
use tcg_ir::CardSet;

mod cr;

const USAGE: &str = "\
usage:
  tcg check  [FILE.card ...]                     compile cards and report engine support
  tcg fmt    [--check] FILE.card ...             format card sources in place
  tcg run    [--cards F ...] --deck0 SPEC --deck1 SPEC [--seed N] [--save R.json] [--log]
                                                 play a game between random agents
  tcg replay R.json [--cards F ...]              re-run a saved replay and verify checkpoints
  tcg bench  [--games N] [--cards F ...]         random games per second
  tcg set-status SET.tsv [--cards F ...]         which cards of a set are converted and playable
  tcg scryfall fetch QUERY --out CACHE.json       download a Scryfall search (e.g. \"set:m12\")
  tcg scryfall extract CACHE.json --out DIR       DIR/raw/<slug>--<oracle_id>.txt + DIR/sets/<set>.{tsv,md}
  tcg cr show|search|refs|term|annotate|status|check|rehash ...
                                                 query and annotate the Comprehensive Rules (`tcg cr` for help)

SPEC is a decklist such as \"Mountain:20,Ember Bolt:20\"; entries may be names or Oracle IDs.
FILE arguments may be directories (all .card files inside, recursively).
Without FILE/--cards, cards/mvp.card and cards/probe.card from the current directory are used.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let res = match args.first().map(String::as_str) {
        Some("check") => check(&args[1..]),
        Some("fmt") => fmt(&args[1..]),
        Some("run") => run(&args[1..]),
        Some("replay") => replay(&args[1..]),
        Some("bench") => bench(&args[1..]),
        Some("scryfall") => scryfall(&args[1..]),
        Some("set-status") => set_status(&args[1..]),
        Some("cr") => cr::main(&args[1..]),
        _ => Err(USAGE.to_string()),
    };
    match res {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

struct Opts {
    files: Vec<String>,
    flags: Vec<(String, String)>,
    switches: Vec<String>,
}

fn opts(args: &[String], valued: &[&str]) -> Opts {
    let mut o = Opts { files: Vec::new(), flags: Vec::new(), switches: Vec::new() };
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if let Some(name) = a.strip_prefix("--") {
            if valued.contains(&name) && i + 1 < args.len() {
                o.flags.push((name.to_string(), args[i + 1].clone()));
                i += 2;
                continue;
            }
            o.switches.push(name.to_string());
        } else {
            o.files.push(a.clone());
        }
        i += 1;
    }
    o
}

impl Opts {
    fn get(&self, k: &str) -> Option<&str> {
        self.flags.iter().find(|f| f.0 == k).map(|f| f.1.as_str())
    }
    fn all(&self, k: &str) -> Vec<String> {
        self.flags.iter().filter(|f| f.0 == k).map(|f| f.1.clone()).collect()
    }
    fn has(&self, k: &str) -> bool {
        self.switches.iter().any(|s| s == k)
    }
}

/// Expand directories into the `.card` files they contain (recursively, sorted). The prelude is
/// always compiled in, so `prelude.card` files are skipped.
fn expand(paths: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for p in paths {
        let path = std::path::Path::new(p);
        if path.is_dir() {
            let mut entries: Vec<String> = std::fs::read_dir(path)
                .map_err(|e| format!("{p}: {e}"))?
                .filter_map(|e| e.ok().map(|e| e.path().to_string_lossy().into_owned()))
                .collect();
            entries.sort();
            for e in expand(&entries)? {
                out.push(e);
            }
        } else if p.ends_with(".card") && !p.ends_with("prelude.card") || !path.is_dir() && paths.len() == 1 {
            out.push(p.clone());
        }
    }
    Ok(out)
}

fn load(files: &[String]) -> Result<CardSet, String> {
    let files = if files.is_empty() {
        let mut d = vec!["cards/mvp.card".to_string(), "cards/probe.card".to_string()];
        if std::path::Path::new("cards/oracle").is_dir() {
            d.push("cards/oracle".to_string());
        }
        expand(&d)?
    } else {
        expand(files)?
    };
    let mut srcs = Vec::new();
    for f in &files {
        srcs.push((f.clone(), std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?));
    }
    let refs: Vec<(&str, &str)> = srcs.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    tcg_dsl::compile_with_prelude(&refs)
        .map_err(|errs| errs.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n"))
}

fn db(files: &[String]) -> Result<Arc<CardDb>, String> {
    let set = load(files)?;
    CardDb::from_ir(set, &capabilities()).map(Arc::new).map_err(|e| format!("{e:?}"))
}

fn check(args: &[String]) -> Result<(), String> {
    let o = opts(args, &[]);
    let set = load(&o.files)?;
    let n = set.cards.len();
    let db = CardDb::from_ir(set, &capabilities().allowing_unsupported()).map_err(|e| format!("{e:?}"))?;
    let mut unsupported = 0;
    for i in 0..db.len() {
        let id = tcg_ir::CardId(i);
        if let Some(u) = db.unsupported(id) {
            unsupported += 1;
            println!("unsupported: {:<24} {} (CR {})", db.name(id), u.feature, u.rule);
        }
    }
    println!("{n} cards compiled, {} playable, {unsupported} unsupported; card db hash {}", n - unsupported, db.hash());
    Ok(())
}

fn fmt(args: &[String]) -> Result<(), String> {
    let o = opts(args, &[]);
    if o.files.is_empty() {
        return Err("tcg fmt: no files".into());
    }
    let mut dirty = false;
    for f in &o.files {
        let src = std::fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?;
        let out = tcg_dsl::format(&src).map_err(|mut e| {
            e.file = Some(f.clone());
            e.to_string()
        })?;
        if out != src {
            dirty = true;
            if o.has("check") {
                println!("would reformat {f}");
            } else {
                std::fs::write(f, out).map_err(|e| format!("{f}: {e}"))?;
                println!("formatted {f}");
            }
        }
    }
    if dirty && o.has("check") { Err("some files are not formatted".into()) } else { Ok(()) }
}

fn deck(db: &CardDb, spec: &str) -> Result<Vec<tcg_ir::CardId>, String> {
    let mut d = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let (name, n) = part.rsplit_once(':').ok_or_else(|| format!("bad deck entry {part:?}, want Name:count"))?;
        let key = name.trim();
        let id = if tcg_ir::is_oracle_id(key) { db.find_oracle(key) } else { db.find(key) }
            .ok_or_else(|| format!("unknown card {key:?} (use a name or an Oracle ID)"))?;
        let n: usize = n.trim().parse().map_err(|_| format!("bad count in {part:?}"))?;
        d.extend(std::iter::repeat_n(id, n));
    }
    Ok(d)
}

fn outcome(g: &Game) -> String {
    match g.status() {
        Status::Over(o) if o.winners.is_empty() => format!("draw after turn {}", g.turn_number()),
        Status::Over(o) => format!("player {} wins on turn {} ({:?})", o.winners[0].0, g.turn_number(), o.losers),
        Status::Pending(p) => format!("unfinished, waiting on player {} ({:?})", p.player.0, p.kind),
        Status::Faulted(f) => format!("ENGINE FAULT: {}", f.what),
    }
}

const DECK0: &str = "Mountain:7,Forest:6,Island:7,Ember Bolt:4,Bramble Bear:4,Ashen Pup:3,Hard No:3,Snuff the Spark:2,Hill Ogre:2,Brinewatch Sentry:2";
const DECK1: &str = "Plains:8,Swamp:7,Forest:5,Cliffside Roc:4,Grave Verdict:3,Soul Siphon:3,Dawn Mending:3,Bramble Bear:4,Mossback Wurm:1,Tidal Insight:2";

fn run(args: &[String]) -> Result<(), String> {
    let o = opts(args, &["cards", "deck0", "deck1", "seed", "save"]);
    let db = db(&o.all("cards"))?;
    let seed: u64 = o.get("seed").unwrap_or("0").parse().map_err(|_| "bad --seed")?;
    let d0 = deck(&db, o.get("deck0").unwrap_or(DECK0))?;
    let d1 = deck(&db, o.get("deck1").unwrap_or(DECK1))?;
    let setup = GameSetup::new(vec![PlayerSetup::new(d0), PlayerSetup::new(d1)], seed);
    let g = tcg_harness::play_random(db.clone(), setup, seed, 1_000_000, |_| {});
    if o.has("log") {
        for (c, e) in g.events(Default::default(), Audience::Omniscient) {
            println!("{:>6} {e:?}", c.0);
        }
    }
    println!("{}", outcome(&g));
    println!("state hash {}", g.state_hash());
    if let Some(path) = o.get("save") {
        let json = serde_json::to_string_pretty(&g.replay()).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| format!("{path}: {e}"))?;
        println!("replay saved to {path}");
    }
    Ok(())
}

fn replay(args: &[String]) -> Result<(), String> {
    let o = opts(args, &["cards"]);
    let path = o.files.first().ok_or("tcg replay: no file")?;
    let r: Replay = serde_json::from_str(&std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)
        .map_err(|e| format!("{path}: {e}"))?;
    let db = db(&o.all("cards"))?;
    let g = Game::from_replay(db, &r).map_err(|e| format!("replay failed: {e:?}"))?;
    println!("{} responses, {} checkpoints verified", r.responses.len(), r.checkpoints.len());
    println!("{}", outcome(&g));
    println!("state hash {}", g.state_hash());
    Ok(())
}

fn bench(args: &[String]) -> Result<(), String> {
    let o = opts(args, &["cards", "games"]);
    let db = db(&o.all("cards"))?;
    let n: u64 = o.get("games").unwrap_or("500").parse().map_err(|_| "bad --games")?;
    let (d0, d1) = (deck(&db, DECK0)?, deck(&db, DECK1)?);
    let t = Instant::now();
    let mut decisions = 0u64;
    let mut turns = 0u64;
    for seed in 0..n {
        let setup = GameSetup::new(vec![PlayerSetup::new(d0.clone()), PlayerSetup::new(d1.clone())], seed);
        let g = tcg_harness::play_random(db.clone(), setup, seed, 1_000_000, |_| decisions += 1);
        turns += g.turn_number() as u64;
    }
    let s = t.elapsed().as_secs_f64();
    println!("{n} games, {turns} turns, {decisions} decisions in {s:.3}s");
    println!("{:.0} games/s, {:.0} decisions/s (random agent included)", n as f64 / s, decisions as f64 / s);
    Ok(())
}

fn scryfall(args: &[String]) -> Result<(), String> {
    let o = opts(args.get(1..).unwrap_or(&[]), &["out"]);
    let out = o.get("out").ok_or("--out is required")?;
    match args.first().map(String::as_str) {
        Some("fetch") => {
            let q = o.files.first().ok_or("tcg scryfall fetch: no query")?;
            let cache = tcg_scryfall::fetch(q)?;
            if let Some(dir) = std::path::Path::new(out).parent() {
                std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
            }
            let json = serde_json::to_string_pretty(&cache).map_err(|e| e.to_string())?;
            std::fs::write(out, json).map_err(|e| format!("{out}: {e}"))?;
            println!("{} cards for {q:?} cached in {out}", cache.cards.len());
            Ok(())
        }
        Some("extract") => {
            // Writes OUT/raw/<slug>--<oracle_id>.txt (one per Oracle card, shared across sets)
            // and OUT/sets/<set>.tsv + OUT/sets/<set>.md (membership and triage index).
            let path = o.files.first().ok_or("tcg scryfall extract: no cache file")?;
            let text = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
            let cache: tcg_scryfall::Cache = serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))?;
            let raws = tcg_scryfall::extract(cache.parsed()?);
            let raw_dir = format!("{out}/raw");
            let sets_dir = format!("{out}/sets");
            std::fs::create_dir_all(&raw_dir).map_err(|e| format!("{raw_dir}: {e}"))?;
            std::fs::create_dir_all(&sets_dir).map_err(|e| format!("{sets_dir}: {e}"))?;
            let mut missing = 0;
            for r in &raws {
                if tcg_scryfall::oracle_id(&r.card).is_none() {
                    missing += 1;
                    continue;
                }
                let file = format!("{raw_dir}/{}.txt", tcg_scryfall::slug(&r.card));
                std::fs::write(&file, tcg_scryfall::render(r)).map_err(|e| format!("{file}: {e}"))?;
            }
            let mut sets: Vec<String> = raws.iter().map(|r| r.card.set.clone()).collect();
            sets.sort();
            sets.dedup();
            for set in sets {
                let of_set: Vec<tcg_scryfall::Raw> = raws.iter().filter(|r| r.card.set == set).cloned().collect();
                let tsv = format!("{sets_dir}/{set}.tsv");
                std::fs::write(&tsv, tcg_scryfall::set_list(&of_set)).map_err(|e| format!("{tsv}: {e}"))?;
                let md = format!("{sets_dir}/{set}.md");
                let title = format!("{} (Scryfall: {})", set.to_uppercase(), cache.query);
                std::fs::write(&md, tcg_scryfall::index(&of_set, &title)).map_err(|e| format!("{md}: {e}"))?;
            }
            let cands = raws.iter().filter(|r| r.triage == tcg_scryfall::Triage::Candidate).count();
            println!("{} cards: descriptions in {raw_dir}/, set lists in {sets_dir}/ ({cands} candidates)", raws.len());
            if missing > 0 {
                println!("warning: {missing} cards had no oracle_id and were skipped");
            }
            Ok(())
        }
        _ => Err("usage: tcg scryfall fetch QUERY --out FILE | tcg scryfall extract FILE --out DIR".into()),
    }
}

fn set_status(args: &[String]) -> Result<(), String> {
    let o = opts(args, &["cards"]);
    let path = o.files.first().ok_or("tcg set-status: no set list (cards/sets/<set>.tsv)")?;
    let tsv = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
    let set = load(&o.all("cards"))?;
    let db = CardDb::from_ir(set, &capabilities().allowing_unsupported()).map_err(|e| format!("{e:?}"))?;
    let (mut total, mut playable, mut gated) = (0, 0, 0);
    let mut missing = Vec::new();
    for line in tsv.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let mut f = line.split('\t');
        let (num, oracle, name) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
        total += 1;
        match db.find_oracle(oracle) {
            Some(id) if db.unsupported(id).is_none() => playable += 1,
            Some(_) => gated += 1,
            None => missing.push(format!("{num:>4} {name}")),
        }
    }
    if o.has("missing") {
        for m in &missing {
            println!("{m}");
        }
    }
    println!("{path}: {total} cards, {playable} playable, {gated} written but gated, {} not written", missing.len());
    Ok(())
}
