use tcg_dsl::*;
use tcg_ir::Canon;

const MVP: &str = include_str!("../../../cards/mvp.card");
const PROBE: &str = include_str!("../../../cards/probe.card");
const GATED: &str = include_str!("../../../cards/gated.card");

#[test]
fn mvp_source_compiles_to_the_same_ir_as_the_rust_pool() {
    let basics: Vec<(String, String)> = tcg_harness::BASIC_ORACLE_IDS
        .iter()
        .map(|(n, id)| {
            let f = format!("../../cards/oracle/{}--{id}.card", n.to_lowercase());
            let src = std::fs::read_to_string(&f).unwrap_or_else(|e| panic!("{f}: {e}"));
            (f, src)
        })
        .collect();
    let mut srcs = vec![("mvp.card", MVP)];
    srcs.extend(basics.iter().map(|(a, b)| (a.as_str(), b.as_str())));
    let set = compile_with_prelude(&srcs).unwrap_or_else(|e| panic!("{}", e[0]));
    let mut rust = tcg_ir::CardSet::new(tcg_harness::mvp_cards());
    tcg_ir::analysis::finalize(&mut rust);
    for (a, b) in set.cards.iter().zip(&rust.cards) {
        assert_eq!(a, b, "{}", a.name);
    }
    assert_eq!(set.hash128(), rust.hash128());
    tcg_engine::CardDb::from_ir(set, &tcg_engine::capabilities()).expect("MVP pool passes the capability gate");
}

#[test]
fn probe_source_matches_the_rust_probe_cards() {
    let set = compile_with_prelude(&[("probe.card", PROBE)]).unwrap_or_else(|e| panic!("{}", e[0]));
    assert_eq!(set.cards, tcg_harness::probe_cards());
    tcg_engine::CardDb::from_ir(set, &tcg_engine::capabilities()).expect("probe cards pass the gate");
}

#[test]
fn gated_cards_compile_but_the_engine_rejects_them() {
    let set = compile_with_prelude(&[("gated.card", GATED)]).unwrap_or_else(|e| panic!("{}", e[0]));
    let expect = [("Banner of the Grove", "611, 613"), ("Gale Strider", "702.21")];
    assert_eq!(set.cards.len(), expect.len());
    for (card, (name, rule)) in set.cards.iter().zip(expect) {
        assert_eq!(card.name, name);
        let one = tcg_ir::CardSet::new(vec![card.clone()]);
        match tcg_engine::CardDb::from_ir(one, &tcg_engine::capabilities()) {
            Err(tcg_engine::DbError::Unsupported { rule: r, .. }) => assert_eq!(r, rule, "{name}"),
            other => panic!("{name}: {other:?}"),
        }
    }
    // A {T}: Add ability is recognised as a mana ability (605.1a), and sacrifice costs parse.
    let src = "(card \"K\" (cost {1}{R}) (types creature) (subtypes goblin) (pt 1 1) (activated {T} (add {R}))
               (activated (cost {1} sacrifice-this) (gain-life 4)))";
    let k = compile_with_prelude(&[("k", src)]).unwrap();
    let ab = &k.cards[0].faces[0].abilities;
    assert!(matches!(
        ab[0],
        tcg_ir::AbilityDef::Activated { mana: true, cost: tcg_ir::Cost { tap: true, mana: None, .. }, .. }
    ));
    assert!(matches!(
        ab[1],
        tcg_ir::AbilityDef::Activated { mana: false, cost: tcg_ir::Cost { sacrifice_self: true, .. }, .. }
    ));
}

#[test]
fn card_files_are_formatted_and_formatting_preserves_meaning() {
    for (name, src) in [("mvp", MVP), ("probe", PROBE), ("gated", GATED), ("prelude", PRELUDE)] {
        let once = format(src).unwrap();
        assert_eq!(once, src, "cards/{name}.card is not in canonical format (run `tcg fmt`)");
        assert_eq!(format(&once).unwrap(), once);
    }
    let ugly = "; c\n(card \"X\"(cost {R})\n (types instant)(spell (target t any)(deal 3 t)))";
    let pretty = format(ugly).unwrap();
    assert_eq!(pretty, "; c\n(card \"X\" (cost {R}) (types instant) (spell (target t any) (deal 3 t)))\n");
    assert_eq!(compile_with_prelude(&[("a", ugly)]).unwrap(), compile_with_prelude(&[("b", &pretty)]).unwrap());
}

fn err(src: &str) -> String {
    match compile_with_prelude(&[("t.card", src)]) {
        Ok(_) => panic!("expected an error for {src}"),
        Err(e) => e[0].to_string(),
    }
}

