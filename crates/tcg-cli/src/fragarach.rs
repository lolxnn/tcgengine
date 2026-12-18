//! `tcg fragarach setup | build | measure | draft`: the one entry to the Oracle-text compiler in `fragarach/`
//! (arch: fragarach.entry). It runs fragarach's own scripts from the repository root; the toolchain they need
//! lives in `.toolchain/` (arch: fragarach.toolchain), installed by `setup`.

use std::process::{Command, ExitCode};

const USAGE: &str = "\
usage:
  tcg fragarach setup      install the pinned toolchain into .toolchain/ (GHC, cabal, GF, uv and the venv;
                           about 6 GB, downloads checked by sha256; SKIP_HLS=1 leaves out the editor server).
                           Safe to run again: what is there is kept
  tcg fragarach build      build the grammar (target/fragarach/build/gf/Oracle.pgf) and the Haskell passes
  tcg fragarach measure    every stage on every card, results in target/fragarach/results/ and the build the
                           drafts read in target/fragarach/build/ (11 to 21 minutes); needs the bulk files of
                           scripts/corpus.py, run once
  tcg fragarach draft OID...
                           a draft of each card for review (arch: fragarach.tiers), from the last measure:
                           target/fragarach/drafts/<slug>--<oid>.card with its tier, the Oracle text and the
                           English said back above each form; drafts/index.tsv with every card's tier, reasons
                           and gap rows (fragarach/gap-map.tsv)";

/// Runs `fragarach/SCRIPT` with ARGS from the repository root; its exit status is ours.
fn run(script: &str, args: &[String]) -> bool {
    let root = tcg_harness::repo_root();
    let path = root.join("fragarach").join(script);
    match Command::new("bash").arg(&path).args(args).current_dir(&root).status() {
        Ok(s) => s.success(),
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            false
        }
    }
}

pub fn main(args: &[String]) -> ExitCode {
    let ok = match args {
        [s] if s == "setup" => run("bootstrap.sh", &[]),
        [s] if s == "build" => run("bin/build-grammar", &[]) && run("bin/build-passes", &[]),
        [s] if s == "measure" => run("run.sh", &[]),
        [s, oids @ ..] if s == "draft" && !oids.is_empty() => run("bin/draft", oids),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
