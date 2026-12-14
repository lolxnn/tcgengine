# fragarach

Goal (set by the owner on 2026-12-11): a reversible compiler between Oracle text and a typed IR, for use in other software.
It is stage 1 of the engine project (2026-12-14): to help author the cards the engine does not have yet. Like Arena, it need
not cover every card, but what it gives must be predictable: each card says how far it can be trusted, and that trust is
measured on the cards the engine already has (`results/convert_*.tsv`, "tiers").
State and plan: `docs/reports/typed-ir-8.md`. It began as research on one claim: Oracle text is a controlled natural language with a typed
abstract syntax, and one reversible grammar can parse it into that syntax and render it back.
The form to aim for is `docs/theory.md`: check designs against its five layers. Background: `docs/arch.md`. Founding prompt: `GENESIS.md`. Where the documents call
the engine's card language the abstract syntax, they are overridden: it is designed here.

## Invariants

1. Generated files are never edited by hand. Fix the generator or its input.
2. Failure is explicit: nothing is guessed silently. Text that cannot be read is reported as such; a guess is marked as
   one and counted apart from what is read exactly (the owner, 2026-12-14: a marked draft is better than no IR).
3. Evaluation is blind. Grammar work never reads held-out cards.
4. Output is deterministic for the same pinned inputs and grammar version.
5. No whole-sentence function unless marked as an idiom, and idioms are counted.
6. Work on classes of text, never on one card. Examples illustrate a class; they are not targets.
   Report distributions and sample randomly when citing instances.
7. Every claim in a report is tagged MEASURED or INFERRED.
8. The engine project (`../tcgengine`) is read only for the converter from core programs to its card
   language (lifted by the owner on 2026-12-10), and for comparing and borrowing from its IR (2026-12-11):
   inspiration, not a model to copy. Never write there. Open only its cards that are in `work`; for `dev` and held-out cards, scripts may print numbers,
   never text.

## Practice

- `./run.sh` regenerates every result from the pinned inputs; `./bootstrap.sh` installs the toolchain
  into `.toolchain/` and `.venv/` (Linux x86_64, macOS arm64).
- `env.sh` is the only place that defines where tools, caches and build products live. Scripts source it. To use
  `cabal` or `uv` by hand, `source env.sh` first, and give cabal `--builddir="$CABAL_BUILD"`. Nothing goes to `$HOME`.
- Versions are locked in `uv.lock` (Python), `passes/cabal.project.freeze` (Haskell) and `bootstrap.sh` (the rest).
- `.github/workflows/build.yml` installs and builds on a clean machine. It has no card data, so it measures nothing.
- Never open `build/heldout.jsonl`, never print its text. `harness/measure.py heldout` prints numbers.
- Training is divided into `work` and `dev` (salt in the manifest). Grammar work reads `work` only. `dev` is
  blind too: numbers only, as often as needed. Held-out numbers are for finished versions.
- A reference ("it", "that creature") parses to an unresolved leaf. `passes/app/Refs.hs` binds it, and reports
  ambiguous, unbound and blocked leaves instead of guessing. Report parsed and bound separately.
- `passes/app/Elab.hs` turns a card into one program of the core language (`Core.hs`) or refuses it with a reason.
  "Compiled" does not mean correct: read random programs from `build/programs_work.txt` after every change.
- `passes/app/Engine.hs` writes a program in the engine's card language, one case per construct, or refuses it by name.
  It converts the canonical form of the typed IR, so the text and an IR file (`bin/ir engine`) must give the same card.
  `harness/convert.py` checks the result with the engine's `tcg check` and `tcg ir --normal` (both only read) and writes
  to `build/engine/` only. Never run `tcg fmt`, `set`, `bundle`, `fired`, `xmage` or `verify`: they write in its folder.
  "Accepted" does not mean correct, and "different" does not mean wrong: read random cards of both.
- The core is the Haskell state space: trees, the core language (`Core.hs`) and the typed IR (`IR.hs`, `Typed.hs`). Readable
  output is a modular backend over it: the IR as text (`Sexp.hs`, `bin/ir`, `bin/oracle`) and the engine's card language
  (`Engine.hs`) (the owner, 2026-12-14). A backend's needs never shape the core: fix what a backend loses in the backend.
- The typed IR (`passes/explore/`): a word is declared once, for both directions, in `Typed.hs`. What has no form becomes a typed hole.
  `Wording.hs` holds the only rules that merge phrases. No test can see a wrong one: compare it with printed cards before adding it.
- The IR as text for other software: `docs/ir-format.md`, `bin/ir write|check|test|engine`. After a change to the IR, `bin/ir test` must find every card the same.
  `run.sh` writes it to `results/ir_*.tsv`, with `results/types_*.tsv` (typed IR counts) and `results/circle_*.tsv` (the circle).
