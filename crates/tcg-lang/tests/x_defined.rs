//! X with nothing that sets it doesn't compile (docs/MASTER_PLAN.md, phase 0 step 1a). The kernel reads
//! an X no cost announced as 0, so a card whose X nothing sets compiles and does nothing where its text
//! says "X". X is set by an {X} or X in the spell's own costs (107.3a), by an activated ability's own
//! cost (107.3k), for an enters-the-battlefield trigger or replacement by the spell that became the
//! permanent (107.3m), and for a delayed trigger or an effect by the spell or ability that created it
//! (107.3n, 611.2d); a gained ability defines its own X or has 0 (107.3j).
//!
//! The probe cards are written for this check, none of them a card of the corpus.

use tcg_lang::{Prelude, compile_source, load_prelude};

fn prelude() -> Prelude {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    load_prelude(&std::fs::read_to_string(root.join("cards/prelude.card")).unwrap()).unwrap()
}

fn compile(p: &Prelude, cost: &str, types: &str, abilities: &str) -> Result<(), String> {
    let src = format!("(card \"Probe\" (cost {cost}) (types {types}) {abilities})");
    compile_source(&src, p).map(|_| ()).map_err(|e| e.into_iter().map(|e| e.message).collect::<Vec<_>>().join("; "))
}

#[test]
fn x_with_nothing_that_sets_it_is_refused() {
    let p = prelude();
    for (cost, types, abilities) in [
        // A spell with no X in its costs.
        ("{1}{R}", "instant", "(spell (draw you x))"),
        // An activated ability with no X in its cost, on a permanent with none either.
        ("{2}", "artifact", "(activated (cost (tap)) (gain-life you x))"),
        // A static ability: a permanent's X is 0 (107.3m).
        ("{X}{G}", "creature) (pt 0 0", "(static (affect this (modify-pt x 0)))"),
        // A trigger other than entering, on a permanent cast with X (107.3m is for entering only).
        ("{X}{G}", "creature) (pt 1 1", "(triggered (attacks _ (is this)) (gain-life you x))"),
        // Another creature entering: 107.3m is the permanent's own enters trigger.
        ("{X}{G}", "creature) (pt 1 1", "(triggered (enters _ (and creature other)) (gain-life you x))"),
        // Casting another spell, while this is a permanent: its X is 0.
        ("{X}{U}", "creature) (pt 1 1", "(triggered (casts _ any :by you) (gain-life you x))"),
        // A gained ability that doesn't define X (107.3j), granted by a spell that has one.
        (
            "{X}{W}",
            "instant",
            "(spell (target t creature-permanent)
               (effect :end-of-turn (affect t (add-ability (triggered (attacks _ (is this)) (gain-life you x))))))",
        ),
    ] {
        match compile(&p, cost, types, abilities) {
            Ok(()) => panic!("compiled, and should not have: {cost} {abilities}"),
            Err(e) => assert!(e.contains("X is set by nothing"), "refused for another reason: {e}\n{abilities}"),
        }
    }
}

#[test]
fn x_that_something_sets_compiles() {
    let p = prelude();
    for (cost, types, abilities) in [
        ("{X}{R}", "instant", "(spell (target t (any-target)) (damage this x t))"),
        ("{2}", "artifact", "(activated (cost {X} (tap)) (gain-life you x))"),
        ("{X}{G}", "creature) (pt 0 0", "(triggered (enters _ (is this)) (gain-life you x))"),
        ("{X}{G}", "creature) (pt 0 0", "(static (replace (enters _ (is this)) (modify (with-counters +1/+1 x))))"),
        // A delayed trigger created by a spell with X (107.3n).
        ("{X}{B}", "sorcery", "(spell (delayed (step-begins end) :once (gain-life you x)))"),
        // "When you cast this spell": the trigger's source is the spell, with its X.
        ("{X}{U}", "creature) (pt 1 1", "(triggered (casts _ (is this)) :zone stack (gain-life you x))"),
        // A binding named x is a name, not X.
        ("{1}", "instant", "(spell (let x 3) (gain-life you x))"),
    ] {
        if let Err(e) = compile(&p, cost, types, abilities) {
            panic!("refused: {e}\n{cost} {abilities}");
        }
    }
}
