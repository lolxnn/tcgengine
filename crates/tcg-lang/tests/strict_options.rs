//! Strict options (toolchain step 1, `docs/archive/ROADMAP-to-2026-12-01.md`): a form given an option it doesn't know must
//! not compile. A card whose misspelled option was silently ignored compiles and says something
//! else than its Oracle text (P1).
//!
//! The probe: for real uses of every form in the corpus, insert an unknown option `:zz-probe` at each
//! place in the form, and compile the card again. If it still compiles to the same IR, the form
//! ignored the option; if it compiles to another IR, the option was read as something else (a name, a
//! value). Either is a defect.

use std::collections::BTreeMap;
use tcg_lang::{Prelude, Sx, compile_card, load_prelude, read};

const PROBE: &str = ":zz-probe";

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The list at `path` (indices from the root form) with `PROBE` inserted at `at`.
fn with_probe(form: &Sx, path: &[usize], at: usize) -> Sx {
    match form {
        Sx::List(items, s) => {
            let mut items = items.clone();
            match path.split_first() {
                None => items.insert(at, Sx::Atom(PROBE.into(), Default::default())),
                Some((&i, rest)) => items[i] = with_probe(&items[i], rest, at),
            }
            Sx::List(items, *s)
        }
        other => other.clone(),
    }
}

/// Every list form under `x`, with its path and head.
fn forms<'a>(x: &'a Sx, path: &mut Vec<usize>, out: &mut Vec<(Vec<usize>, &'a str, usize)>) {
    if let Sx::List(items, _) = x {
        if let Some(h) = x.head() {
            out.push((path.clone(), h, items.len()));
        }
        for (i, it) in items.iter().enumerate() {
            path.push(i);
            forms(it, path, out);
            path.pop();
        }
    }
}

/// What the probe found for each form head: (uses tried, silently ignored, read as something else),
/// with one example of each defect.
type Found = BTreeMap<String, (u32, u32, u32, Option<String>)>;

fn probe(per_head: u32) -> Found {
    let prelude: Prelude = load_prelude(&std::fs::read_to_string(root().join("cards/prelude.card")).unwrap()).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(root().join("cards/oracle"))
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "card"))
        .collect();
    files.sort();
    let mut found: Found = BTreeMap::new();
    for f in files {
        let src = std::fs::read_to_string(&f).unwrap();
        let Ok(top) = read(&src) else { continue };
        for card in &top {
            let Ok(base) = compile_card(card, &prelude) else { continue };
            let base = format!("{base:?}");
            let mut all = Vec::new();
            forms(card, &mut Vec::new(), &mut all);
            for (path, head, len) in all {
                let e = found.entry(head.to_string()).or_default();
                if e.0 >= per_head {
                    continue;
                }
                e.0 += 1;
                let name = f.file_name().unwrap().to_string_lossy().to_string();
                for at in 1..=len {
                    let probed = with_probe(card, &path, at);
                    if let Ok(c) = compile_card(&probed, &prelude) {
                        let e = found.get_mut(head).unwrap();
                        if format!("{c:?}") == base {
                            e.1 += 1;
                        } else {
                            e.2 += 1;
                        }
                        e.3.get_or_insert_with(|| format!("{name}: ({head} …) with {PROBE} at {at}"));
                        break;
                    }
                }
            }
        }
    }
    found
}

/// Every form of the corpus, tried in up to three real uses, rejects an unknown option wherever it
/// is put (2026-11-30: 203 of 424 forms accepted one before forms were checked against their shapes).
#[test]
fn every_form_rejects_an_unknown_option() {
    let found = probe(3);
    let mut bad = Vec::new();
    for (head, (tried, silent, other, example)) in &found {
        if silent + other > 0 {
            bad.push(format!(
                "{head}\ttried {tried}\tignored {silent}\tread as other {other}\t{}",
                example.as_deref().unwrap_or("")
            ));
        }
    }
    assert!(found.len() > 400, "the probe found {} forms", found.len());
    assert!(bad.is_empty(), "{} of {} forms accept an unknown option:\n{}", bad.len(), found.len(), bad.join("\n"));
}

/// An unknown option says what the form takes, with the nearest option; an argument too many says
/// how many the form takes.
#[test]
fn errors_name_the_shape() {
    let prelude = load_prelude(&std::fs::read_to_string(root().join("cards/prelude.card")).unwrap()).unwrap();
    let msg = |src: &str| match compile_card(&read(src).unwrap()[0], &prelude) {
        Ok(_) => String::new(),
        Err(e) => e.message,
    };
    let card = |body: &str| format!("(card \"T\" (types instant) (spell {body}))");
    let m = msg(&card("(destroy (permanents creature) :no-regenrate)"));
    assert!(m.contains("did you mean :no-regenerate?"), "{m}");
    let m = msg(&card("(draw you 1 2)"));
    assert!(m.contains("draw takes 2 arguments, found 3"), "{m}");
    let m = msg(&card("(effect (:next-time :this-trun) (prevent (dealt-damage :source (s any))))"));
    assert!(m.contains("did you mean :this-turn?"), "{m}");
}