#[test]
fn type_errors_have_spans_and_reasons() {
    let e =
        err("(card \"A\"\n  (cost {U})\n  (types instant)\n  (spell (target t creature-permanent)\n    (counter t)))");
    assert!(e.starts_with("t.card:5:14: in \"A\": `counter` needs a target limited to spells"), "{e}");
    assert!(
        err("(card \"B\" (cost {R}) (types instant) (spell (target t spell) (deal 2 t)))")
            .contains("can't be dealt damage")
    );
    assert!(err("(card \"C\" (cost {R}) (types instant) (spell (deal 2 t)))").contains("not a declared target"));
    assert!(
        err("(card \"D\" (cost {B}) (types sorcery) (spell (target t spell) (destroy t)))")
            .contains("limited to permanents")
    );
    assert!(err("(card \"E\" (cost {1}) (types creature))").contains("needs (pt P T)"));
    assert!(
        err("(card \"F\" (cost {1}) (types instant) (spell (target t frobs) (counter t)))")
            .contains("unknown selector `frobs`")
    );
    assert!(
        err("(card \"G\" (cost {B}) (types sorcery) (spell (target t creature-permanent) (lose-life 1 t)))")
            .contains("not a player target")
    );
    assert!(err("(card \"H\" (cost {X}{R}) (types sorcery))").contains("X costs"));
    assert!(err("(card \"I\" (types creature) (pt 1 1) (shimmer))").contains("unknown card property `shimmer`"));
    assert!(err("(card \"J\" (types land))\n(card \"J\" (types land))").contains("duplicate card name"));
    assert!(err("(card \"K\" (types land) (bogus").contains("unclosed"));
    assert!(err("(card \"L\" (cost {R}) (types instant) (spell (deal 3)))").contains("expected (deal AMOUNT TARGET)"));
}

#[test]
fn prelude_cycles_are_rejected() {
    let r = compile(&[(
        "p",
        "(selector a b)\n(selector b a)\n(card \"Z\" (cost {U}) (types instant) (spell (target t a) (counter t)))",
    )]);
    assert!(r.unwrap_err()[0].msg.contains("in terms of itself"));
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let src = format!("(selector a {}player{})", "(not ".repeat(100_000), ")".repeat(100_000));
    assert!(parse(&src).unwrap_err().msg.contains("too deeply"));
}

/// §12: the compiler never panics. Mutates real sources character- and token-wise.
#[test]
fn fuzz_never_panics() {
    let corpus = [MVP, PROBE, GATED, PRELUDE];
    let pieces = [
        "(",
        ")",
        "{T}",
        "{X}",
        "\"",
        ";",
        "target",
        "t",
        "deal",
        "-5",
        "99999999999999999999",
        "card",
        "selector",
        "pt",
        "spell",
        "(ward {2})",
        "static",
        "gets",
        "you",
        "(and)",
        "(not",
        "triggered",
    ];
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut rnd = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as usize
    };
    for i in 0..20_000 {
        let mut s: Vec<char> = corpus[i % corpus.len()].chars().collect();
        for _ in 0..1 + rnd(4) {
            let at = rnd(s.len() + 1);
            match rnd(3) {
                0 if !s.is_empty() => {
                    let end = (at + rnd(20)).min(s.len());
                    s.drain(at.min(end)..end);
                }
                1 => {
                    let p: Vec<char> = pieces[rnd(pieces.len())].chars().collect();
                    s.splice(at..at, p);
                }
                _ => s.insert(at, char::from_u32(rnd(0x3000) as u32).unwrap_or('?')),
            }
        }
        let src: String = s.into_iter().collect();
        let _ = format(&src);
        if let Ok(set) = compile_with_prelude(&[("f", &src)]) {
            let _ = tcg_engine::CardDb::from_ir(set, &tcg_engine::capabilities());
            let f = format(&src).unwrap();
            assert_eq!(compile_with_prelude(&[("f", &f)]).ok(), compile_with_prelude(&[("f", &src)]).ok(), "{src}");
        }
    }
}

#[test]
fn cards_are_identified_by_oracle_id() {
    let id = "68954295-54e3-4303-a6bc-fc4547a4e3a3";
    let src = format!(
        "(card \"Llanowar Elves\" (oracle-id \"{id}\") (cost {{G}}) (types creature) (subtypes elf druid) (pt 1 1))"
    );
    let set = compile_with_prelude(&[("e", &src)]).unwrap();
    assert_eq!(set.cards[0].oracle_id.as_deref(), Some(id));
    assert_eq!(set.find_oracle(id), Some(tcg_ir::CardId(0)));
    let dup = format!("{src}\n(card \"Other Name\" (oracle-id \"{id}\") (types land))");
    let e = compile_with_prelude(&[("d", &dup)]).unwrap_err();
    assert!(e[0].msg.contains("already used"), "{}", e[0]);
    assert!(err("(card \"X\" (oracle-id \"Not-A-UUID\") (types land))").contains("Oracle ID"));
    // The engine rejects duplicate Oracle IDs from any front-end, too.
    let mut cards = set.cards.clone();
    let mut copy = cards[0].clone();
    copy.name = "Renamed".into();
    cards.push(copy);
    let r = tcg_engine::CardDb::from_ir(tcg_ir::CardSet::new(cards), &tcg_engine::capabilities());
    assert!(matches!(r, Err(tcg_engine::DbError::Malformed { .. })));
}