- `bin/oracle read < CARDS` (Scryfall objects to IR) and `bin/oracle say [TYPES] < IR` (IR back to the grammar's words) are what
  other software calls, the engine project included. Work cards only when testing them here.
- Every card has an IR: what a stage could not read is an `unread` ability with its stage and reasons (`ir read`,
  `docs/ir-format.md`). `run.sh` counts them by stage in `results/total_*.tsv`; dev's IR is piped, never written.
- `say gen` (`passes/explore/Mutate.hs`, in `run.sh`, work only) is the property test of the algebra: programs no card contains, made by moving subterms between abilities, must be said and read back. `results/gen_work.tsv`; failing cells in `build/gen_work.txt`. Judge a fold by the new cells of its sort against the control.
- A step's loop, in two levels: `bin/gates save NAME` before the step; `bin/gates run` after each change (about a minute: work
  only, only the sentences the grammar change can affect (`harness/grammar_diff.py`), only their cards, or every card if the
  Haskell passes changed; the generator on 1 cell in 25; writes `build/quick/`); `bin/gates check` for PASS or FAIL per gate.
  Before a commit, `bin/gates run full` (every sentence, work and dev, the full generator, circle and wording; writes
  `results/`), then `bin/gates check` again. Each parser may use 2 GB (`harness/parse_worker.py`); a sentence that needs more
  is counted as too costly, never dropped. On macOS, which refuses the limit, parsers have none: the few sentences too costly
  on Linux parse there, so their counts differ by platform. `WORKERS` in `env.sh` sets how many. `say` runs on every core (`Par.hs`) and prints
  its phase times on stderr.
- `bin/q "select ..."`: SQL (DuckDB) over the TSVs of `results/` (as `r_name`) and `build/`. It opens no file of dev,
  train or held-out cards.
- `harness/wording.py` (in `run.sh`, work only) measures whether what `say` renders is the wording Oracle prints for that IR: `results/wording_work.tsv`, and 40 random misses in `build/wording_sample.txt` to read.
- `cabal test laws` (in `passes/`) runs the laws that need no card data, on any machine and in CI. A law added there must be seen to fail once.
- The circle (English, IR, English, IR): `say` makes the sentences, `circle.py` parses them anew, `say again` compares. Run dev with `numbers`.
  It cannot see what the IR already dropped: read `lost.py` on `work` too. For what comes back with another meaning, `say why` shows the nearest attempt.
- `inputs/split.tsv` and the salt in `inputs/manifest.json` never change.
- Idioms are GF functions whose name starts with `Idiom`.
- If a GF compile suddenly becomes slow, a linearization type has grown too large: shrink it.
- No network access beyond toolchain and package installation.

## Layout

| Path | Content |
| --- | --- |
| `inputs/` | Bulk file (git-ignored), manifest, split |
| `vendor/tcgengine/` | Scripts copied in step 0, reference only |
| `harness/` | Python: import, split, normalization, census, lexicon, measurement |
| `grammar/` | Hand-written GF |
| `generated/` | Generated GF lexicon and word lists (committed) |
| `passes/` | Haskell passes over the exported abstract syntax |
| `passes/explore/` | The typed IR (`IR.hs`, `Typed.hs`, `Invertible.hs`, `Wording.hs`), its files (`Sexp.hs`, `IrFile.hs`), program to English (`Back.hs`, `Say.hs`) and the laws that need no card data (`Laws.hs`, the cabal test suite `laws`). `run.sh` runs the laws, `ir test`, `types` and the circle; `census` is still a prototype |
| `tracker/` | A page of all `work` cards with image, text, IR and what is wrong: `tracker/run.sh`, then `tracker/open.sh`. The images come from Scryfall when it is open. Dev and held-out cards must never be added |
| `results/` | Measurements (committed) |
| `analysis/` | Throwaway analysis scripts of one session and their outputs (`analysis/session-10/`): not part of `run.sh` |
| `docs/design/` | Proposals for the owner, and the plan (`docs/design/plan.md`) |
| `build/` | Large or intermediate outputs, cabal's included (git-ignored) |
| `bin/` | Wrappers for the local tools: `gf`, `hls`; and `build-grammar`, `build-passes` |
| `.toolchain/` | Local tools and their caches: `bin/`, `dl/`, `src/`, `gf-pkg/`, `.ghcup/`, `cabal/`, `python/` (git-ignored) |
| `.venv/` | Python packages (git-ignored) |
| `docs/reports/` | Session reports |

## Lessons

- Never pass `-optimize-pgf` to GF: the C runtime then rejects most covered sentences, silently.
- `variants {}` anywhere in a linearization kills the whole function, silently. Alternatives (`|`) inside a table over
  verb forms multiply once per form and make parsing several times slower: put them outside the table.
- Linearizing a tree that the grammar has no words for gives an empty text, not an error. Never count it as said.
- An argument that contributes no words leaves a hole (`?`) in the tree. Give it a field that may be empty.
- `./run.sh` covers the training side. `./run.sh --final` adds the held-out numbers: once per finished
  grammar version, never while developing.
- Before adding a phrase, ask what it freezes. Most unparsed sentences contain only known words, so a rule that
  combines them wins more than a new function (`docs/reports/composition-4.md`).
