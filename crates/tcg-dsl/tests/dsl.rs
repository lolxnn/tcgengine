use tcg_dsl::*;
use tcg_ir::Canon;

const MVP: &str = include_str!("../../../cards/mvp.card");
const GATED: &str = include_str!("../../../cards/gated.card");

#[test]
fn mvp_source_compiles_to_the_same_ir_as_the_rust_pool() {
    let set = compile_with_prelude(&[("mvp.card", MVP)]).unwrap_or_else(|e| panic!("{}", e[0]));
    let mut rust = tcg_ir::CardSet::new(tcg_harness::mvp_cards());
    tcg_ir::analysis::finalize(&mut rust);
    for (a, b) in set.cards.iter().zip(&rust.cards) {
        assert_eq!(a, b, "{}", a.name);
    }
    assert_eq!(set.hash128(), rust.hash128());
    tcg_engine::CardDb::from_ir(set, &tcg_engine::capabilities()).expect("MVP pool passes the capability gate");
}

#[test]
fn gated_cards_compile_but_the_engine_rejects_them() {
    let set = compile_with_prelude(&[("gated.card", GATED)]).unwrap_or_else(|e| panic!("{}", e[0]));
    assert_eq!(set.cards.len(), 3);
    let expect = [("Banner of the Grove", "611, 613"), ("Kiln Keeper", "605"), ("Gale Strider", "702.21")];
    for (card, (name, rule)) in set.cards.iter().zip(expect) {
        assert_eq!(card.name, name);
        let one = tcg_ir::CardSet::new(vec![card.clone()]);
        match tcg_engine::CardDb::from_ir(one, &tcg_engine::capabilities()) {
            Err(tcg_engine::DbError::Unsupported { rule: r, .. }) => assert_eq!(r, rule, "{name}"),
            other => panic!("{name}: {other:?}"),
        }
    }
    // Kiln Keeper's ability is recognised as a mana ability (605.1a).
    assert!(matches!(
        set.cards[1].faces[0].abilities[0],
        tcg_ir::AbilityDef::Activated { mana: true, cost: tcg_ir::Cost { tap: true, mana: None }, .. }
    ));
}

#[test]
fn formatter_is_idempotent_and_meaning_preserving() {
    for src in [MVP, GATED, PRELUDE] {
        let once = format(src).unwrap();
        let twice = format(&once).unwrap();
        assert_eq!(once, twice);
        if src != PRELUDE {
            let a = compile_with_prelude(&[("a", src)]).unwrap();
            let b = compile_with_prelude(&[("b", &once)]).unwrap();
            assert_eq!(a, b);
        }
    }
    let ugly = "card \"X\"{cost {R} type instant spell{target t:any;deal 3 damage to t}} # tail\n";
    assert_eq!(
        format(ugly).unwrap(),
        "card \"X\" {\n    cost {R}\n    type instant\n    spell {\n        target t: any\n        deal 3 damage to t\n    }\n}\n\n# tail\n"
    );
}

fn err(src: &str) -> String {
    match compile_with_prelude(&[("t.card", src)]) {
        Ok(_) => panic!("expected an error for {src}"),
        Err(e) => e[0].to_string(),
    }
}

#[test]
fn type_errors_have_spans_and_reasons() {
    let e = err(
        "card \"A\" {\n  cost {U}\n  type instant\n  spell {\n    target t: creature & permanent\n    counter t\n  }\n}",
    );
    assert!(e.starts_with("t.card:6:5: in \"A\": `counter` needs a StackObject"), "{e}");
    let e = err("card \"B\" { cost {R} type instant spell { target t: spell  deal 2 damage to t } }");
    assert!(e.contains("can't be dealt damage"), "{e}");
    let e = err("card \"C\" { cost {R} type instant spell { deal 2 damage to t } }");
    assert!(e.contains("not a declared target"), "{e}");
    let e = err("card \"D\" { cost {B} type sorcery spell { target t: spell  destroy t } }");
    assert!(e.contains("needs a Permanent"), "{e}");
    let e = err("card \"E\" { cost {1} type creature — x }");
    assert!(e.contains("needs `pt`"), "{e}");
    let e = err("card \"F\" { cost {1} type instant spell { target t: frobs  counter t } }");
    assert!(e.contains("unknown selector `frobs`"), "{e}");
    let e = err("card \"G\" { cost {B} type sorcery spell { target t: creature & permanent  t loses 1 life } }");
    assert!(e.contains("not a player target"), "{e}");
    let e = err("card \"H\" { cost {X}{R} type sorcery }");
    assert!(e.contains("X costs"), "{e}");
    let e = err("card \"I\" { type creature pt 1/1 shimmer }");
    assert!(e.contains("unknown card item `shimmer`"), "{e}");
    let e = err("card \"J\" { type land }\ncard \"J\" { type land }");
    assert!(e.contains("duplicate card name"), "{e}");
}

#[test]
fn prelude_cycles_are_rejected() {
    let r = compile(&[(
        "p",
        "selector a = b\nselector b = a\ncard \"Z\" { cost {U} type instant spell { target t: a counter t } }",
    )]);
    let e = r.unwrap_err();
    assert!(e[0].msg.contains("in terms of itself"), "{}", e[0]);
}

/// §12: the DSL compiler never panics. Mutates real sources byte- and token-wise.
#[test]
fn fuzz_never_panics() {
    let corpus = [MVP, GATED, PRELUDE];
    let pieces = [
        "{",
        "}",
        "{T}",
        "{X}",
        ":",
        "—",
        "target",
        "t",
        "deal",
        "-5",
        "999999999999999999999",
        "\"",
        "#",
        "&",
        "|",
        "!",
        "(",
        ")",
        "you control",
        "card",
        "selector",
        "=",
        "pt",
        "1/1",
        "spell",
        "ward",
        "static",
        "get",
        "+1/+1",
    ];
    let mut x: u64 = 0x9e3779b97f4a7c15;
    let mut rnd = |n: usize| {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        (x % n as u64) as usize
    };
    for i in 0..20_000 {
        let base = corpus[i % corpus.len()];
        let mut s: Vec<char> = base.chars().collect();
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
            // Anything that compiles is either accepted by the engine or rejected cleanly.
            let _ = tcg_engine::CardDb::from_ir(set, &tcg_engine::capabilities());
            // And formatting it preserves meaning.
            let f = format(&src).unwrap();
            assert_eq!(compile_with_prelude(&[("f", &f)]).ok(), compile_with_prelude(&[("f", &src)]).ok(), "{src}");
        }
    }
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let src = format!("selector a = {}player{}", "(".repeat(100_000), ")".repeat(100_000));
    assert!(parse(&src).unwrap_err().msg.contains("too deeply"));
    let src = format!("selector a = {}player", "!".repeat(100_000));
    assert!(parse(&src).is_err());
}

#[test]
fn probe_source_matches_the_rust_probe_cards() {
    let src = include_str!("../../../cards/probe.card");
    let set = compile_with_prelude(&[("probe.card", src)]).unwrap_or_else(|e| panic!("{}", e[0]));
    let rust = tcg_harness::probe_cards();
    assert_eq!(set.cards, rust);
    tcg_engine::CardDb::from_ir(set, &tcg_engine::capabilities()).expect("probe cards pass the gate");
    assert_eq!(format(src).unwrap(), src, "probe.card is formatted");
}
