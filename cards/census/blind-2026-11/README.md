# Blind second conversions of 2026-11 (records)

Cards converted a second time, blind, from a copy of the pool without them (the card-conversion
skill, "Blind check"). Until 2026-12-01 these lived only in two old session scratchpads; they were
copied here by master plan step 3 so that they are never lost. They are records, not cards: the pool
is `cards/oracle`, and nothing reads these files but the comparison below.

| folder | from (`/tmp/claude-1000/-home-lolxnn-Projects-tcgengine/…/scratchpad/`) | files |
|---|---|---|
| `b956a2b5-blind-out-1` … `-26` | `b956a2b5…/blind-out-N`: the blind run of 2026-11-24 (`docs/reports/2026-11-24-blind-conversion.md`), one folder per agent batch | 653 |
| `9bf9f805-b2174`, `-b2323`, `-b2490` | `9bf9f805…/bNNNN/blind`: 2026-11-27, blind checks of the EDHREC batches `edhrec-2174`, `edhrec-2323`, `edhrec-2490` | 41 |
| `9bf9f805-blind` | `9bf9f805…/blind`: 2026-11-27, a blind check of the same session | 13 |
| `9bf9f805-ee-blind` | `9bf9f805…/ee-blind`: 2026-11-27, a blind check of the same session | 12 |

On 2026-12-02 (master plan step 4) the blind files kept only under `target/` (which `cargo clean`
deletes) were copied here too, with the same migration (below). Folders named after their place
in `target/`:

| folder | from (`target/…`) | files |
|---|---|---|
| `census-dup-c1-01` … `-c6-03`, `-r1-01` … `-r3-03`, `-g2-01` … `-g3-03`, `-m1-01` … `-m1-03`, `-t1-01` … `-t1-03` (39) | `census-dup/SLICE-NN`: 2026-11-20/21, the census slices' blind second runs, one folder per batch; reviewed in `cards/census/review-SLICE.md`. Each keeps the second run's own `report.json` (`written`, `not_written` with its reason, `doubts`); the first run's report is `cards/census/reports/SLICE-NN.json` | 299 |
| `probe-dup-h1-03`, `-h1-07`, `-h2-04`, `-h2-08` | `probe-dup/hN-NN`: 2026-11-19, the K8 probe's batches converted twice to measure agreement (commits `689ed452`, `fd43d49a`) | 46 |
| `census-blind-edhrec-1001`, `-1168`, `-1327`, `-1496`, `-1652`, `-1820`, `-2730`, `census-blind-gaps-1` | `census-blind/BATCH/blind`: 2026-11-25 (`edhrec-2730`: 11-29), the blind checks of 14 cards of each batch (`cards/sets/BATCH.tsv`) | 112 |
| `census-blind-edhrec-101`, `-241`, `-389`, `-529`, `-677`, `-818` | `census-blind/BATCH/second`: 2026-11-25, the blind checks of the EDHREC batches of ranks 103–999 (14 each; 13 for `-389`) | 83 |
| `census-blind-edhrec`, `census-blind-edhrec2` | `census-blind/edhrec/second`, `edhrec2/second`: 2026-11-25, the blind checks of the first two EDHREC batches (`cards/sets/edhrec-top-1.tsv`: 10; `edhrec-2500.tsv`: 12) | 22 |
| `census-blind-templates` | `census-blind/templates/second`: 2026-11-25, 50 of the 197 keyword-template cards with arguments (`cards/sets/templates-keywords.tsv`), converted blind to check the script that wrote them; `stems.txt` is the sample | 50 |

The blind checks of 2026-12-01 are in `../blind-2026-12/`. Not copied: `target/census-blind/*/oracle`
(the pool copies the second runs searched) and `target/census-scratch`, `target/probe-scratch` (the
census and probe agents' scratch files).

Each file keeps the name of the card it converts (`cards/oracle/<same name>`).

**Migrated, not edited.** These were written in the language of 2026-11, before step 1b refused a name
bound and never read. A file refused only for that got step 1b's own migration (`_` where the form
needs a name, the name left out where it is optional): 421 files; 296 compile as they were written.
Then all were put in the canonical layout (`tcg fmt`: the gate checks every card file under `cards/`;
layout only, the compiled IR is unchanged). Nothing else was changed. Two are still refused, for a form the language no longer has
(`flesh-allergy`: `additional-cost` outside the spell of a sorcery) and a refusal added since
(`osseous-sticktwister`: `in-zone` inside `was`).

The files copied from `target/` on 2026-12-02 (612 here, 47 in `../blind-2026-12/`), the same way:
339 migrated (470 names made `_`; 9 optional player-pattern names left out, in 7 files), 315 compile as
written, all in the canonical layout. Five are still refused, kept as written: `vexilus-praetor`
(`census-dup-c5-01`: `protection-from-everything` on an object, refused since step 1d) and four of
`../blind-2026-12/census-blind-pieces-1` (`manifest-dread` with a name, a form that no longer takes one).

Compare them with the cards, through the IR's normal form:

    python3 -I scripts/census-blind.py --compare [--list] cards/census/blind-2026-11/* cards/census/blind-2026-12/*

On 2026-12-02, over the 63 folders copied from `target/`: 659 pairs, 651 compile on both sides, 448
equal as compiled, 457 in normal form, 194 differ, 3 have no card in `cards/oracle` any more.
