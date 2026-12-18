//! `tcg fragarach setup | build | measure`: the one entry to the Oracle-text compiler in `fragarach/`
//! (arch: fragarach.entry). It runs fragarach's own scripts from the repository root; the toolchain they need
//! lives in `.toolchain/` (arch: fragarach.toolchain), installed by `setup`.

use std::process::{Command, ExitCode};

const USAGE: &str = "\
usage:
  tcg fragarach setup      install the pinned toolchain into .toolchain/ (GHC, cabal, GF, uv and the venv;
                           about 6 GB, downloads checked by sha256; SKIP_HLS=1 leaves out the editor server).
                           Safe to run again: what is there is kept
  tcg fragarach build      build the grammar (target/fragarach/build/gf/Oracle.pgf) and the Haskell passes
  tcg fragarach measure    every stage on the training side (work and dev, never the held-out cards), results
                           in target/fragarach/results/ (11 to 21 minutes); needs the bulk files of
                           scripts/corpus.py, run once";

/// Runs `fragarach/SCRIPT` from the repository root; its exit status is ours.
fn run(script: &str) -> bool {
    let root = tcg_harness::repo_root();
    let path = root.join("fragarach").join(script);
    match Command::new("bash").arg(&path).current_dir(&root).status() {
        Ok(s) => s.success(),
        Err(e) => {
            eprintln!("{}: {e}", path.display());
            false
        }
    }
}

pub fn main(args: &[String]) -> ExitCode {
    let ok = match args {
        [s] if s == "setup" => run("bootstrap.sh"),
        [s] if s == "build" => run("bin/build-grammar") && run("bin/build-passes"),
        [s] if s == "measure" => run("run.sh"),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
