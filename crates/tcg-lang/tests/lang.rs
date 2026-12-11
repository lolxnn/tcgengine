use std::path::Path;

use tcg_ir::*;
use tcg_lang::{compile_source, load_prelude, read};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn prelude() -> tcg_lang::Prelude {
    load_prelude(&std::fs::read_to_string(root().join("cards/prelude.card")).unwrap()).unwrap()
}

fn one(src: &str) -> Result<CardDef, String> {
    compile_source(src, &prelude()).map(|mut v| v.remove(0)).map_err(|e| e[0].message.clone())
}

#[test]
fn every_card_file_compiles() {
    let p = prelude();
    let dir = root().join("cards/oracle");
    let mut n = 0;
    for f in std::fs::read_dir(dir).unwrap().flatten() {
        let src = std::fs::read_to_string(f.path()).unwrap();
        let cards = compile_source(&src, &p).unwrap_or_else(|e| panic!("{}: {e:?}", f.path().display()));
        for c in cards {
            let stem = f.path().file_stem().unwrap().to_string_lossy().to_string();
            let id = c.oracle_id.clone().expect("real cards carry their Oracle ID");
            assert!(stem.ends_with(&id), "{stem}: file name and oracle-id disagree");
            n += 1;
        }
    }
    assert!(n >= 8);
}

#[test]
fn fling_binds_the_sacrificed_creature_live() {
    let src =
        std::fs::read_to_string(root().join("cards/oracle/fling--24227761-b50e-4b9e-93a2-e82d053b3e3d.card")).unwrap();
    let c = compile_source(&src, &prelude()).unwrap().remove(0);
    let Ability::Spell(p) = &c.abilities[0] else { panic!() };
    // c (cost), t (target): both Live; the damage reads c's power (608.2h through LKI).
    assert_eq!(p.binds, vec![BindKind::Live, BindKind::Live]);
    assert!(matches!(&p.body[0], Stmt::Verb(Verb::Damage { amount: Expr::Power(_), .. })));
}

#[test]
fn prelude_expansion_is_hygienic() {
    // The caller's `paid` must not be captured by unless-pays' own `paid`.
    let c = one(
        "(card \"T\" (cost {U}) (types instant)
           (spell (target s (spells)) (let paid 3) (unless-pays (controller-of s) (cost {1}) (counter s)) (draw you paid)))",
    )
    .unwrap();
    let Ability::Spell(p) = &c.abilities[0] else { panic!() };
    let Stmt::Verb(Verb::Draw { n: Expr::Var(b), .. }) = p.body.last().unwrap() else { panic!() };
    assert_eq!(p.binds[b.0 as usize], BindKind::Result);
    assert!(matches!(&p.body[0], Stmt::Let { bind, .. } if bind == b), "draw uses the caller's paid");
}

