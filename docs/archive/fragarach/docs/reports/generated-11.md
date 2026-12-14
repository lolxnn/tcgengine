# Session report 11: programs the corpus does not contain, as a test of the algebra

Phase 1 of `docs/design/plan.md`. A generator makes programs that no card contains, and the circle checks that each can be
said and read back. Only `work` was read; nothing of `dev` or held-out cards was used. The grammar, the IR and the
compiler were not changed.

## The generator (`passes/explore/Mutate.hs`, `say gen`)

The plan asked for a generator that draws "only from filled cells". The simpler form that does that: **move a subterm of
one `work` ability into a slot of another.**

- **Slots.** A slot is a place in a core program: the slot of a statement ("act", "kind", "number", ...) or an argument of a word
  ("draw/0").
- **Sorts.** Each slot has a sort, inferred by majority from the statement slots, whose sort is fixed, as `sorts.py` does. A head
  goes only into slots of its own sort. `typed` then refuses what still does not fit, so the sorts need not be exact.
- **Names.** Only subterms that neither define nor use a name are moved or replaced, so every name is defined before it is used.
- **Descriptions** ("and", "or") move as a whole and are not entered (see finding 2).
- **Cells.** A cell is a slot and a head. It is *filled* if some `work` ability has that head in that slot, and *new* if none
  has. Filled cells are the control; new cells test whether words combine.
- **Programs.** For each sampled cell (one in 5), up to 2 well-typed programs, each different after canonicalisation. Each must:
  - be said: `sayBack` finds a tree whose program is the same IR;
  - and be read back: `circle.py` parses the text anew and `say again` compares.
- **Deterministic.** Bases and donors are spread by fixed strides. Two runs gave identical files (MEASURED).
- **In `run.sh`.** The step writes `results/gen_work.tsv`, and one line per cell to `build/gen_work.txt`, with the first failure.
  It takes about 2 minutes.

## Numbers (MEASURED, `results/gen_work.tsv`)

| | Filled cells (control) | New cells |
| --- | --- | --- |
| Cells sampled | 278 | 948 |
| ... with a well-typed program | 253 | 836 |
| ... whose every program is said and compiles back | 224 (88.5%) | **628 (75.1%)** |
| Programs | 485 | 1,626 |
| ... said | 442 (91.1%) | 1,276 (78.5%) |

- The text check agrees with the tree check: 1,717 of 1,718 sentences parsed anew give the same IR.
- 1,828 of 1,830 different sentences have one parse.

New cells by sort (all programs of the cell said):

| Sort | Said |
| --- | --- |
| kind | 398 of 490 (81%) |
| **number** | **21 of 108 (19%)** |
| keyword | 68 of 68 |
| player | 43 of 57 |
| act | 29 of 34 |
| change | 24 of 25 |
| event | 16 of 24 |
| cond | 12 of 12 |
| others | 17 of 18 |

The number sort is the one that does not compose. This is report 10's finding (three number categories, and a `…Equal`
twin for each verb that needed a computed amount), now measured from the other side.

## Findings

**1. Why number cells fail.** MEASURED (read), 16 random failing new number cells:

| Class | Cases | Examples |
| --- | --- | --- |
| A computed amount in a slot that takes only a literal | 9 | `createCopy` with a count, `cantBeBlockedByMoreThan` the mana spent, `anyCombination` of a power, +X/+0 with X the life gained |
| "3 or more" where a number belongs | 4 | loyalty up by "3 or more", become level "3 or more" |
| Odd values | 3 | a multiplier of −1 |

The first class is what step 1 of phase 2 (Amount) folds.

**2. The IR's `Kind` does not tell a noun from a modifier.** Replacing `card` in `(card & Instant & …)` with `Legendary` gives a
well-typed description with no noun, and `numberOf(attacking)` counts "attacking" with no noun. Neither can be said. The grammar
has the distinction (`Noun`, `Attribute`); the IR does not (INFERRED from reading the failures). The generator therefore moves descriptions only
as a whole.

**3. Some IR types are too weak** (MEASURED (read), from the failures):

- `OrMore` (a range) is a `Number`, so "3 or more" can stand as an amount.
- `host` takes any `Kind`, so `host(player)` is well-typed.
- `basicTypesAmong` takes any `Kind`, so `basicTypesAmong(Kavu)` is well-typed.

These are not grammar gaps. The IR should refuse them (INFERRED).

**4. The control is not 100%.** 11.5% of filled cells fail (INFERRED from the reading): the moved value is unusual where it lands
(toughness −3, a multiplier −3), or a disjunction that only "any target" uses was taken apart. That is the noise floor of
the measure. A step of phase 2 is judged on the *new* cells of its sort, against the control.

## What phase 2 will be judged on

- **Each family:** the new cells of its sort, which should reach the control's rate.
- **Starting points** for the sorts the families fold: number 19%, kind 81%, event 67%, player 75%.
- **The cells that fail** are listed in `build/gen_work.txt`: that is the backlog.

## Not done

- The generator was not run on `dev`. It needs no `dev` text, but drawing from `dev` cards was not needed for a measure of the grammar.
- The cells are a slot and a head, not report 10's slot and form. The two meet in the number sort; mapping every cell of report 10
  onto this one was not done.
- Cells whose sort has one place only are few (8 sorts with 1 to 9 cells).
