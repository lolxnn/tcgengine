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
        match xmage::run(&db, form, xmage::Dialect::Scenario) {
            xmage::Outcome::Pass => None,
            other => Some(format!("{file} {}: {other:?}", xmage::test_name(form))),
        }
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{} of {} scenarios:\n{}", bad.len(), forms.len(), bad.join("\n"));
}

/// The forms of master plan step 8a fail when what they state is wrong (their passing cases are in
/// `cards/scenarios/runner-forms.sx`): each scenario here fails with exactly one reason, containing
/// the words given.
/// CR: 101.4, 104.2a, 104.4a, 122.1f, 401.4, 508.1c, 726.2, 903.6, 903.10a, 701.40g
#[test]
fn runner_forms_fail_when_wrong() {
    let cases: [(&str, &str); 13] = [
        // The wrong decider: A chose the opponent, not B.
        (
            r#"(test "Slithermuse: wrong decider"
              (player A (hand "Lightning Bolt") (battlefield "Slithermuse" "Mountain"))
              (player B (hand "Forest" "Forest" "Forest"))
              (player C (hand "Forest"))
              (action 1 precombat-main A cast "Lightning Bolt" ("Slithermuse"))
              (choice A (player B))
              (action 1 precombat-main A wait)
              (assert asked B player)
              (stop 1 end))"#,
            "B asked player: 0 times",
        ),
        // The wrong order (101.4: A, then B, then C).
        (
            r#"(test "Innocent Blood: wrong order"
              (player A (hand "Innocent Blood") (battlefield "Swamp" "Grizzly Bears" "Memnite"))
              (player B (battlefield "Memnite" "Ornithopter"))
              (player C (battlefield "Ornithopter" "Grizzly Bears"))
              (action 1 precombat-main A cast "Innocent Blood" ())
              (choice A "Memnite")
              (choice B "Memnite")
              (choice C "Ornithopter")
              (action 1 precombat-main A wait)
              (assert asked-order sacrifice B A C)
              (stop 1 end))"#,
            "asked sacrifice in order: ABC, expected BAC",
        ),
        // The wrong count of a question.
        (
            r#"(test "Innocent Blood: wrong count"
              (player A (hand "Innocent Blood") (battlefield "Swamp" "Grizzly Bears" "Memnite"))
              (player B (battlefield "Memnite" "Ornithopter"))
              (action 1 precombat-main A cast "Innocent Blood" ())
              (action 1 precombat-main A wait)
              (assert asked B sacrifice 2)
              (stop 1 end))"#,
            "B asked sacrifice: 1 times, expected 2",
        ),
        // The wrong counters on a player.
        (
            r#"(test "Glistener Elf: wrong counters"
              (player A (battlefield "Glistener Elf"))
              (player B)
              (player C)
              (action 1 declare-attackers A attack "Glistener Elf" C)
              (assert player-counters B poison 1)
              (stop 1 end))"#,
            "poison counters on B: 0, expected 1",
        ),
        // The wrong library position (401.4: the last put back is on top).
        (
            r#"(test "Brainstorm: wrong position"
              (player A (hand "Brainstorm" "Island") (battlefield "Island") (library "Forest" "Swamp" "Plains"))
              (player B)
              (action 1 precombat-main A cast "Brainstorm" ())
              (choice A "Plains" "Forest")
              (action 1 precombat-main A wait)
              (assert library-at A 1 "Plains")
              (stop 1 end))"#,
            "library of A at 1",
        ),
        // The wrong count of a card in a library.
        (
            r#"(test "Brainstorm: wrong count"
              (player A (hand "Brainstorm" "Island") (battlefield "Island") (library "Forest" "Swamp" "Plains"))
              (player B)
              (action 1 precombat-main A cast "Brainstorm" ())
              (choice A "Plains" "Forest")
              (action 1 precombat-main A wait)
              (assert library A "Swamp" 1)
              (stop 1 end))"#,
            "library of A: 0 Swamp, expected 1",
        ),
        // The wrong winner (104.2a).
        (
            r#"(test "decking: wrong winner"
              (player A)
              (player B (no-library))
              (assert won B)
              (stop 3 upkeep))"#,
            "B won",
        ),
        // Not a draw: one player won.
        (
            r#"(test "decking: not a draw"
              (player A)
              (player B (no-library))
              (assert draw)
              (stop 3 upkeep))"#,
            "a draw",
        ),
        // An attack offered that mustn't be (508.1c): B controls an Island.
        (
            r#"(test "Sea Serpent: attack offered"
              (player A (battlefield "Sea Serpent" "Island"))
              (player B (battlefield "Island"))
              (player C)
              (action 1 declare-attackers A cant-attack "Sea Serpent" B)
              (stop 1 end))"#,
            "Sea Serpent could attack Player",
        ),
        // The runner's second forms (`runner-2-forms.sx`): the wrong monarch (726.2).
        (
            r#"(test "Queen Marchesa: wrong monarch"
              (player A (hand "Queen Marchesa") (battlefield "Mountain" "Plains" "Swamp" "Swamp"))
              (player B)
              (action 1 precombat-main A cast "Queen Marchesa" ())
              (action 1 precombat-main A wait)
              (assert monarch B)
              (stop 1 end))"#,
            "the monarch: A, expected B",
        ),
        // The commander isn't in the command zone once cast (903.6).
        (
            r#"(test "Melira: wrong zone"
              (player A (commander "Melira, Sylvok Outcast") (battlefield "Forest" "Forest"))
              (player B)
              (action 1 precombat-main A cast "Melira, Sylvok Outcast" ())
              (action 1 precombat-main A wait)
              (assert command A "Melira, Sylvok Outcast" 1)
              (stop 1 end))"#,
            "command zone of A",
        ),
        // The wrong commander damage (903.10a): a commander that didn't attack dealt none.
        (
            r#"(test "Melira: wrong commander damage"
              (player A (commander "Melira, Sylvok Outcast") (battlefield "Forest" "Forest"))
              (player B)
              (action 1 precombat-main A cast "Melira, Sylvok Outcast" ())
              (assert commander-damage B "Melira, Sylvok Outcast" 2)
              (stop 1 end))"#,
            "combat damage from commander Melira, Sylvok Outcast to B: 0, expected 2",
        ),
        // 701.40g: a manifested instant can't be turned face up.
        (
            r#"(test "Formless Nurturing: an instant can't be turned face up"
              (player A (hand "Formless Nurturing") (battlefield "Forest" "Forest" "Forest" "Forest" "Forest" "Forest")
                (library "Shock"))
              (player B)
              (action 1 precombat-main A cast "Formless Nurturing" ())
              (action 1 precombat-main A wait)
              (action 1 precombat-main A turn-face-up "Shock")
              (stop 1 end))"#,
            "couldn't turn Shock face up",
        ),
    ];
    let db = tcg_harness::db();
    for (src, want) in cases {
        let form = tcg_lang::read(src).expect("the scenario reads").remove(0);
        let name = xmage::test_name(&form);
        match xmage::run(&db, &form, xmage::Dialect::Scenario) {
            xmage::Outcome::Fail(why) => assert!(
                why.len() == 1 && why[0].contains(want),
                "{name}: expected one failure with {want:?}, got {why:?}"
            ),
            other => panic!("{name}: expected a failure with {want:?}, got {other:?}"),
        }
    }
}