/// `choose-number :options`: a choice said in words ("your choice of a +1/+1 counter or two charge
/// counters"); the number is the option's place, `max` one less than their count; `:max` with it, a
/// single option, or a non-string option is refused.
#[test]
fn choose_number_options_are_words() {
    let c = one("(card \"T\" (types instant)
           (spell (choose-number k :by you :options (\"a +1/+1 counter\" \"two charge counters\")) (draw you k)))")
    .unwrap();
    let Ability::Spell(p) = &c.abilities[0] else { panic!() };
    let Stmt::ChooseNumber { max, options, counters, .. } = &p.body[0] else { panic!("{:?}", p.body[0]) };
    assert_eq!(options, &vec!["a +1/+1 counter".to_string(), "two charge counters".to_string()]);
    assert_eq!(max, &Expr::Int(1));
    assert!(counters.is_none());
    let bad = |opts: &str| {
        one(&format!("(card \"T\" (types instant) (spell (choose-number k :by you {opts}) (draw you k)))"))
    };
    assert!(bad(":max 1 :options (\"a\" \"b\")").unwrap_err().contains("not both"));
    assert!(bad(":options (\"only one\")").unwrap_err().contains("two or more"));
    assert!(bad(":options (\"a\" b)").unwrap_err().contains("string"));
}

#[test]
fn errors_are_reported() {
    assert!(one("(card \"T\" (types instant) (spell (draw you nobody)))").unwrap_err().contains("not bound"));
    assert!(one("(card \"T\" (types instant) (spell (damage this you you)))").unwrap_err().contains("expected"));
    assert!(
        one("(card \"T\" (types instant) (spell (target t (players)) (counter t)))").unwrap_err().contains("expected")
    );
    assert!(one("(card \"T\" (types instant) (frobnicate))").unwrap_err().contains("unknown card field"));
    // `lose-ability` takes a keyword: anything else would remove nothing (613.1f).
    let lose = |k: &str| {
        one(&format!(
            "(card \"T\" (cost {{1}}) (types enchantment) (static (affect (permanents creature) (lose-ability {k}))))"
        ))
    };
    assert!(lose("flying").is_ok());
    assert!(lose("defender").is_ok());
    assert!(lose("fliyng").unwrap_err().contains("not a keyword"));
    assert!(lose("(keyword flying)").is_err());
    let rec = load_prelude("(defverb a () (b)) (defverb b () (a))").unwrap_err();
    assert!(rec.message.contains("recursive"));
    assert!(read("(card").is_err());
}

#[test]
fn scopes_end_with_their_block() {
    assert!(
        one("(card \"T\" (types sorcery) (spell (for-each p (players) (draw p 1)) (draw p 1)))")
            .unwrap_err()
            .contains("not bound")
    );
}

/// Forms that would compile and silently do nothing are rejected: counters with rules the
/// engine doesn't implement, and triggers in zones the kernel doesn't listen to (found by the
/// K8 probe's agents).
/// CR: 122.1a, 122.1b, 113.6
#[test]
fn silent_forms_are_rejected() {
    let card =
        |body: &str| format!("(card \"T\" (cost {{1}}) (types creature) (pt 1 1) (activated (cost (tap)) {body}))");
    // A +X/+Y kind that doesn't parse would change nothing (122.1a); a well-formed one is applied.
    for (kind, rule) in [("decayed", "122.1b"), ("defense", "122.1g"), ("+1/1", "122.1a")] {
        let e = one(&card(&format!("(put-counters this {kind} 1)"))).unwrap_err();
        assert!(e.contains(rule), "{kind}: {e}");
    }
    // Stun counters are implemented now (122.1d, census r1 gap round); +X/+Y kinds (122.1a); shield and
    // finality counters (122.1c, 122.1h, gap round 7).
    for kind in
        ["+1/+1", "-1/-1", "+1/+0", "-0/-1", "charge", "lore", "stun", "flying", "lifelink", "shield", "finality"]
    {
        assert!(
            one(&card(&format!("(put-counters this {kind} 1)"))).is_ok(),
            "{kind} has no rule of its own, or is implemented"
        );
    }
    // A spell's own cast trigger is listened for on the stack (113.6k).
    let stack = "(card \"T\" (cost {1}) (types instant) (triggered (casts _ (is this)) :zone stack (draw you 1)) (spell (draw you 1)))";
    assert!(one(stack).is_ok(), "stack triggers are listened for");
    let library =
        "(card \"T\" (cost {1}) (types creature) (pt 1 1) (triggered (step-begins upkeep) :zone library (draw you 1)))";
    assert!(one(library).unwrap_err().contains("113.6"), "library triggers aren't");
    let graveyard = "(card \"T\" (cost {1}) (types creature) (pt 1 1) (triggered (step-begins upkeep) :zone graveyard (draw you 1)))";
    assert!(one(graveyard).is_ok(), "graveyard triggers are listened for");
}

/// `:attacking` is a flag: an option after it isn't swallowed as its value (census t1 found
/// `:tapped :attacking :except (…)` silently dropping the exceptions).
#[test]
fn attacking_is_a_flag() {
    let c = one("(card \"T\" (cost {1}) (types creature) (pt 1 1)
           (triggered (attacks _ (is this)) (create-token-copy this :tapped :attacking :except ((set-base-pt 4 4)))))")
    .unwrap();
    let Ability::Triggered { program, .. } = &c.abilities[0] else { panic!() };
    let Stmt::Verb(Verb::CreateTokenCopy { except, tapped, attacking, .. }) = &program.body[0] else { panic!() };
    assert!(*tapped && *attacking);
    assert_eq!(except.len(), 1, "the exception isn't swallowed");
}

/// A prelude macro whose binding name is also a word in its body (here the subtype `bear`) is
/// refused: hygiene would rename the word too (found writing amass).
#[test]
fn hygiene_leak_is_refused() {
    let p = load_prelude(
        "(defverb make-bear (n) (let bear n) (create-tokens bear (token \"B\" (types creature) (subtypes bear) (pt 1 1))))",
    )
    .unwrap();
    let e = compile_source("(card \"T\" (cost {1}) (types sorcery) (spell (make-bear 2)))", &p).unwrap_err();
    assert!(e[0].message.contains("binding names"), "{}", e[0].message);
}
