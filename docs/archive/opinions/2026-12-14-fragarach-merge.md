# Bringing fragarach into tcgengine: a draft (2026-12-14)

A draft for the owner. fragarach (`../fragarach`, `typed-ir` 7575e55) is a grammar-based compiler from Oracle text to a
typed IR, with a backend that writes tcgengine cards. The owner wants one project: only the parts that do the work,
adapted to this tree's form, not the other repository copied whole. Nothing here is done; the decisions at the end are
the owner's. Sources: fragarach's `README.md`, `CLAUDE.md`, `run.sh`, `harness/convert.py`, and its reply to our questions
(`docs/design/engine-agent-reply.md` there).

## What fragarach is, in numbers (its own, against engine 06895882)

- 21,854 work cards with text; 15,280 with a full typed IR; 11,732 written for the engine; about 11,500 accepted by
  `tcg check`.
- Of accepted cards we also have, **90.4%** have the same `tcg ir --normal` as ours (work, 4,644 of 5,137); dev, measured
  blind: 90.6% (811 of 895). In a reading of 18 differing cards: 6 its errors, 12 notation, 0 ours.
- The cards we lack that it accepts: 6,385 (work only; dev and held-out are blind, see decision D4).
- Tracked source: 151 files, 1.3 MB of history. On disk 6.6 GB: the toolchain (5.9 GB), the build (554 MB), the venv
  (50 MB), none of it tracked.

## What to keep, adapt or drop

| fragarach | Lines | Verdict | Where it goes |
|---|---|---|---|
| `grammar/` (GF: `Oracle`, `OracleEng`, `ResEng`, `Cats*`) | 1,880 | keep | `fragarach/grammar/` |
| `passes/app/` (Refs, Elab, Core, Face, Engine, …) | 3,550 | keep, restructure | `fragarach/src/`, by layer (below) |
| `passes/explore/` (IR, Typed, Wording, Sexp, Say, Back, Laws, Mutate, …) | 3,400 | keep, restructure | `fragarach/src/` and `fragarach/test/` |
| `passes/*.cabal`, `cabal.project.freeze` | 120 | keep | `fragarach/` (one package) |
| `generated/` (lexicon, keyword shapes, `Names.hs`) | 4,100 | keep generated and committed, checked up to date by the gate (as `docs/language-reference.md` is) | `fragarach/generated/` |
| `harness/` text normalization, lexicon, GF lexicon, references, prepare, parse worker, measure, wording, grammar diff, convert | ≈1,500 | keep, adapt | `fragarach/harness/`, behind one entry script |
| `harness/common.py` bulk reading and scope | 65 | drop | `scripts/corpus.py` (our corpus, our scope) |
| `inputs/split.tsv` (32,495 rows), `harness/split.py` | 32,500 | drop the table, keep the rule | the split is computed from the two salts in the manifest; a test pins its counts |
| `inputs/manifest.json` | 22 | keep the salts and rules | `fragarach/split.json` |
| `vendor/tcgengine/` | 680 | drop | copies of our own scripts |
| `analysis/` | 4,900 | drop | one session's throwaway scripts; what they found is in its reports |
| `results/` | 4,700 | drop from git | regenerated into `target/fragarach/`; numbers go into reports, with the command |
| `tracker/`, `harness/review_sheet.py` | 790 | keep (D7) | `fragarach/tracker/` |
| `bin/*`, `run.sh`, `bin/gates`, `harness/gates.py` | 380 | replace | one entry: `tcg fragarach setup / build / draft / measure / say` (D3) |
| `bin/q`, `harness/q.py` | 50 | replace (D7, D8) | `tcg query`, over all the project's data |
| `bootstrap.sh`, `env.sh`, `toolchain.json` | 120 | adapt | `tcg fragarach setup`, pins in `fragarach/toolchain.json` |
| `uv.lock`, `pyproject.toml` (`pgf`, `duckdb`) | 60 | keep `pgf`; the `duckdb` package goes (D8 uses the binary) | `fragarach/` |
| `.github/workflows/build.yml` | 23 | keep, adapt (D7) | `.github/workflows/` of this repository |
| `docs/theory.md`, `arch.md`, `overview.md`, `ir-format.md`, `design/algebra.md` | 830 | merge | one design document, `docs/architectures/fragarach.md`, sections numbered and never renumbered (as `v0.5.md`) |
| `docs/reports/*`, `GENESIS.md`, `docs/design/plan.md`, reply | 2,050 | records | `docs/archive/fragarach/`; open items carried into `docs/MASTER_PLAN.md` and `docs/ROADMAP.md` |
| `CLAUDE.md` invariants and lessons | 110 | merge | invariants into the design document; the few that bind every agent into our `CLAUDE.md` |

