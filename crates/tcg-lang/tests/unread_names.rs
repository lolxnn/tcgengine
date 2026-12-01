//! A name bound and never read doesn't compile (docs/MASTER_PLAN.md, phase 0 step 1b): the text it
//! stands for does nothing, or the code reads something else in its place. Where a form can't be
//! written without a name, a name nobody reads is `_`, which binds nothing; where the name is optional,
//! or where a form whose result nobody reads does nothing (`let`, `choose`, `target`), `_` is refused.
//!
//! The probe cards are written for this check, none of them a card of the corpus.

use tcg_lang::{Prelude, compile_source, load_prelude};

fn root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn prelude_with(extra: &str) -> Prelude {
    let src = std::fs::read_to_string(root().join("cards/prelude.card")).unwrap();
    load_prelude(&format!("{src}\n{extra}")).unwrap()
}

/// Compile a probe card made of `abilities` (an instant: `spell` probes; a creature otherwise).
fn compile(prelude: &Prelude, abilities: &str) -> Result<(), String> {
    let types = if abilities.trim_start().starts_with("(spell") { "instant" } else { "creature) (pt 1 1" };
    let src = format!(
        "(card \"Probe\" (oracle-id \"00000000-0000-0000-0000-000000000000\") (cost {{1}}) (types {types}) {abilities})"
    );
    compile_source(&src, prelude)
        .map(|_| ())
        .map_err(|e| e.into_iter().map(|e| e.message).collect::<Vec<_>>().join("; "))
}

fn refused(prelude: &Prelude, abilities: &str, says: &str) {
    match compile(prelude, abilities) {
        Ok(()) => panic!("compiled, and should not have:\n{abilities}"),
        Err(e) => assert!(e.contains(says), "refused for another reason: {e}\n{abilities}"),
    }
}

fn compiles(prelude: &Prelude, abilities: &str) {
    if let Err(e) = compile(prelude, abilities) {
        panic!("refused: {e}\n{abilities}");
    }
}

#[test]
fn a_name_never_read_is_refused() {
    let p = prelude_with("");
    // A `let` nobody reads.
    refused(&p, "(spell (let n 2) (draw you 1))", "`n` is bound and never read");
    // A target nothing is done to.
    refused(&p, "(spell (target t creature-permanent) (draw you 1))", "`t` is bound and never read");
    // The object of a trigger's pattern, named and never read.
    refused(&p, "(triggered (dies c creature) (gain-life you 1))", "`c` is bound and never read");
    // The name in a pair option.
    refused(
        &p,
        "(triggered (dealt-damage :source (s creature) :to-player (q (opponents))) (draw q 1))",
        "`s` is bound and never read",
    );
    // A cost's name.
    refused(
        &p,
        "(activated (cost (tap) (sacrifice s creature-permanent)) (draw you 1))",
        "`s` is bound and never read",
    );
    // A binding captured by a granted ability, and read neither outside nor inside it.
    refused(
        &p,
        "(spell (target t creature-permanent) (let n 3)
           (effect :end-of-turn (affect t (add-ability (triggered (dies _ (is this)) (draw you 1))))))",
        "`n` is bound and never read",
    );
}

#[test]
fn blank_where_it_is_refused() {
    let p = prelude_with("");
    // `let` with no name to read does nothing.
    refused(&p, "(spell (let _ 2) (draw you 1))", "`_` can't stand for this name");
    // An optional name: leave it out.
    refused(&p, "(triggered (gains-life _ (opponents)) (draw you 1))", "`_` can't stand for this name");
    // A target that binds nothing.
    refused(&p, "(spell (target _ creature-permanent) (draw you 1))", "`_` can't stand for this name");
    // `_` is never something to read.
    refused(&p, "(triggered (dies _ creature) (gain-life (owner-of _) 1))", "`_` binds nothing");
}

#[test]
fn blank_where_a_name_is_required_compiles() {
    let p = prelude_with("");
    compiles(&p, "(triggered (dies _ creature) (gain-life you 1))");
    compiles(&p, "(spell (for-each _ 3 (draw you 1)))");
    // Several in one scope.
    compiles(&p, "(spell (for-each _ 2 (for-each _ 2 (draw you 1))))");
    compiles(&p, "(triggered (dealt-damage :source (_ creature) :to-player (q (opponents))) (draw q 1))");
    compiles(&p, "(activated (cost (tap) (sacrifice _ creature-permanent)) (draw you 1))");
    // A binding read only inside the ability it grants is read.
    compiles(
        &p,
        "(spell (target t creature-permanent) (let n 3)
           (effect :end-of-turn (affect t (add-ability (triggered (dies _ (is this)) (gain-life you n))))))",
    );
}

/// Step 1c: a definition's parameter its body never uses is refused as the prelude loads (a card's
/// argument would be dropped without a word).
#[test]
fn a_parameter_never_used_is_refused() {
    let src = std::fs::read_to_string(root().join("cards/prelude.card")).unwrap();
    let load = |extra: &str| load_prelude(&format!("{src}\n{extra}")).map(|_| ()).map_err(|e| e.message);
    let refused = |extra: &str| match load(extra) {
        Ok(()) => panic!("loaded, and should not have:\n{extra}"),
        Err(e) => assert!(e.contains("its body never uses"), "refused for another reason: {e}\n{extra}"),
    };
    // A verb, a selector and a keyword that take a value and ignore it.
    refused("(defverb probe-gain (p n) (gain-life p 1))");
    refused("(defselector probe-mine (p) (permanents (controlled-by you)))");
    refused("(defkeyword probe-tough ((n int)) (static (affect this (modify-pt 1 1))))");
    // A rest parameter never spliced in.
    refused("(defverb probe-each (p &rest) (draw p 1))");
    // A word in a string isn't a use.
    refused("(defverb probe-say (p) (reveal-named \"p\"))");
    // Used: as a value, as a name the body binds, spliced, inside a granted ability.
    for ok in [
        "(defverb probe-gain (p n) (gain-life p n))",
        "(defverb probe-pick (name p) (choose name (permanents (controlled-by p)) :by p) (tap name))",
        "(defverb probe-both (p &rest) (draw p 1) &rest)",
        "(defkeyword probe-grow ((n int)) (triggered (attacks _ (is this)) (put-counters this +1/+1 n)))",
    ] {
        if let Err(e) = load(ok) {
            panic!("refused: {e}\n{ok}");
        }
    }
}

#[test]
fn prelude_definitions_are_held_to_it_too() {
    // `_` in a definition's body isn't renamed by hygiene, and binds nothing.
    let p = prelude_with("(defverb probe-twice (p) (for-each _ 2 (draw p 1)))");
    compiles(&p, "(spell (probe-twice you))");
    // A name a definition binds and never reads is refused where the definition is used.
    let p = prelude_with("(defverb probe-unread (p) (for-each q 2 (draw p 1)))");
    refused(&p, "(spell (probe-unread you))", "`q`, bound in a prelude definition, is never read");
}
