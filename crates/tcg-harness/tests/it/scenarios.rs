//! The scenarios of `cards/scenarios/*.sx`: small scripted games in the format of the translated XMage
//! tests (`xmage.rs`), written from the Oracle text, the rulings and the rules without reading the
//! card's code. Every one must pass: an ambiguous one needs its targets scripted.

use tcg_harness::{par_seeds, repo_root, xmage};

#[test]
fn card_scenarios_pass() {
    let dir = repo_root().join("cards/scenarios");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("cards/scenarios")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "sx"))
        .collect();
    files.sort();
    let db = tcg_harness::db();
    let mut forms = Vec::new();
    for f in &files {
        let src = std::fs::read_to_string(f).expect("a scenario file");
        let name = f.file_name().unwrap().to_string_lossy().to_string();
        let read = tcg_lang::read(&src).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        forms.extend(read.into_iter().map(|x| (name.clone(), x)));
    }
    assert!(!forms.is_empty(), "no scenario found");
    let bad: Vec<String> = par_seeds(0..forms.len() as u64, |i| {
        let (file, form) = &forms[i as usize];
        match xmage::run(&db, form) {
            xmage::Outcome::Pass => None,
            other => Some(format!("{file} {}: {other:?}", xmage::test_name(form))),
        }
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{} of {} scenarios:\n{}", bad.len(), forms.len(), bad.join("\n"));
}
