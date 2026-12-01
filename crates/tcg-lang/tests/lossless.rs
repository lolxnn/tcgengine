//! The reader loses nothing (toolchain step 1, `docs/archive/ROADMAP-to-2026-12-01.md`): over every card file, the prelude
//! and every scenario file, the forms' spans and the comments' spans cover every byte that isn't
//! whitespace, and every comment inside a form belongs to a form (the Oracle sentence leads the code
//! that says it), so tools that print, index or serve the files can keep the comments where they are.

use tcg_lang::{Owner, Sx, attach, read_with_comments};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files() -> Vec<std::path::PathBuf> {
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

#[test]
fn every_byte_is_a_form_a_comment_or_whitespace() {
    let mut checked = 0;
    let mut comments_inside = 0;
    for f in files() {
        let src = std::fs::read_to_string(&f).unwrap();
        let (forms, comments) = read_with_comments(&src).unwrap_or_else(|e| panic!("{}: {e:?}", f.display()));
        let mut covered = vec![false; src.len()];
        let mut mark = |s: tcg_lang::Span| covered[s.start as usize..s.end as usize].iter_mut().for_each(|c| *c = true);
        forms.iter().map(Sx::span).for_each(&mut mark);
        comments.iter().map(|c| c.span).for_each(&mut mark);
        let lost: Vec<usize> =
            src.bytes().enumerate().filter(|&(i, b)| !covered[i] && !b.is_ascii_whitespace()).map(|(i, _)| i).collect();
        assert!(
            lost.is_empty(),
            "{}: bytes outside any form or comment at {:?}",
            f.display(),
            &lost[..lost.len().min(5)]
        );
        // A comment inside a top-level form belongs to a form of it.
        for (c, o) in comments.iter().zip(attach(&src, &forms, &comments)) {
            let inside = forms.iter().any(|x| x.span().start < c.span.start && c.span.end < x.span().end);
            if inside {
                comments_inside += 1;
                assert!(o != Owner::End, "{}: the comment {:?} belongs to nothing", f.display(), c.text);
            }
        }
        checked += 1;
    }
    assert!(checked > 9000, "{checked} files");
    assert!(comments_inside > 9000, "{comments_inside} comments inside forms");
}
