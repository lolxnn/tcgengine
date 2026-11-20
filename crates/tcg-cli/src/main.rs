//! `tcg pool | run | bench`

use std::process::ExitCode;
use std::time::Instant;

use tcg_base::Pcg64;
use tcg_harness::{db, play_out, random_setup};
use tcg_kernel::{Audience, CardId, Event, Game, Limits, Outcome};

const USAGE: &str = "\
usage:
  tcg pool                         the card pool, with capability status
  tcg check FILE...                compile card files; report errors or the capability status
  tcg ir FILE...                   the compiled IR of card files (names of bindings and prelude
                                   definitions gone: two files with the same IR mean the same)
  tcg set NAME                     a set's status: writes cards/sets/NAME.md
  tcg bundle                       write web/public/pool.bundle (the card pool for the simulator)
  tcg replay FILE                  replay a simulator replay file; print the final state (JSON)
  tcg run [--seed N] [--log]       play one random game; --log prints the omniscient event log
  tcg bench [--games N] [--pool F] random games per second and decisions per second (--pool:
                                   decks from the card names in F only)";

/// Printed fields of a card's front face that differ from its raw file: starting loyalty,
/// power and toughness (when printed as numbers), mana cost.
fn raw_mismatches(d: &tcg_ir::CardDef, raw: &str) -> Vec<String> {
    let field = |key: &str| raw.lines().map(str::trim).find_map(|l| l.strip_prefix(key)).map(str::trim);
    let mut out = Vec::new();
    let loyalty = field("loyalty:").and_then(|v| v.parse::<i32>().ok());
    if loyalty != d.loyalty && (loyalty.is_some() || d.loyalty.is_some()) {
        out.push(format!("starting loyalty {:?}, printed {:?}", d.loyalty, loyalty));
    }
    if let Some((p, t)) = field("power/toughness:").and_then(|v| v.split_once('/')) {
        if let Ok(p) = p.parse::<i32>()
            && d.power != Some(p)
        {
            out.push(format!("power {:?}, printed {p}", d.power));
        }
        if let Ok(t) = t.parse::<i32>()
            && d.toughness != Some(t)
        {
            out.push(format!("toughness {:?}, printed {t}", d.toughness));
        }
    }
    if let Some(cost) = field("mana_cost:")
        && !cost.is_empty()
        && let Some(printed) = tcg_ir::ManaCost::parse(cost)
        && d.mana_cost.as_ref() != Some(&printed)
    {
        out.push(format!("mana cost {:?}, printed {cost}", d.mana_cost));
    }
    out
}

fn flag(args: &[String], name: &str) -> Option<u64> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("ir") => {
            let root = tcg_harness::repo_root();
            let prelude_src = std::fs::read_to_string(root.join("cards/prelude.card")).expect("prelude");
            let prelude = tcg_lang::load_prelude(&prelude_src).expect("prelude compiles");
            for file in &args[1..] {
                let src = std::fs::read_to_string(file).unwrap_or_default();
                match tcg_lang::compile_source(&src, &prelude) {
                    Ok(defs) => {
                        for d in defs {
                            println!("{d:?}");
                        }
                    }
                    Err(e) => println!("{file}: error: {e:?}"),
                }
            }
        }
        Some("check") => {
            // Each file on its own, against the prelude: compile errors, the oracle id against
            // the raw file of the same stem, and the capability gate (v0.5 B.12).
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
                 rejected with the vocabulary gap they need (`cards/sets/{name}-gaps.tsv`, v0.5 §7).\n\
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
            let out = root.join("web/public/pool.bundle");
            std::fs::create_dir_all(root.join("web/public")).expect("web/public");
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
        Some("run") => {
            let seed = flag(&args, "--seed").unwrap_or(1);
            let db = db();
            let mut g = Game::new(db.clone(), random_setup(&db, seed, Limits::default())).expect("setup");
            let decisions = play_out(&mut g, &mut Pcg64::new(u128::from(seed), 1));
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
            let start = Instant::now();
            let (mut decisions, mut turns) = (0u64, 0u64);
            for seed in 0..games {
                let setup = match &pool {
                    Some(p) => tcg_harness::random_setup_among(&db, p, seed, Limits::default(), 2, Default::default()),
                    None => random_setup(&db, seed, Limits::default()),
                };
                let mut g = Game::new(db.clone(), setup).expect("setup");
                decisions += play_out(&mut g, &mut Pcg64::new(u128::from(seed), 1));
                turns += u64::from(g.turn_number());
            }
            let secs = start.elapsed().as_secs_f64();
            println!(
                "{games} games in {secs:.2}s: {:.0} games/s, {:.0} decisions/s, {:.1} turns/game, {:.0} decisions/game",
                games as f64 / secs,
                decisions as f64 / secs,
                turns as f64 / games as f64,
                decisions as f64 / games as f64
            );
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
