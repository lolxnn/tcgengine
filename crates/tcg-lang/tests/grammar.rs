//! The tree-sitter grammar (`tools/tree-sitter-card`) reads every file as `tcg-lang`'s reader does
//! (toolchain step 3, `docs/archive/ROADMAP-to-2026-12-01.md`): the same lists, strings and comments at the same byte
//! ranges, and no syntax error, over every card, scenario and the prelude. The grammar is what ast-grep
//! (`sgconfig.yml`) and editors parse `.card` and `.sx` files with, so a difference would make a
//! structural search miss or invent a form.
//!
//! Needs `ast-grep` and a C compiler (`cc`); the parser library is compiled here when it is missing or
//! older than the generated parser.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use tcg_lang::{Sx, read_with_comments};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// Compile `tools/tree-sitter-card/src/parser.c` into `target/tree-sitter-card/card.so` if needed.
fn library() {
    let r = root();
    let src = r.join("tools/tree-sitter-card/src/parser.c");
    let lib = r.join("target/tree-sitter-card/card.so");
    let stale = match (std::fs::metadata(&src), std::fs::metadata(&lib)) {
        (Ok(s), Ok(l)) => l.modified().unwrap() < s.modified().unwrap(),
        _ => true,
    };
    if stale {
        std::fs::create_dir_all(lib.parent().unwrap()).unwrap();
        let out = Command::new("cc")
            .args(["-shared", "-fPIC", "-O2", "-I"])
            .arg(r.join("tools/tree-sitter-card/src"))
            .arg(&src)
            .arg("-o")
            .arg(&lib)
            .output()
            .expect("a C compiler (cc) to build the card grammar");
        assert!(out.status.success(), "cc failed: {}", String::from_utf8_lossy(&out.stderr));
    }
}

/// (file, start, end) of every node of `kind` that ast-grep finds under the corpus.
fn nodes(kind: &str) -> BTreeMap<String, BTreeSet<(u32, u32)>> {
    let r = root();
    let out = Command::new("ast-grep")
        .current_dir(&r)
        .args(["run", "--custom-languages", "allow", "--lang", "card", "-k", kind, "--json=stream"])
        .args(["cards/oracle", "cards/scenarios", "cards/prelude.card"])
        .output()
        .expect("ast-grep (the code-search skill's tool) on PATH");
    let text = String::from_utf8(out.stdout).unwrap();
    let mut found: BTreeMap<String, BTreeSet<(u32, u32)>> = BTreeMap::new();
    for line in text.lines() {
        let num = |key: &str, from: usize| -> (u32, usize) {
            let at = line[from..].find(key).map(|i| from + i + key.len()).unwrap();
            let end = at + line[at..].find(|c: char| !c.is_ascii_digit()).unwrap();
            (line[at..end].parse().unwrap(), end)
        };
        let b = line.find("\"byteOffset\":").unwrap();
        let (start, at) = num("\"start\":", b);
        let (end, _) = num("\"end\":", at);
        let f = line.find("\"file\":\"").unwrap() + 8;
        let file = line[f..f + line[f..].find('"').unwrap()].to_string();
        found.entry(file).or_default().insert((start, end));
    }
    found
}

#[test]
fn the_grammar_reads_every_file_as_the_reader_does() {
    library();
    let (lists, strings, comments) = (nodes("list"), nodes("string"), nodes("comment"));
    assert!(nodes("ERROR").is_empty(), "syntax errors in the grammar's reading: {:?}", nodes("ERROR"));
    let mut files: Vec<String> = vec!["cards/prelude.card".into()];
    for (dir, ext) in [("cards/oracle", "card"), ("cards/scenarios", "sx")] {
        for e in std::fs::read_dir(root().join(dir)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == ext) {
                files.push(format!("{dir}/{}", p.file_name().unwrap().to_string_lossy()));
            }
        }
    }
    let (mut n_lists, mut n_strings) = (0, 0);
    for f in &files {
        let src = std::fs::read_to_string(root().join(f)).unwrap();
        let (forms, cs) = read_with_comments(&src).unwrap();
        let (mut l, mut s) = (BTreeSet::new(), BTreeSet::new());
        fn walk(x: &Sx, l: &mut BTreeSet<(u32, u32)>, s: &mut BTreeSet<(u32, u32)>) {
            let sp = x.span();
            match x {
                Sx::List(items, _) => {
                    l.insert((sp.start, sp.end));
                    items.iter().for_each(|i| walk(i, l, s));
                }
                Sx::Str(..) => {
                    s.insert((sp.start, sp.end));
                }
                Sx::Atom(..) => {}
            }
        }
        forms.iter().for_each(|x| walk(x, &mut l, &mut s));
        let c: BTreeSet<(u32, u32)> = cs.iter().map(|c| (c.span.start, c.span.end)).collect();
        let empty = BTreeSet::new();
        assert_eq!(lists.get(f).unwrap_or(&empty), &l, "{f}: lists differ");
        assert_eq!(strings.get(f).unwrap_or(&empty), &s, "{f}: strings differ");
        assert_eq!(comments.get(f).unwrap_or(&empty), &c, "{f}: comments differ");
        n_lists += l.len();
        n_strings += s.len();
    }
    assert!(files.len() > 9000 && n_lists > 140_000 && n_strings > 9000, "{} files, {n_lists} lists", files.len());
}