About 10,400 lines of source come over, plus 4,100 generated; about 47,000 of its 61,800 tracked lines (the split
table, results, copies, analysis) don't (line counts: `git ls-files | xargs wc -l` in `../fragarach`).

## The proposed layout

```
fragarach/                  the Oracle-text compiler (Haskell + GF), one cabal package
  grammar/                  hand-written GF
  generated/                generated from the corpus, committed, checked by the gate
  src/
    Text/                   tokens and the tree read from GF (Tree)
    Refs/                   reference binding (Refs, Resolve)
    Core/                   the core language and elaboration (Core, Elab, Face)
    IR/                     the typed IR (IR, Typed, Types, Invertible, Wording, Prism) and its files (Sexp, IrFile, IrCheck)
    Say/                    IR back to English (Back, Say)
    Engine/                 the tcgengine backend, Engine.hs (1,543 lines) split by the language's ten families
  app/                      the executables (one `fragarach` binary with subcommands, in place of five)
  test/                     the laws (Laws, Mutate): no card data needed
  harness/                  Python: normalization, lexicon, measurement, conversion check
  split.json, toolchain.json, fragarach.cabal, cabal.project.freeze
  tracker/                  the per-card page (image, text, IR in each form, what is wrong)
crates/tcg-cli              `tcg fragarach setup / build / draft / measure / say`: the one entry
target/fragarach/           build products, drafts, measurements (git-ignored)
.toolchain/                 GHC, cabal, GF, the venv (git-ignored; outside target/, so `cargo clean` doesn't delete 6 GB)
```

## How it fits the pipeline

- **Input:** `scripts/corpus.py`, the same corpus and scope as every other script (commander-legal or vintage-restricted).
  fragarach today reads its own snapshot with vintage scope: the counts change when it switches, reported.
- **Output:** drafts at `target/fragarach/drafts/<slug>--<oracle_id>.card`, formatted by `tcg fmt` (allowed now: the
  rule that it never writes in this folder goes; the rule that it never writes in `cards/` stays). For each draft: its
  tier, its IR, the IR said back in English beside the Oracle text with the meaning-carrying words that differ marked, its
  holes with their sentences, and any backend fallback or marked guess.
- **Batches:** `scripts/batch-packets.py` puts the draft in the packet in place of today's draft; a converter reviews and
  corrects instead of writing. A card fragarach refuses goes as now. Refusals map to rows of `cards/gaps.tsv`.
- **The verification record** says which cards started from a fragarach draft and at which commit, so its error rate is
  measured per batch on the cards it serves (the format change is decision D6).
- **Independence:** a difference between a draft and the Oracle text, or between fragarach and a committed card, is
  settled by the Comprehensive Rules and the rulings, never by making one side copy the other. The core (grammar,
  references, core language, IR) is never tuned on one card; the backend follows our conventions. Into `CLAUDE.md`.

## Order of work (each a commit through the gate)

