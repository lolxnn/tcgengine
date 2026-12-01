//! Master plan step 3: the IR's normal form (`tcg_ir::normal`;
//! `docs/reports/2026-12-01-step-3-order-free.md`, "Approved"). Pairs of cards written two ways
//! whose normal forms must be equal (order-free lists, commuting modifications of one layer,
//! comparisons and commutative operands, bindings), and pairs that must stay different (order the
//! kernel reads).

fn prelude() -> tcg_lang::Prelude {
    tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap()
}

/// The IR of one probe card with this body.
fn ir(prelude: &tcg_lang::Prelude, types: &str, body: &str) -> tcg_ir::CardDef {
    let src = format!("(card \"Probe\" (cost {{0}}) {types} {body})");
    let mut defs = tcg_lang::compile_source(&src, prelude).unwrap_or_else(|e| panic!("{body}: {e:?}"));
    defs.remove(0)
}

const CREATURE: &str = "(types creature) (pt 1 1)";
const SORCERY: &str = "(types sorcery)";

/// Each pair: (types, one way, the other way). Returns how many pairs differ as compiled.
fn check(pairs: &[(&str, &str, &str)], equal: bool) -> usize {
    let p = prelude();
    let mut differ = 0;
    for (types, a, b) in pairs {
        let (ia, ib) = (ir(&p, types, a), ir(&p, types, b));
        differ += usize::from(ia != ib);
        let (na, nb) = (tcg_ir::normal::card(&ia), tcg_ir::normal::card(&ib));
        if equal {
            assert_eq!(na, nb, "must normalize equal:\n{a}\n{b}");
        } else {
            assert_ne!(na, nb, "must stay different:\n{a}\n{b}");
        }
    }
    differ
}

#[test]
fn order_free_forms_normalize_equal() {
    let differ = check(
        &[
            // Pred::And: a pure all.
            (
                SORCERY,
                "(spell (target t (permanents (and creature other (controlled-by you)))) (destroy t))",
                "(spell (target t (permanents (and (controlled-by you) creature other))) (destroy t))",
            ),
            // Pred::Or: a pure any.
            (
                SORCERY,
                "(spell (target t (permanents (or artifact enchantment))) (destroy t))",
                "(spell (target t (permanents (or enchantment artifact))) (destroy t))",
            ),
            // Two commuting modifications of layer 6 swapped.
            (
                CREATURE,
                "(static (affect (permanents creature) (add-ability (keyword flying)) (add-ability (keyword trample))))",
                "(static (affect (permanents creature) (add-ability (keyword trample)) (add-ability (keyword flying))))",
            ),
            // Modifications of different layers swapped (each layer is its own pass).
            (
                CREATURE,
                "(static (affect (permanents creature) (modify-pt 1 1) (add-ability (keyword flying))))",
                "(static (affect (permanents creature) (add-ability (keyword flying)) (modify-pt 1 1)))",
            ),
            // The types of one modification: a set.
            (
                CREATURE,
                "(static (affect (permanents land) (add-types artifact creature)))",
                "(static (affect (permanents land) (add-types creature artifact)))",
            ),
            // Renamed bindings.
            (
                SORCERY,
                "(spell (target t (permanents creature)) (target p (players)) (destroy t) (draw p 1))",
                "(spell (target victim (permanents creature)) (target who (players)) (destroy victim) (draw who 1))",
            ),
            // `(< a b)` is `(> b a)`.
            (SORCERY, "(spell (if (< (life you) 10) (draw you 1)))", "(spell (if (> 10 (life you)) (draw you 1)))"),
            // `(<= a b)` is `(>= b a)`, with bindings.
            (
                SORCERY,
                "(spell (target t (permanents creature)) (if (<= (power t) (toughness t)) (destroy t)))",
                "(spell (target t (permanents creature)) (if (>= (toughness t) (power t)) (destroy t)))",
            ),
            // Commutative operands.
            (
                SORCERY,
                "(spell (gain-life you (+ 1 (count (permanents creature)))))",
                "(spell (gain-life you (+ (count (permanents creature)) 1)))",
            ),
            (SORCERY, "(spell (gain-life you (* 2 (life you))))", "(spell (gain-life you (* (life you) 2)))"),
            // Expr::And.
            (
                SORCERY,
                "(spell (if (and (> (life you) 5) (your-turn)) (draw you 1)))",
                "(spell (if (and (your-turn) (> (life you) 5)) (draw you 1)))",
            ),
        ],
        true,
    );
    // Only the renamed bindings compile to the same IR already (names are positional, R6).
    assert_eq!(differ, 10, "pairs whose compiled IR differs");
}

#[test]
fn ordered_forms_stay_different() {
    let _ = check(
        &[
            // Two statements swapped (608.2c).
            (SORCERY, "(spell (draw you 1) (gain-life you 2))", "(spell (gain-life you 2) (draw you 1))"),
            // Loses all abilities, then gains one; both layer 6 (613.6).
            (
                CREATURE,
                "(static (affect (permanents creature) (lose-all-abilities) (add-ability (keyword flying))))",
                "(static (affect (permanents creature) (add-ability (keyword flying)) (lose-all-abilities)))",
            ),
            // Two targets swapped (601.2c: chosen in order).
            (
                SORCERY,
                "(spell (target t (permanents creature)) (target p (players)) (destroy t) (draw p 1))",
                "(spell (target p (players)) (target t (permanents creature)) (destroy t) (draw p 1))",
            ),
            // Two base power and toughness settings swapped: the later wins (613.7).
            (
                CREATURE,
                "(static (affect (permanents creature) (set-base-pt 1 1) (set-base-pt 2 2)))",
                "(static (affect (permanents creature) (set-base-pt 2 2) (set-base-pt 1 1)))",
            ),
            // Union members swapped: the kernel keeps first-seen order.
            (
                CREATURE,
                "(static (affect (union (permanents creature) (permanents artifact)) (modify-pt 1 1)))",
                "(static (affect (union (permanents artifact) (permanents creature)) (modify-pt 1 1)))",
            ),
            // Setting types, then adding one, in layer 4.
            (
                CREATURE,
                "(static (affect (permanents land) (set-types creature) (add-types artifact)))",
                "(static (affect (permanents land) (add-types artifact) (set-types creature)))",
            ),
            // Non-commutative operands.
            (SORCERY, "(spell (gain-life you (- 10 (life you))))", "(spell (gain-life you (- (life you) 10)))"),
            (SORCERY, "(spell (if (< (life you) 10) (draw you 1)))", "(spell (if (< 10 (life you)) (draw you 1)))"),
        ],
        false,
    );
}

/// Over the whole corpus: the normal form is a fixed point, and computing it changes nothing in
/// the IR it is computed from.
#[test]
fn normal_form_is_idempotent_over_the_corpus() {
    let p = prelude();
    let mut n = 0;
    for entry in std::fs::read_dir("../../cards/oracle").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|x| x != "card") {
            continue;
        }
        let Ok(defs) = tcg_lang::compile_source(&std::fs::read_to_string(&path).unwrap(), &p) else { continue };
        for d in defs {
            let before = d.clone();
            let once = tcg_ir::normal::card(&d);
            assert_eq!(d, before, "{}: the IR changed", path.display());
            assert_eq!(tcg_ir::normal::card(&once), once, "{}: not a fixed point", path.display());
            n += 1;
        }
    }
    assert!(n > 9000, "{n} cards");
}
