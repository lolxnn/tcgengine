//! The formatter keeps every file's meaning (toolchain step 5, `docs/archive/ROADMAP-to-2026-12-01.md`): over every card,
//! scenario and the prelude, the formatted text reads back to the same forms (so the same compiled
//! IR), with the same comments in the same order owned by the same forms, and formatting it again
//! changes nothing. The IR hashes can't see comments, so the comments are checked here.

use std::path::PathBuf;
use tcg_lang::{Owner, Sx, attach, format, read_with_comments};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files() -> Vec<PathBuf> {
    let mut out = vec![root().join("cards/prelude.card")];
    for (dir, ext) in [("cards/oracle", "card"), ("cards/scenarios", "sx")] {
        out.extend(
            std::fs::read_dir(root().join(dir))
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().is_some_and(|x| x == ext)),
        );
    }
    out.sort();
    out
}

/// The path (indices from the file's top) of the form at `span`.
fn path_of(forms: &[Sx], span: tcg_lang::Span) -> Option<Vec<usize>> {
    for (i, x) in forms.iter().enumerate() {
        if x.span() == span {
            return Some(vec![i]);
        }
        if let Some(l) = x.list()
            && x.span().start < span.start
            && span.end <= x.span().end
            && let Some(mut p) = path_of(l, span)
        {
            p.insert(0, i);
            return Some(p);
        }
    }
    None
}

/// Whether a blank line comes right before byte `at` (only whitespace back to the previous token).
fn blank_before(src: &str, at: u32) -> bool {
    let before = &src[..at as usize];
    let gap = &before[before.trim_end().len()..];
    gap.matches('\n').count() > 1
}

/// The forms as text (spans aside), each with whether a blank line precedes it at the top; each
/// comment with where it belongs and whether a blank line precedes it (the prelude's doc groups are
/// the comment blocks separated by blank lines).
type Meaning = (Vec<(String, bool)>, Vec<(String, String, bool)>);

fn meaning(src: &str) -> Meaning {
    let (forms, comments) = read_with_comments(src).unwrap();
    let owners = attach(src, &forms, &comments);
    let cs = comments
        .iter()
        .zip(owners)
        .map(|(c, o)| {
            let place = match o {
                Owner::Leads(s) => format!("leads {:?}", path_of(&forms, s)),
                Owner::Trails(s) => format!("trails {:?}", path_of(&forms, s)),
                Owner::End => "end".to_string(),
            };
            (c.text.clone(), place, blank_before(src, c.span.start))
        })
        .collect();
    (forms.iter().map(|f| (f.to_string(), blank_before(src, f.span().start))).collect(), cs)
}

#[test]
fn formatting_keeps_every_files_meaning_and_is_stable() {
    let mut n = 0;
    for f in files() {
        let src = std::fs::read_to_string(&f).unwrap();
        let out = format(&src).unwrap_or_else(|e| panic!("{}: {e:?}", f.display()));
        let (a, b) = (meaning(&src), meaning(&out));
        assert_eq!(a.0, b.0, "{}: forms changed", f.display());
        assert_eq!(a.1, b.1, "{}: comments moved", f.display());
        assert_eq!(format(&out).unwrap(), out, "{}: formatting twice changes it", f.display());
        n += 1;
    }
    assert!(n > 9000);
}

#[test]
fn the_layout() {
    let src = "(card \"X\" (cost {G}) ; c\n(types creature) (pt 1 1)\n  ; When it enters, draw a card.\n  (triggered (enters x (is this)) (draw you 1)))";
    let want = "(card \"X\"\n  (cost {G})\n  ; c\n  (types creature)\n  (pt 1 1)\n  ; When it enters, draw a card.\n  (triggered (enters x (is this)) (draw you 1)))\n";
    assert_eq!(format(src).unwrap(), want);
    // A body of two statements is one per line; a target keeps its option on its line.
    let src = "(card \"Y\" (types sorcery) (spell (target t (permanents (and creature (controlled-by (opponents)))) :up-to 1) (destroy t)))";
    let out = format(src).unwrap();
    assert!(
        out.contains("\n  (spell\n    (target t (permanents (and creature (controlled-by (opponents)))) :up-to 1)\n    (destroy t)))"),
        "{out}"
    );
    // A trigger keeps its pattern on its head line, its body below; options after the first list go
    // below it, together.
    let src = "(card \"Z\" (types creature) (triggered (enters x (is this)) (target t any-target) (damage this 2 t)))";
    let out = format(src).unwrap();
    assert!(
        out.contains("\n  (triggered (enters x (is this))\n    (target t any-target)\n    (damage this 2 t)))"),
        "{out}"
    );
}
