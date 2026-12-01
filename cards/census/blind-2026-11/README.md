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

Each file keeps the name of the card it converts (`cards/oracle/<same name>`).

**Migrated, not edited.** These were written in the language of 2026-11, before step 1b refused a name
bound and never read. A file refused only for that got step 1b's own migration (`_` where the form
needs a name, the name left out where it is optional): 421 files; 296 compile as they were written.
Then all were put in the canonical layout (`tcg fmt`: the gate checks every card file under `cards/`;
layout only, the compiled IR is unchanged). Nothing else was changed. Two are still refused, for a form the language no longer has
(`flesh-allergy`: `additional-cost` outside the spell of a sorcery) and a refusal added since
(`osseous-sticktwister`: `in-zone` inside `was`).

Compare them with the cards, through the IR's normal form:

    python3 -I scripts/census-blind.py --compare [--list] cards/census/blind-2026-11/*
