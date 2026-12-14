# 2026-12-14: fragarach merge step 4, restructure by pure moves

Plan: `docs/MASTER_PLAN.md`, step 3.4. Design: `fragarach.layout`, `fragarach.engine`. Acceptance: identical outputs.

## What moved

- `passes/` is gone. One cabal package at the top of `fragarach/` (`fragarach.cabal`, `cabal.project`,
  `cabal.project.freeze`, `hie.yaml`):
  - **library**, by layer, the layers as source folders so module names are unchanged: `src/Text` (Tree), `src/Refs`
    (Refs), `src/Core` (Core, Elab, Face), `src/IR` (IR, Typed, Invertible, Wording, Prism, Sexp, IrCheck, Wrongs),
    `src/Say` (Back, Mutate, Par), `src/Engine.hs` and `src/Engine/`, plus `generated/Names.hs`;
  - **internal library `oracle`**: GF's exported typed syntax (`build/haskell/Oracle.hs`), `-O0` as before;
  - **one executable `fragarach`**: `app/Main.hs` runs the former `main` of `passes`, `resolve`, `compile`, `convert`,
    `census`, `say`, `types`, `ir` (now `app/Passes.hs` ... `app/IrFile.hs`, only their `module` line changed; `Passes`
    keeps `-O0` by a pragma) with the arguments after the command; threaded with `-N`, as `say` was;
  - **test-suite `laws`**: `test/Laws.hs`.
- `explore/*.py` (`circle.py`, `lost.py`, `missing.py`, `sorts.py`) to `harness/`.
- `Engine.hs` (1,543 lines) into six modules, every line copied verbatim by a script that checks each source line lands
  exactly once (only the blank line after the imports is not copied): `Engine.Base` 103, `Engine.Term` 525,
  `Engine.Cost` 103, `Engine.Keyword` 53, `Engine.Statement` 655, `Engine` 181 (the card; same export list). Three
  helpers moved to the module that first needs them (`you_`, `number_` to Base, `kindOf` to Cost). The design asked for
  the ten families; the file has two recursive groups (objects/predicates/numbers/events; granted abilities/changes/
  statements/abilities/statics), so a finer split needs `.hs-boot` files. Left to the owner.
- Callers: `run.sh`, `bin/gates`, `bin/oracle`, `bin/ir`, `bin/build-passes`, `tracker/run.sh` call `"$F" COMMAND`;
  `harness/convert.py`, `oracle.py`, `gates.py` add the command; `gates.py` hashes `src/`, `app/`, `generated/` (an old
  snapshot therefore recompiles every card once).

## Identical outputs

Reference: `target/fragarach-3c/`, a copy of the outputs of c9dd8241. New: `./run.sh` (954 s), then

    diff -rq target/fragarach-3c target/fragarach -x cabal -x pycache -x snap

Three files differ, none from the code: `convert_work.tsv` and `convert_dev.tsv` in the `engine commit` line only
(94436329 → c9dd8241), and `parsed_now_train.txt` (the sentences parsed afresh in this run: none, all came from the parse
cache). Every other file, the engine drafts (`build/engine/`) included, is byte-identical.

Commands `run.sh` does not run, the old executables of the saved build against the new binary on the same input
(scratchpad `extra-compare.sh`): `types` (text mode), `ir write`, `ir check`, `ir engine HEADERS`, `say cards` (the tracker, one card in 8), and `say ir` (what
`bin/oracle say` runs; on the first 300 cards of `total_work.ir`, 819 lines, since the whole file passes the 600 s
limit; scratchpad `say-ir-compare.sh`): stdout and stderr identical. `census` (never built before) runs.
