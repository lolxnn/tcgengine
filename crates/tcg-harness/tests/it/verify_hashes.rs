//! The hashes of the verification record (master plan step 4, `tcg_ir::stable`): layout and comments
//! change neither a card's hash nor the corpus version; `tcg fmt` changes neither.

use tcg_harness::repo_root;
use tcg_ir::stable::card_hash;

/// The same text laid out otherwise: every line indented further, blank lines between, extra spaces
/// after each opening parenthesis (lines with a string are left as they are), a comment added.
fn mangled(src: &str) -> String {
    let mut out = String::from("; a comment that isn't in the original\n");
    for line in src.lines() {
        if line.contains('"') || line.trim_start().starts_with(';') {
            out.push_str(line);
        } else {
            out.push_str("   ");
            out.push_str(&line.replace('(', "(  "));
        }
        out.push_str("\n\n");
    }
    out
}

fn files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let mut entries: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            files(&p, out);
        } else if p.extension().is_some_and(|x| x == "card") {
            out.push(p);
        }
    }
}

#[test]
fn card_hashes_ignore_layout() {
    let root = repo_root();
    let prelude_src = std::fs::read_to_string(root.join("cards/prelude.card")).unwrap();
    let prelude = tcg_lang::load_prelude(&prelude_src).unwrap();
    let keywords = prelude.keywords().unwrap();
    // Every 25th card of the pool, and every blind file on record (written by other hands).
    let mut sample = Vec::new();
    files(&root.join("cards/oracle"), &mut sample);
    let mut sample: Vec<_> = sample.into_iter().step_by(25).collect();
    files(&root.join("cards/census"), &mut sample);
    let mut checked = 0;
    for f in &sample {
        let src = std::fs::read_to_string(f).unwrap();
        let Ok(defs) = tcg_lang::compile_source(&src, &prelude) else { continue };
        let h = card_hash(&defs, &keywords);
        let m = mangled(&src);
        let again = tcg_lang::compile_source(&m, &prelude).unwrap_or_else(|e| panic!("{}: {e:?}", f.display()));
        assert_eq!(card_hash(&again, &keywords), h, "{}: mangled", f.display());
        let formatted = tcg_lang::format(&m).unwrap_or_else(|e| panic!("{}: {e:?}", f.display()));
        let again = tcg_lang::compile_source(&formatted, &prelude).unwrap();
        assert_eq!(card_hash(&again, &keywords), h, "{}: formatted", f.display());
        checked += 1;
    }
    assert!(checked > 1500, "only {checked} files checked");
}

#[test]
fn corpus_version_ignores_layout() {
    let src = std::fs::read_to_string(repo_root().join("cards/prelude.card")).unwrap();
    let v = tcg_lang::load_prelude(&src).unwrap().version().unwrap();
    let m = mangled(&src);
    assert_eq!(tcg_lang::load_prelude(&m).unwrap().version().unwrap(), v, "mangled");
    let formatted = tcg_lang::format(&m).unwrap();
    assert_eq!(tcg_lang::load_prelude(&formatted).unwrap().version().unwrap(), v, "formatted");
    // A change of meaning does change it: a definition's body.
    let changed = src.replacen("(defverb ", "(defverb unused-probe-verb (x) (draw x 1))\n(defverb ", 1);
    assert_ne!(tcg_lang::load_prelude(&changed).unwrap().version().unwrap(), v);
}