1. **Baseline at the source.** In `../fragarach`, run its full gates on 7575e55 (its last commit says they weren't run)
   and keep the hashes of its outputs on its pinned input: the work IR file, every engine draft, the counts.
2. **Move, unchanged in behaviour.** The kept files into the layout above, one package, `tcg fragarach setup` and
   `build`. Acceptance: on fragarach's pinned input, the same outputs byte for byte as step 1.
3. **Rewire the inputs.** `scripts/corpus.py` in place of its bulk reader, the split computed from the salts, outputs in
   `target/fragarach/`. Acceptance: still identical on the pinned input; then switch to our corpus and report what moved.
4. **Restructure, pure moves.** Modules by layer, `Engine.hs` by family, one executable. Acceptance: identical outputs.
5. **Tooling and docs.** The design document; records to the archive; `CLAUDE.md`; the hook (`cabal`, `gf`, Haskell and
   GF files), the code-search skill (Haskell LSP, ast-grep's Haskell), `scripts/code-map.py`, `scripts/file-sizes.py`, the
   new-machine setup. A gate step, skipped without the toolchain as the XMage ratchet is: generated files up to date, the
   laws, the IR files read back identical (time to be measured; target under 30 s).
6. **Into the pipeline.** Drafts in the packets, the record's new field, refusals mapped to gap rows.
7. **Judge the disagreements.** The ≈490 cards where its draft and our committed card differ: equivalent, its error, or
   ours. Ours are escapes (they count against the escape rule) and are fixed; its errors become backend or core fixes by
   class.
8. **A trial batch**, as batch 2 trialled the lean pipeline: about 100 gap-free cards from the top 7,500 that it accepts,
   full checks, compared with batch 10 and gap round 11 on tokens per card and wrong per 100. Kept if it holds.
9. **Archive `../fragarach`** read-only, its last commit named in the design document.

## The authoring pipeline: the owner's decisions (2026-12-14)

1. **The source stays hand-written.** `cards/oracle/*.card` are the committed source; fragarach drafts them, agents
   review. Cards are not generated from Oracle text.
2. **Against anchoring** (a reviewer approving a plausible draft): scenarios written from the Oracle text and rulings
   without seeing the draft, run against it; and a blind sample, a model converting without the draft, compared with
   fragarach's. Both measured per batch. No planted errors.
3. **An agreement ratchet in the commit gate**, as the XMage one: fragarach's output for every committed card equals it
   or is on a judged list (equivalent, or fragarach wrong with its reason); skipped without the toolchain.
4. **Trust by measurement:** every draft reviewed at first; a tier (clean, flagged) moves to sampled review only after its
   escape rate stays low over a few batches, on the owner's call.

The tiers: **clean** (accepted by `tcg check`, no fallback or marked guess, the English said back carries the same
meaning-carrying words as the Oracle text), **flagged** (accepted, with a fallback, a guess or lost words; review on the
flagged sentences), **refused** (a hole or a refusal: written as now, or a gap row).

## The merge: the owner's decisions (2026-12-14)

- **D1. Name and place:** `fragarach/` at the top level.
- **D2. History:** the kept files are copied in one commit naming fragarach's commit; the old repository is archived
  as the record.
- **D3. The entry:** a `tcg` subcommand (`tcg fragarach setup / build / draft / measure / say`), which runs the Haskell
  binary and the Python harness.- **D4. The blind split:** one final held-out measurement, then the split is retired; from then on fragarach is measured
  by what the pipeline finds wrong in its drafts, batch by batch.
- **D5. The gate step:** in `check.sh commit`, skipped without the toolchain (follows from the agreement ratchet).
- **D6. The record:** a `drafted-by` field on verification rows of written cards: `fragarach@COMMIT` and its tier, or
  empty.
- **D7. What is dropped:** fragarach's `bin/q` and `harness/q.py`, replaced by `tcg query` (D8). **The tracker page and
  the CI workflow are kept**: the tracker under `fragarach/tracker/`, the workflow adapted to this repository.

- **D8. `tcg query`: SQL over all the project's data**, for the whole project, not only fragarach. The DuckDB
  command-line binary (installed on the owner's machine: v2.0.1), pinned in the new-machine setup; no Python package
  and no Rust crate. One file of named views over the files as they are in git or `target/` (the corpus, `gaps.tsv`, the
  verification record, the XMage report, batch lists, fragarach's measurements), which also documents the data.
  Read-only: the TSV and JSONL files stay the data; DuckDB is how they are queried. `tcg query "select …"`; the hook lets
  it through. A number in a report can cite its query.
- **D9. One implementation of each job.** In step 3, each of fragarach's harness scripts is compared with this
  repository's scripts (text normalization, census, normal-form comparison, measurement): replaced by ours, replacing
  ours, or kept because it does something ours doesn't. Recorded in the step's report.

## The order of the work: the owner's decisions (2026-12-14)

- **Card conversion waits** until the authoring machinery is built: the architecture, then the merge, then batches through
  the new pipeline ("we need to be inspired from Arena": cards come from a compiler over their text, reviewed).
- **The merge goes ahead without a trial first**; the trial batch stays its step 8, as a measurement, not a condition.
- **Adopted from the agent's critique:** the architecture keeps rationale and policies, not only what the code does
  (quarantine, the escape rule, the language's conventions), and the skills are rewritten with it; sections have stable
  ids that never change, cited from code; the agreement ratchet's time is measured, and its skip is loud; escapes found by
  the disagreement audit on old cards are fixed and reported apart, and don't pause batches; fragarach is frozen at one
  commit during steps 1–4; the architecture is written in reviewed slices.

## Writing the architecture: the owner's decisions (2026-12-14)

- One folder, `docs/architecture/`: the compression of the code, which is the source of truth. Every other document
  except `docs/MASTER_PLAN.md` and `docs/ROADMAP.md` (journals of work) goes to `docs/archive/` and is not read. Code
  comments citing the old documents' sections are rewritten in one pass to the new sections.
- **The freeze rule:** sections are never renumbered or deleted; changes add or mark a section superseded, each design
  change approved by the owner and recorded in its section; every section states whether it is built (with the code
  that does it), designed, or deferred. Nothing generated is copied in: the language reference, the code map and the
  coverage numbers are linked.
- Written from the code, area by area, by parallel readers; engine and language first, for the owner's review.
